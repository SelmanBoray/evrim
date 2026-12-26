//! Ekrana servis: simülasyon kendi iş parçacığında ve kendi havuzunda koşar, `Engine` çağrıları beklemez.
use crate::body::{self, Body, CTRL_DT};
use crate::evolve::{self, Newborn, Population, Tuning};
use crate::rng::mix;
use crate::save;
use crate::world::{Cond, Outcome, TASKS, Task, World};
use evrim_kontrat::*;
use rayon::prelude::*;
use std::collections::HashMap;
use std::io::ErrorKind;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU8, Ordering::SeqCst}, mpsc};
use std::time::{Duration, Instant, SystemTime};

/// Düşen yaratığın bedeni bu kadar daha hesaplanır, sonra donar (s).
const FALL: f64 = 1.0;
/// Şampiyon gösterisinin süresi (s).
const SHOW: f64 = 30.0;
/// İzlerken bir adımı paylaşan iş parçacığı: az iş, çok iş parçacığına bölünürse en geç kalanı bekletir.
const WATCHERS: usize = 5;
/// Ekran hiç almazsa biriktirilen en çok tik (16 s).
const KEEP_TICKS: usize = 8000;
/// Yazılamayan koşu, motor boştayken de bu aralıkla yeniden denenir.
const RETRY: Duration = Duration::from_secs(5);
/// Kilitsiz klasör uyarısı koşu açılınca bu kadar durur.
const WARN: Duration = Duration::from_secs(20);

/// Kilitler yalnız işaretçi değişirken tutulur; birleştirme, kopya ve bellek bırakma hep dışarıda olur.
#[derive(Default)]
struct Shared {
    frame: Handoff, progress: Mutex<Arc<Progress>>, ground: Mutex<Arc<Ground>>, saved: Mutex<HashMap<(usize, usize), Arc<Progress>>>, trouble: Mutex<Option<Arc<str>>>,
    /// Kapanış istendi: süren turbo nesli yarıda bırakılır. `closed`: 0 sürüyor, 1 kaydedildi, 2 kaydedilemedi.
    stop: AtomicBool, closed: AtomicU8,
}
impl Shared {
    fn set<T>(m: &Mutex<T>, x: T) { let old = std::mem::replace(&mut *m.lock().unwrap(), x); drop(old); }
    fn say(&self, t: Option<String>) { Self::set(&self.trouble, t.map(Into::into)); }
}
/// Son karenin simülasyondan ekrana devri. Yazan tektir; okuyan hiç beklemez.
#[derive(Default)]
struct Handoff(Mutex<Option<Snapshot>>);
impl Handoff {
    /// Kilit o an simülasyondaysa None: ekran elindeki kareyi çizmeyi sürdürür.
    fn take(&self) -> Option<Snapshot> { self.0.try_lock().ok()?.take() }
    /// Ekranın almadığı karenin tikleri yenisine eklenir.
    fn put(&self, mut s: Snapshot) {
        let old = self.0.lock().unwrap().take();
        if let (Some(new), Some(Snapshot { run, generation, mode, focus: Some(old), .. })) = (&mut s.focus, old) && (run, generation, mode) == (s.run, s.generation, s.mode) && old.creature == new.creature && old.first_tick + old.ticks.len() as u64 == new.first_tick {
            let mut t = old.ticks;
            new.first_tick = old.first_tick;
            t.append(&mut new.ticks);
            if t.len() > KEEP_TICKS { let cut = t.len() - KEEP_TICKS; t.drain(..cut); new.first_tick += cut as u64; }
            new.ticks = t;
        }
        Shared::set(&self.0, Some(s));
    }
}
fn reason(e: &std::io::Error) -> String {
    match e.kind() { ErrorKind::PermissionDenied => "yazma izni yok".into(), ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "disk dolu".into(), ErrorKind::ReadOnlyFilesystem => "disk salt okunur".into(), _ => e.to_string() }
}
/// `Quit`: kaydet, olmazsa koşuyu bırakma. `End`: motor bırakılıyor, son kez dene ve bit.
enum Msg { Do(Command), Quit, End }

pub struct Simulation { bodies: Arc<Vec<BodyInfo>>, shared: Arc<Shared>, tx: mpsc::Sender<Msg>, thread: Option<std::thread::JoinHandle<()>> }

impl Simulation {
    /// Kayıtlar çalışma klasöründeki kayitlar/3d altındadır.
    pub fn new() -> Simulation { Self::at("kayitlar/3d".into(), body::all) }
    pub fn at(dir: PathBuf, load: fn(bool) -> Vec<Body>) -> Simulation {
        let bodies: Vec<Arc<Body>> = load(false).into_iter().map(Arc::new).collect();
        let infos = Arc::new(bodies.iter().map(|b| b.info.clone()).collect::<Vec<_>>());
        let ids: Vec<Vec<[u8; 32]>> = bodies.par_iter().map(|b| TASKS.iter().map(|t| save::fingerprint(b, *t)).collect()).collect();
        let shared = Arc::new(Shared::default());
        for (b, body) in bodies.iter().enumerate() { for (s, t) in TASKS.iter().enumerate() {
            if let Some(p) = save::read(&save::path(&dir, &body.key, t.key()), &ids[b][s], body) { shared.saved.lock().unwrap().insert((b, s), Arc::new(p.progress)); }
        } }
        let (tx, rx) = mpsc::channel();
        let sh = shared.clone();
        let cpus = std::thread::available_parallelism().map_or(4, |n| n.get());
        let (spare, threads) = (cpus >= 12, cpus.saturating_sub(if cpus >= 12 { 4 } else { 2 }).max(1));   // kalanı ekranındır
        // ekranın iş parçacıkları her zaman önce koşar: turbo ne kadar yüklenirse yüklensin girdi beklemez
        let pool = |n: usize, nice: i32, spare: bool| Arc::new(rayon::ThreadPoolBuilder::new().num_threads(n).thread_name(|i| format!("evrim-{i}")).start_handler(move |_| yield_to_screen(nice, spare)).build().expect("iş havuzu"));
        let (watch, pool) = (pool(WATCHERS.min(threads), 1, false), pool(threads, 10, spare));
        let thread = std::thread::Builder::new().name("evrim-sim".into()).spawn(move || Core {
            bodies, rough_bodies: vec![], load, ids, tags: HashMap::new(), dir, shared: sh, pool, watch, run: 0, job: None, waiting: vec![], play: None, turbo: false, paused: false, speed: 1.0, rough: false, focus: 0,
            ticks: vec![], tick_no: 0, clock: 0.0, gps: 0.0, saved_at: Instant::now(),
        }.main(rx)).expect("simülasyon iş parçacığı");
        Simulation { bodies: infos, shared, tx, thread: Some(thread) }
    }
}
impl Default for Simulation { fn default() -> Self { Self::new() } }
impl Drop for Simulation {
    /// Koşu kaydedilir, sonra iş parçacığı biter. Pencereyi bekletmemek için önce `quit` ve `closed` kullanılır.
    fn drop(&mut self) { self.shared.stop.store(true, SeqCst); let _ = self.tx.send(Msg::End); if let Some(t) = self.thread.take() { let _ = t.join(); } }
}
impl Engine for Simulation {
    fn bodies(&self) -> Arc<Vec<BodyInfo>> { self.bodies.clone() }
    fn saved(&self, body: usize, skill: usize) -> Option<Progress> { let p = self.shared.saved.lock().unwrap().get(&(body, skill)).cloned(); p.map(|p| (*p).clone()) }
    fn send(&mut self, c: Command) { let _ = self.tx.send(Msg::Do(c)); }
    fn poll(&mut self) -> Option<Arc<Snapshot>> { self.shared.frame.take().map(Arc::new) }
    fn progress(&self) -> Arc<Progress> { self.shared.progress.lock().unwrap().clone() }
    fn ground(&self) -> Arc<Ground> { self.shared.ground.lock().unwrap().clone() }
    fn trouble(&self) -> Option<Arc<str>> { self.shared.trouble.lock().unwrap().clone() }
    fn quit(&mut self) { self.shared.closed.store(0, SeqCst); self.shared.stop.store(true, SeqCst); let _ = self.tx.send(Msg::Quit); }
    fn closed(&self) -> Option<bool> {
        match self.shared.closed.load(SeqCst) { 0 if self.thread.as_ref().is_some_and(|t| t.is_finished()) => Some(false), 0 => None, k => Some(k == 1) }
    }
}

/// `next`: nesil bitti, sonraki arka planda hazırlanıyor; o gelene kadar eldekiler yürümeyi sürdürür.
/// `pop` hep son biten neslin sağlam durumudur: sonraki nesil bir kopyada hesaplanır, bitince yerine geçer.
struct Job { body: usize, skill: usize, pop: Population, born: Arc<Vec<Newborn>>, worlds: Vec<World>, t: f64, next: Option<mpsc::Receiver<Option<Ready>>>, /** kaydın sahipliği; klasör yazılamıyorsa yok */ slot: Option<save::Slot>, /** diskteki nesil */ kept: u32 }
type Ready = (Population, Vec<Newborn>);
/// Biten nesilden sonrakini hesaplar. None: hesap çöktü, `pop` olduğu gibi kaldı.
fn advance(pop: &Population, body: &Arc<Body>, task: &dyn Task, born: &[Newborn], out: &[Outcome]) -> Option<Ready> {
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(test)] if body.key == "coken" && pop.generation == 2 { panic!("sınama: çöken nesil") }
        let mut pop = pop.clone();
        pop.evolve(body, task, born, out);
        let born = pop.newborns(&body.layout);
        (pop, born)
    })).ok()
}
/// Çağıran iş parçacığını ekranın arkasına alır: önceliği düşer, `spare` ise Linux'ta ilk dört işlemciye hiç girmez. Ölçüldü: turboda karelerin %99'u 30 ms yerine 24 ms altında.
fn yield_to_screen(nice: i32, spare: bool) {
    #[cfg(target_os = "linux")] {
        unsafe extern "C" { fn setpriority(which: i32, who: u32, prio: i32) -> i32; fn sched_setaffinity(pid: i32, size: usize, mask: *const u64) -> i32; }
        let mut mask = [u64::MAX; 16];
        mask[0] = !0b1111;
        // 0: yalnız bu iş parçacığı. Başarısız olurlarsa yalnız öncelik eşit kalır.
        unsafe { setpriority(0, 0, nice); if spare { sched_setaffinity(0, std::mem::size_of_val(&mask), mask.as_ptr()); } }
    }
    #[cfg(windows)] {
        #[link(name = "kernel32")]
        unsafe extern "system" { fn GetCurrentThread() -> *mut std::ffi::c_void; fn SetThreadPriority(t: *mut std::ffi::c_void, p: i32) -> i32; }
        unsafe { SetThreadPriority(GetCurrentThread(), if nice > 1 { -2 } else { -1 }); }      // THREAD_PRIORITY_LOWEST, BELOW_NORMAL
    }
}
/// Şampiyon gösterisi: her turda yeni başlangıç ve itmeler. `info`: sahnedeki şampiyonun kendisi; bu sırada
/// arkada yeni bir şampiyon seçilse de sıradaki tura kadar değişmez.
struct Play { world: World, round: u64, info: Champion, support: f32, family: u32 }

struct Core {
    bodies: Vec<Arc<Body>>, rough_bodies: Vec<Arc<Body>>, load: fn(bool) -> Vec<Body>, ids: Vec<Vec<[u8; 32]>>, /** sınav kimlikleri, gerektikçe */ tags: HashMap<(usize, usize), u64>, dir: PathBuf, shared: Arc<Shared>, pool: Arc<rayon::ThreadPool>, watch: Arc<rayon::ThreadPool>,
    run: u64, job: Option<Job>, /** kaydı yazılamadığı için bellekte bekleyen, ekranda olmayan koşular; yazılınca listeden çıkar */ waiting: Vec<Job>, play: Option<Play>, turbo: bool, paused: bool, speed: f64, rough: bool, focus: usize,
    /// Odaktaki beynin henüz yayımlanmamış tikleri; tick_no motorun ömrü boyunca artar.
    ticks: Vec<Vec<u8>>, tick_no: u64, clock: f64, gps: f32, saved_at: Instant,
}

impl Core {
    fn main(mut self, rx: mpsc::Receiver<Msg>) {
        let mut pace = (Instant::now(), 0.0);
        loop {
            match catch_unwind(AssertUnwindSafe(|| self.turn(&rx, &mut pace))) { Ok(true) => {} Ok(false) => return, Err(_) => self.crashed() }
        }
    }
    /// Bir hesap çöktü: son sağlam nesil kaydedilir, yazılamıyorsa bellekte bekler. Koşu durur, oyuncu öğrenir, program sürer.
    fn crashed(&mut self) {
        if let Some(j) = &mut self.job { j.next = None; }
        let _ = catch_unwind(AssertUnwindSafe(|| self.save()));
        let kept = self.job.as_ref().is_none_or(Job::is_kept);
        self.park();
        (self.play, self.turbo) = (None, false);
        self.ticks.clear();
        self.run += 1;
        self.shared.say(Some(if kept { "Benzetim beklenmedik biçimde durdu. Koşu son biten nesliyle kayıtlı, menüden sürdürülebilir.".into() } else { format!("Benzetim beklenmedik biçimde durdu ve koşu kaydedilemedi: {}. Son biten nesli bellekte bekliyor; klasör yazılabilir olunca kaydedilir, menüden de sürdürülebilir.", self.place()) }));
        self.publish();
    }
    /// false: motor kapandı.
    fn turn(&mut self, rx: &mpsc::Receiver<Msg>, (last, debt): &mut (Instant, f64)) -> bool {
        loop {
            // yapacak iş yoksa komut beklenir, işlemci harcanmaz
            let m = if self.resting() { rx.recv_timeout(Duration::from_millis(200)) } else { rx.try_recv().map_err(|e| match e { mpsc::TryRecvError::Empty => mpsc::RecvTimeoutError::Timeout, _ => mpsc::RecvTimeoutError::Disconnected }) };
            match m {
                Ok(Msg::Do(c)) => { self.command(c); self.publish(); }
                Ok(Msg::Quit) => {
                    self.settle(true);
                    let ok = self.save();
                    self.shared.stop.store(false, SeqCst);
                    self.shared.closed.store(if ok { 1 } else { 2 }, SeqCst);
                    if ok { return false; }
                    // yarıda kesilen turbo nesli baştan koşar
                    if self.turbo && let Some(j) = &mut self.job { let body = self.bodies[j.body].clone(); self.pool.install(|| j.next(&body)); }
                }
                Ok(Msg::End) | Err(mpsc::RecvTimeoutError::Disconnected) => { self.settle(true); self.save(); return false; }
                Err(_) => break,
            }
        }
        self.settle(false);
        if self.resting() {
            (*last, *debt) = (Instant::now(), 0.0);
            // yazılamamış koşu oyuncu bir şey yapmasa da kurtulur; yine olmazsa ekrandaki ileti değişmez
            if self.saved_at.elapsed() >= RETRY { let said = self.shared.trouble.lock().unwrap().clone(); if !self.save() { Shared::set(&self.shared.trouble, said); } }
            return true;
        }
        if self.turbo && self.play.is_none() { self.generation(); (*last, *debt) = (Instant::now(), 0.0); return true; }
        let now = Instant::now();
        *debt += (now - *last).as_secs_f64() * self.speed / CTRL_DT;
        *last = now;
        let mut done = 0;
        while *debt >= 1.0 && done < 64 && now.elapsed().as_secs_f64() < 0.014 { self.frame(); *debt -= 1.0; done += 1; }
        if *debt > 2.0 { *debt = 0.0; }                          // yetişemiyorsa borç silinir, ekran akıcı kalır
        if done > 0 { self.publish(); }
        std::thread::sleep(Duration::from_secs_f64(((1.0 - *debt) * CTRL_DT / self.speed.max(0.05)).clamp(0.0005, 0.02)));
        true
    }
    fn resting(&self) -> bool { self.job.is_none() || self.paused }

    fn command(&mut self, c: Command) {
        match c {
            Command::Start { body, skill, fresh } => {
                if body >= self.bodies.len() || skill >= TASKS.len() { return; }
                self.settle(true);
                self.shared.say(None);
                self.save();
                self.park();                                     // aynı kayda yeniden başlanıyorsa kilidi önce bırakılır
                (self.play, self.paused, self.focus, self.gps) = (None, false, 0, 0.0);
                self.ticks.clear();
                match self.waiting.iter().position(|j| (j.body, j.skill) == (body, skill)) { Some(i) => self.recall(i, fresh), None => self.start(body, skill, fresh) }
            }
            Command::Stop => { self.settle(true); self.save(); self.park(); (self.play, self.turbo) = (None, false); self.run += 1; }
            Command::Pause(p) => self.paused = p,
            Command::Speed(s) => if s.is_finite() { self.speed = (s as f64).clamp(0.05, 32.0) },
            Command::Turbo(t) => { self.settle(true); if self.turbo && !t { self.save(); } if t { self.play = None; } self.turbo = t; self.ticks.clear(); }
            Command::PlayChampion(on) => { self.play = None; self.focus = 0; self.ticks.clear(); if on { self.show(0); } }
            Command::Focus(i) => { self.focus = i; self.ticks.clear(); }
            Command::Rough(r) => {
                self.rough = r;
                if r && self.rough_bodies.is_empty() { self.rough_bodies = (self.load)(true).into_iter().map(Arc::new).collect(); }
                if let Some(p) = &self.play { let round = p.round; self.show(round); }
            }
            Command::Poke { dv, .. } => if let Some(p) = &mut self.play && dv.iter().all(|x| x.is_finite()) { p.world.poke(dv.map(|x| x.clamp(-5.0, 5.0) as f64)); },
        }
        // yalnız değişince: ekran her yeni zemini baştan örer
        let rough = self.play.is_some() && self.rough;
        if rough == self.shared.ground.lock().unwrap().blocks.is_empty() { Shared::set(&self.shared.ground, Arc::new(self.play.as_ref().filter(|_| rough).map(|p| p.world.body.ground.clone()).unwrap_or_default())); }
    }

    /// Koşuyu ekrandan alır. Son biten nesli diskteyse bırakılır, değilse bellekte bekler: hiçbir yol onu atmaz.
    fn park(&mut self) {
        let Some(mut j) = self.job.take() else { return };
        if j.is_kept() { return; }
        (j.worlds, j.born, j.next) = (vec![], Arc::default(), None);
        self.waiting.push(j);
    }
    /// Bellekte bekleyen koşuyu sürdürür. Sıfırdan başlamak onu silmek olurdu, kaydı yazılana kadar geri çevrilir.
    fn recall(&mut self, i: usize, fresh: bool) {
        self.run += 1;
        if fresh {
            self.shared.say(Some(format!("Sıfırdan başlanmadı: bu bedenin son koşusu kaydedilemedi ve bellekte bekliyor. Önce klasör yazılabilir olmalı: {}", self.place())));
            return;
        }
        let j = self.waiting.remove(i);
        let body = self.bodies[j.body].clone();
        Shared::set(&self.shared.progress, Arc::new(j.pop.progress.clone()));
        let j = self.job.insert(j);                              // hazırlık çökerse de koşu elde kalır
        self.pool.install(|| j.next(&body));
    }
    /// Kayıt klasörünün oyuncuya söylenen adı.
    fn place(&self) -> String { std::path::absolute(&self.dir).unwrap_or(self.dir.clone()).display().to_string() }
    fn warning(&self) -> Option<String> {
        self.job.as_ref()?.slot.as_ref()?.unlocked.filter(|t| t.elapsed() < WARN)?;
        Some(format!("Bu klasör dosya kilidi tanımıyor: {}. Aynı koşuyu iki pencerede birden açma, biri ötekinin kaydının üstüne yazar.", self.place()))
    }

    fn start(&mut self, b: usize, s: usize, fresh: bool) {
        let (body, task) = (self.bodies[b].clone(), TASKS[s]);
        let path = save::path(&self.dir, &body.key, task.key());
        self.run += 1;
        let slot = match save::Slot::open(&path) {
            Ok(s) => Some(s),
            Err(e) if e.kind() == ErrorKind::WouldBlock => { self.shared.say(Some("Bu koşu başka bir EVRİM penceresinde açık. Önce onu kapat ya da başka bir beden seç.".into())); return; }
            Err(_) => None,                                      // yazılamayan klasör: ilk kayıt denemesi söyler
        };
        // kenara alınamayan kaydın üstüne yazılmaz: koşu başlamaz
        let (old, aside) = match save::resume(slot.as_ref(), &path, &self.ids[b][s], &body, fresh) {
            Ok(x) => x,
            Err(e) => { self.shared.say(Some(format!("Koşu başlamadı: eski kayıt kenara alınamadı ({}).", reason(&e)))); return; }
        };
        let note = aside.filter(|_| !fresh).map(|p| (1, format!("Eski kayıt bu kurallarla sürmüyor, kenara alındı: {}", p.file_name().unwrap().to_string_lossy())));
        let mut kept = 0;
        let tag = *self.tags.entry((b, s)).or_insert_with(|| self.pool.install(|| save::exam_tag(&body, task)));
        let mut pop = match old {
            // rekor başka bir sınavla alınmışsa bugünküyle yeniden ölçülür, yoksa yeni adaylarla karşılaştırılamaz
            Some((mut p, was)) => { if was == tag { kept = p.generation; } else { self.pool.install(|| save::remeasure(&mut p, &body, task)); } p }
            None => {
                let seed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
                Population::new(&body.layout, mix(seed), Tuning::default(), 0.0)
            }
        };
        pop.progress.notes.extend(note);
        Shared::set(&self.shared.progress, Arc::new(pop.progress.clone()));
        let mut job = Job { body: b, skill: s, pop, born: Arc::default(), worlds: vec![], t: 0.0, next: None, slot, kept };
        self.pool.install(|| job.next(&body));
        self.job = Some(job);
        if self.save() { self.shared.say(self.warning()); }      // yazılamayan klasör daha ilk anda anlaşılsın
    }
    fn show(&mut self, round: u64) {
        let Some(j) = &self.job else { return };
        let Some(best) = &j.pop.best else { return };
        let body = if self.rough { self.rough_bodies.get(j.body).unwrap_or(&self.bodies[j.body]) } else { &self.bodies[j.body] };
        self.ticks.clear();                                      // eski turun tikleri yeni beyne yazılmasın
        self.play = Some(Play { world: World::new(body, &best.genome, Cond { seed: mix(0x90 + round), support: best.support as f64 }), round, info: best.info.clone(), support: best.support, family: best.family });
    }

    /// Bir kontrol adımı.
    fn frame(&mut self) {
        let Some(j) = &mut self.job else { return };
        let task = TASKS[j.skill];
        self.clock += CTRL_DT;
        let n = self.ticks.len();
        if let Some(p) = &mut self.play {
            p.world.step(task, Some(&mut self.ticks));
            self.tick_no += (self.ticks.len() - n) as u64;
            if p.world.fallen > 2.0 * FALL || p.world.t >= SHOW { let r = p.round + 1; self.show(r); }
            return;
        }
        let (focus, ticks) = (self.focus, Mutex::new(&mut self.ticks));
        self.watch.install(|| j.worlds.par_iter_mut().enumerate().with_min_len(2).for_each(|(i, w)| {
            if i == focus { w.step(task, Some(&mut **ticks.lock().unwrap())) } else if w.fallen < FALL { w.step(task, None) }
        }));
        self.tick_no += (self.ticks.len() - n) as u64;
        j.t += CTRL_DT;
        if j.next.is_none() && (j.t >= task.duration() - 1e-9 || j.worlds.iter().all(|w| w.fallen >= FALL)) {
            let out: Vec<Outcome> = j.worlds.iter().map(|w| w.outcome(task)).collect();
            let (body, pop, born, (tx, rx)) = (self.bodies[j.body].clone(), j.pop.clone(), j.born.clone(), mpsc::channel());
            self.pool.spawn(move || { let _ = tx.send(advance(&pop, &body, task, &born, &out)); });
            j.next = Some(rx);
        }
    }
    /// Arka planda hazırlanan nesli devralır; `wait`: hazır değilse bekler (komutlar yarım nesil bırakmaz).
    fn settle(&mut self, wait: bool) {
        let Some(j) = &mut self.job else { return };
        let Some(rx) = &j.next else { return };
        let got = if wait { rx.recv().ok() } else { match rx.try_recv() { Err(mpsc::TryRecvError::Empty) => return, r => r.ok() } }.flatten();
        j.next = None;
        let Some((pop, born)) = got else { self.crashed(); return };
        (j.pop, j.born, j.t) = (pop, Arc::new(born), 0.0);
        let body = self.bodies[j.body].clone();
        self.watch.install(|| evolve::prepare(&mut j.worlds, &body, &j.born, j.pop.cond()));
        if self.play.is_none() { self.ticks.clear(); }
        Shared::set(&self.shared.progress, Arc::new(j.pop.progress.clone()));
        self.save();
    }
    /// Turbo: bütün nesil bir çırpıda.
    fn generation(&mut self) {
        let t0 = Instant::now();
        let Some(j) = &mut self.job else { return };
        let (body, task) = (self.bodies[j.body].clone(), TASKS[j.skill]);
        let stop = &self.shared.stop;
        // evolve::evaluate ile aynı iş; kapanış istenirse sıradaki yaratıklar koşmaz ve yarım nesil sayılmaz
        let out: Option<Vec<Outcome>> = self.pool.install(|| {
            evolve::prepare(&mut j.worlds, &body, &j.born, j.pop.cond());
            j.worlds.par_iter_mut().with_max_len(1).map(|w| (!stop.load(SeqCst)).then(|| w.run(task))).collect()
        });
        let Some(out) = out else { return };
        j.t = task.duration();
        self.publish();
        self.finish(out);
        let now = 1.0 / t0.elapsed().as_secs_f32().max(1e-4);
        self.gps = if self.gps == 0.0 { now } else { self.gps + 0.2 * (now - self.gps) };
    }
    fn finish(&mut self, out: Vec<Outcome>) {
        let Some(j) = &mut self.job else { return };
        let (body, task) = (self.bodies[j.body].clone(), TASKS[j.skill]);
        let Some((pop, born)) = self.pool.install(|| advance(&j.pop, &body, task, &j.born, &out)) else { self.crashed(); return };
        (j.pop, j.born, j.t) = (pop, Arc::new(born), 0.0);
        self.pool.install(|| evolve::prepare(&mut j.worlds, &body, &j.born, j.pop.cond()));
        self.ticks.clear();
        Shared::set(&self.shared.progress, Arc::new(j.pop.progress.clone()));
        if !self.turbo || self.saved_at.elapsed().as_secs() >= 5 { self.save(); }
    }
    /// true: her koşunun son biten nesli diskte, bellekte bekleyenlerin de. Yazılamayan nesil menüde kayıtlı görünmez.
    fn save(&mut self) -> bool {
        self.saved_at = Instant::now();
        let (mut wrote, mut fault) = (false, None);
        for j in self.waiting.iter_mut().chain(&mut self.job).filter(|j| !j.is_kept()) {
            let key = (j.body, j.skill);
            match j.store(&save::path(&self.dir, &self.bodies[j.body].key, TASKS[j.skill].key()), &self.ids[j.body][j.skill], self.tags.get(&key).copied().unwrap_or(0)) {
                Ok(()) => { wrote = true; let p = Arc::new(j.pop.progress.clone()); self.shared.saved.lock().unwrap().insert(key, p); }
                Err(e) => { fault.get_or_insert(e); }
            }
        }
        self.waiting.retain(|j| !j.is_kept());
        if let Some(e) = &fault {
            let left: Vec<String> = self.waiting.iter().map(|j| format!("{} ({}. nesil)", self.bodies[j.body].info.title, j.pop.generation)).collect();
            self.shared.say(Some(format!("Koşu kaydedilemiyor: {} ({}){}", self.place(), reason(e), if left.is_empty() { String::new() } else { format!(". Bellekte bekleyen: {}", left.join(", ")) })));
        } else if wrote { self.shared.say(self.warning()); }
        fault.is_none()
    }

    fn publish(&mut self) {
        let mut s = Snapshot { run: self.run, mode: Mode::Idle, body: 0, skill: 0, generation: 0, time: 0.0, duration: 0.0, paused: self.paused, clock: self.clock, creatures: vec![], poses: vec![], focus: None, gens_per_s: self.gps, support: 0.0 };
        if let Some(j) = &self.job {
            let task: &dyn Task = TASKS[j.skill];
            (s.body, s.skill, s.generation, s.support) = (j.body, j.skill, j.pop.generation, j.pop.support as f32);
            let mut add = |w: &World, id: u64, family: u32| {
                let o = w.outcome(task);
                s.creatures.push(Creature { id, family, hue: Population::hue(family), alive: w.alive, value: o.value as f32, score: o.score as f32 });
                w.poses(&mut s.poses);
            };
            let seen = if let Some(p) = &self.play {
                add(&p.world, p.info.id, p.family);
                (s.mode, s.time, s.duration, s.generation, s.support) = (Mode::Champion, p.world.t as f32, SHOW as f32, p.info.generation, p.support);
                Some((0, &p.world))
            } else {
                for (w, n) in j.worlds.iter().zip(j.born.iter()) { add(w, n.id, j.pop.families[n.family].id); }
                (s.mode, s.time, s.duration) = (if self.turbo { Mode::Turbo } else { Mode::Watch }, j.t.min(task.duration()) as f32, task.duration() as f32);
                j.worlds.get(self.focus).map(|w| (self.focus, w))
            };
            s.focus = seen.map(|(creature, w)| {
                let ticks = std::mem::take(&mut self.ticks);
                Focus { creature, first_tick: self.tick_no - ticks.len() as u64, ticks, membrane: w.brain.v.iter().map(|v| *v as f32 / crate::brain::THETA as f32).collect(),
                    command: w.command.clone(), effort: w.effort(), contacts: w.contacts.clone(), spikes: w.brain.spikes, synops: w.brain.synops,
                    energy_uj: (w.brain.energy_j() * 1e6) as f32, rate_hz: w.brain.rate_hz() as f32 }
            });
        }
        self.shared.frame.put(s);
    }
}
impl Job {
    fn is_kept(&self) -> bool { self.kept == self.pop.generation }
    fn store(&mut self, p: &Path, id: &[u8; 32], tag: u64) -> std::io::Result<()> {
        if self.slot.is_none() {
            // klasör sonradan yazılır oldu: arada yazılmış bir kayıt varsa üstüne yazılmaz
            let s = save::Slot::open(p)?;
            if p.exists() { s.set_aside()?; }
            self.slot = Some(s);
        }
        self.slot.as_ref().unwrap().write(id, tag, &self.pop)?;
        self.kept = self.pop.generation;
        Ok(())
    }
    fn next(&mut self, body: &Arc<Body>) {
        self.born = Arc::new(self.pop.newborns(&body.layout));
        evolve::prepare(&mut self.worlds, body, &self.born, self.pop.cond());
        self.t = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn shot(first_tick: u64, n: usize) -> Snapshot {
        Snapshot { run: 1, mode: Mode::Watch, body: 0, skill: 0, generation: 1, time: 0.0, duration: 1.0, paused: false, clock: 0.0, creatures: vec![], poses: vec![], focus: Some(Focus { first_tick, ticks: vec![vec![1; 8]; n], ..Default::default() }), gens_per_s: 0.0, support: 0.0 }
    }
    /// Simülasyon kilidi tutarken ekran beklemez; bekleyen kare sonra eksiksiz gelir.
    #[test]
    fn reader_never_waits() {
        let h = Handoff::default();
        h.put(shot(0, 5));
        let held = h.0.lock().unwrap();
        std::thread::scope(|s| s.spawn(|| { let t = Instant::now(); assert!(h.take().is_none()); assert!(t.elapsed() < Duration::from_millis(100)); }).join().unwrap());
        drop(held);
        h.put(shot(5, 3));
        let f = h.take().unwrap().focus.unwrap();
        assert_eq!((f.first_tick, f.ticks.len()), (0, 8));
        assert!(h.take().is_none());
        // uzun birikim: en yeni tikler kalır, numarası tutar
        h.put(shot(0, KEEP_TICKS));
        h.put(shot(KEEP_TICKS as u64, 10));
        let f = h.take().unwrap().focus.unwrap();
        assert_eq!((f.first_tick, f.ticks.len()), (10, KEEP_TICKS));
    }
    /// Uzun birleştirmeler sürerken yapılan her sorgu hemen döner.
    #[test]
    fn poll_during_long_merges() {
        let h = Handoff::default();
        let stop = AtomicBool::new(false);
        std::thread::scope(|s| {
            s.spawn(|| { let mut k = 0; while !stop.load(SeqCst) { h.put(shot(k, KEEP_TICKS / 2)); k += KEEP_TICKS as u64 / 2; } });
            let mut worst = Duration::ZERO;
            let mut got = 0;
            let t0 = Instant::now();
            while t0.elapsed() < Duration::from_millis(500) { let t = Instant::now(); let x = h.take(); worst = worst.max(t.elapsed()); got += x.is_some() as u32; drop(x); std::thread::sleep(Duration::from_millis(4)); }
            stop.store(true, SeqCst);
            assert!(got > 0 && worst < Duration::from_millis(100), "{got} kare, en uzun {worst:?}");
        });
    }
    fn faulty(rough: bool) -> Vec<Body> { let mut b = body::stand_in(rough); b.key = "coken".into(); vec![b] }
    /// Nesil hesabı çökerse program ve son sağlam nesil kalır; izlerken de turboda da.
    #[test]
    fn crash_keeps_the_last_good_generation() {
        for turbo in [false, true] {
            let dir = std::env::temp_dir().join(format!("evrim-sinama-coken-{turbo}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            let mut e = Simulation::at(dir.clone(), faulty);
            e.send(Command::Start { body: 0, skill: 0, fresh: true });
            e.send(Command::Speed(32.0));
            e.send(Command::Turbo(turbo));
            let (t, mut run) = (Instant::now(), 0);
            loop {
                assert!(t.elapsed() < Duration::from_secs(90), "koşu durmadı");
                if let Some(s) = e.poll() { if s.mode == Mode::Idle && run > 0 { assert!(s.run > run); break; } if s.mode != Mode::Idle { run = s.run; } }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert!(e.trouble().unwrap().contains("son biten nesliyle kayıtlı"));
            assert_eq!(e.saved(0, 0).unwrap().stats.len(), 1);
            // motor hâlâ komut dinler, kayıt sürdürülebilir
            e.send(Command::Start { body: 0, skill: 0, fresh: false });
            while e.poll().is_none_or(|s| s.generation != 2) { assert!(t.elapsed() < Duration::from_secs(90)); std::thread::sleep(Duration::from_millis(5)); }
            drop(e);
            std::fs::remove_dir_all(dir).unwrap();
        }
    }
    /// Klasör yazılamazken çöken koşunun son sağlam nesli bellekte kalır, sürdürülür ve sonra kaydedilir.
    #[cfg(unix)]
    #[test]
    fn crash_with_an_unwritable_folder_keeps_the_run() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("evrim-sinama-coken-dolu-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mode = |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o555);
        if std::fs::write(dir.join("x"), b"").is_ok() { let _ = std::fs::remove_dir_all(&dir); return; }     // kök kullanıcı izin tanımaz
        let mut e = Simulation::at(dir.clone(), faulty);
        let t = Instant::now();
        let wait = |e: &mut Simulation, f: &dyn Fn(&Simulation, Option<Arc<Snapshot>>) -> bool| loop { let s = e.poll(); if f(e, s) { return; } assert!(t.elapsed() < Duration::from_secs(90)); std::thread::sleep(Duration::from_millis(3)); };
        e.send(Command::Start { body: 0, skill: 0, fresh: true });
        e.send(Command::Turbo(true));
        wait(&mut e, &|e, _| e.trouble().is_some_and(|t| t.contains("bellekte bekliyor")));
        assert!(e.saved(0, 0).is_none());
        e.quit();
        wait(&mut e, &|e, _| e.closed().is_some());
        assert_eq!(e.closed(), Some(false), "kaydedilmemiş koşu varken kapanış başarılı görünmez");
        e.send(Command::Start { body: 0, skill: 0, fresh: false });
        wait(&mut e, &|_, s| s.is_some_and(|s| s.mode == Mode::Watch && s.generation == 2));
        mode(0o755);
        e.quit();
        wait(&mut e, &|e, _| e.closed().is_some());
        assert_eq!((e.closed(), e.saved(0, 0).unwrap().stats.len()), (Some(true), 1));
        drop(e);
        std::fs::remove_dir_all(dir).unwrap();
    }
    fn unlocked(rough: bool) -> Vec<Body> { let mut b = body::stand_in(rough); b.key = "kilitsiz".into(); vec![b] }
    /// Kilit tanımayan klasörde oyun yine oynanır ve kaydeder; oyuncu iki pencerenin tehlikesini öğrenir.
    #[test]
    fn folder_without_locks_is_playable_and_told() {
        let dir = std::env::temp_dir().join(format!("evrim-sinama-kilitsiz-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for _ in 0..2 {                                          // ilki yeni koşu, ikincisi kayıttan
            let mut e = Simulation::at(dir.clone(), unlocked);
            e.send(Command::Start { body: 0, skill: 0, fresh: false });
            let t = Instant::now();
            while e.poll().is_none_or(|s| s.mode != Mode::Watch) { assert!(t.elapsed() < Duration::from_secs(60)); std::thread::sleep(Duration::from_millis(3)); }
            assert!(e.trouble().unwrap().contains("iki pencerede"));
            assert!(e.saved(0, 0).is_some());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
