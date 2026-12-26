//! Ekrana servis: simülasyon kendi iş parçacığında ve kendi havuzunda koşar, `Engine` çağrıları beklemez.
use crate::body::{self, Body, CTRL_DT};
use crate::evolve::{self, Newborn, Population, Tuning};
use crate::rng::mix;
use crate::save;
use crate::world::{Cond, Outcome, TASKS, Task, World};
use evrim_kontrat::*;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime};

/// Düşen yaratığın bedeni bu kadar daha hesaplanır, sonra donar (s).
const FALL: f64 = 1.0;
/// Şampiyon gösterisinin süresi (s).
const SHOW: f64 = 30.0;
/// Ekran hiç almazsa biriktirilen en çok tik (16 s).
const KEEP_TICKS: usize = 8000;

#[derive(Default)]
struct Shared { frame: Mutex<Option<Snapshot>>, progress: Mutex<Arc<Progress>>, ground: Mutex<Arc<Ground>>, saved: Mutex<HashMap<(usize, usize), Progress>> }
enum Msg { Do(Command), Quit }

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
            if let Some(p) = save::read(&save::path(&dir, &body.key, t.key()), &ids[b][s], body) { shared.saved.lock().unwrap().insert((b, s), p.progress); }
        } }
        let (tx, rx) = mpsc::channel();
        let sh = shared.clone();
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).saturating_sub(2).max(1);   // ikisi ekranındır
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).thread_name(|i| format!("evrim-{i}")).build().expect("iş havuzu");
        let thread = std::thread::Builder::new().name("evrim-sim".into()).spawn(move || Core {
            bodies, rough_bodies: vec![], load, ids, dir, shared: sh, pool, run: 0, job: None, play: None, turbo: false, paused: false, speed: 1.0, rough: false, focus: 0,
            ticks: vec![], tick_no: 0, gps: 0.0, saved_at: Instant::now(),
        }.main(rx)).expect("simülasyon iş parçacığı");
        Simulation { bodies: infos, shared, tx, thread: Some(thread) }
    }
}
impl Default for Simulation { fn default() -> Self { Self::new() } }
impl Drop for Simulation {
    /// Koşu kaydedilir, sonra iş parçacığı biter.
    fn drop(&mut self) { let _ = self.tx.send(Msg::Quit); if let Some(t) = self.thread.take() { let _ = t.join(); } }
}
impl Engine for Simulation {
    fn bodies(&self) -> Arc<Vec<BodyInfo>> { self.bodies.clone() }
    fn saved(&self, body: usize, skill: usize) -> Option<Progress> { self.shared.saved.lock().unwrap().get(&(body, skill)).cloned() }
    fn send(&mut self, c: Command) { let _ = self.tx.send(Msg::Do(c)); }
    fn poll(&mut self) -> Option<Arc<Snapshot>> { self.shared.frame.lock().unwrap().take().map(Arc::new) }
    fn progress(&self) -> Arc<Progress> { self.shared.progress.lock().unwrap().clone() }
    fn ground(&self) -> Arc<Ground> { self.shared.ground.lock().unwrap().clone() }
}

struct Job { body: usize, skill: usize, pop: Population, born: Vec<Newborn>, worlds: Vec<World>, t: f64 }
/// Şampiyon gösterisi: her turda yeni başlangıç ve itmeler.
struct Play { world: World, round: u64 }

struct Core {
    bodies: Vec<Arc<Body>>, rough_bodies: Vec<Arc<Body>>, load: fn(bool) -> Vec<Body>, ids: Vec<Vec<[u8; 32]>>, dir: PathBuf, shared: Arc<Shared>, pool: rayon::ThreadPool,
    run: u64, job: Option<Job>, play: Option<Play>, turbo: bool, paused: bool, speed: f64, rough: bool, focus: usize,
    /// Odaktaki beynin henüz yayımlanmamış tikleri; tick_no motorun ömrü boyunca artar.
    ticks: Vec<Vec<u8>>, tick_no: u64, gps: f32, saved_at: Instant,
}

impl Core {
    fn main(mut self, rx: mpsc::Receiver<Msg>) {
        let (mut last, mut debt) = (Instant::now(), 0.0);
        loop {
            loop {
                // yapacak iş yoksa komut beklenir, işlemci harcanmaz
                let m = if self.job.is_none() || self.paused { rx.recv_timeout(Duration::from_millis(200)) } else { rx.try_recv().map_err(|e| match e { mpsc::TryRecvError::Empty => mpsc::RecvTimeoutError::Timeout, _ => mpsc::RecvTimeoutError::Disconnected }) };
                match m {
                    Ok(Msg::Do(c)) => { self.command(c); self.publish(); }
                    Ok(Msg::Quit) | Err(mpsc::RecvTimeoutError::Disconnected) => { self.save(); return; }
                    Err(_) => break,
                }
            }
            if self.job.is_none() || self.paused { last = Instant::now(); debt = 0.0; continue; }
            if self.turbo && self.play.is_none() { self.generation(); last = Instant::now(); debt = 0.0; continue; }
            let now = Instant::now();
            debt += (now - last).as_secs_f64() * self.speed / CTRL_DT;
            last = now;
            let mut done = 0;
            while debt >= 1.0 && done < 64 && now.elapsed().as_secs_f64() < 0.014 { self.frame(); debt -= 1.0; done += 1; }
            if debt > 2.0 { debt = 0.0; }                        // yetişemiyorsa borç silinir, ekran akıcı kalır
            if done > 0 { self.publish(); }
            std::thread::sleep(Duration::from_secs_f64(((1.0 - debt) * CTRL_DT / self.speed.max(0.05)).clamp(0.0005, 0.02)));
        }
    }

    fn command(&mut self, c: Command) {
        match c {
            Command::Start { body, skill, fresh } => {
                if body >= self.bodies.len() || skill >= TASKS.len() { return; }
                self.save();
                (self.job, self.play, self.paused, self.focus, self.gps) = (None, None, false, 0, 0.0);
                self.start(body, skill, fresh);
            }
            Command::Stop => { self.save(); (self.job, self.play, self.turbo) = (None, None, false); self.run += 1; }
            Command::Pause(p) => self.paused = p,
            Command::Speed(s) => self.speed = (s as f64).clamp(0.05, 32.0),
            Command::Turbo(t) => { if self.turbo && !t { self.save(); } self.turbo = t; }
            Command::PlayChampion(on) => { self.play = None; self.focus = 0; if on { self.show(0); } }
            Command::Focus(i) => { self.focus = i; self.ticks.clear(); }
            Command::Rough(r) => {
                self.rough = r;
                if r && self.rough_bodies.is_empty() { self.rough_bodies = (self.load)(true).into_iter().map(Arc::new).collect(); }
                if let Some(p) = &self.play { let round = p.round; self.show(round); }
            }
            Command::Poke { dv, .. } => if let Some(p) = &mut self.play && dv.iter().all(|x| x.is_finite()) { p.world.poke(dv.map(|x| x.clamp(-5.0, 5.0) as f64)); },
        }
        let ground = self.play.as_ref().map(|p| p.world.body.ground.clone()).unwrap_or_default();
        *self.shared.ground.lock().unwrap() = Arc::new(ground);
    }

    fn start(&mut self, b: usize, s: usize, fresh: bool) {
        let (body, task) = (self.bodies[b].clone(), TASKS[s]);
        let path = save::path(&self.dir, &body.key, task.key());
        let mut pop = if fresh { None } else { save::read(&path, &self.ids[b][s], &body) };
        let mut note = None;
        if pop.is_none() && path.exists() {
            // kenara alınamayan kaydın üstüne yazılmaz: koşu başlamaz
            match save::set_aside(&path) {
                Ok(p) => if !fresh { note = Some((1, format!("Eski kayıt bu kurallarla sürmüyor, kenara alındı: {}", p.file_name().unwrap().to_string_lossy()))) },
                Err(e) => { eprintln!("kayıt kenara alınamadı: {e}"); return; }
            }
        }
        let seed = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64);
        let mut pop = pop.take().unwrap_or_else(|| Population::new(&body.layout, mix(seed), Tuning::default(), 1.0));
        pop.progress.notes.extend(note);
        *self.shared.progress.lock().unwrap() = Arc::new(pop.progress.clone());
        self.run += 1;
        let mut job = Job { body: b, skill: s, pop, born: vec![], worlds: vec![], t: 0.0 };
        self.pool.install(|| job.next(&body));
        self.job = Some(job);
    }
    fn show(&mut self, round: u64) {
        let Some(j) = &self.job else { return };
        let Some(best) = &j.pop.best else { return };
        let body = if self.rough { self.rough_bodies.get(j.body).unwrap_or(&self.bodies[j.body]) } else { &self.bodies[j.body] };
        self.play = Some(Play { world: World::new(body, &best.genome, Cond { seed: mix(0x90 + round), support: best.support as f64 }), round });
    }

    /// Bir kontrol adımı.
    fn frame(&mut self) {
        let Some(j) = &mut self.job else { return };
        let task = TASKS[j.skill];
        let n = self.ticks.len();
        if let Some(p) = &mut self.play {
            p.world.step(task, Some(&mut self.ticks));
            self.tick_no += (self.ticks.len() - n) as u64;
            if p.world.fallen > 2.0 * FALL || p.world.t >= SHOW { let r = p.round + 1; self.show(r); }
            return;
        }
        let (focus, ticks) = (self.focus, Mutex::new(&mut self.ticks));
        self.pool.install(|| j.worlds.par_iter_mut().enumerate().with_min_len(2).for_each(|(i, w)| {
            if i == focus { w.step(task, Some(&mut **ticks.lock().unwrap())) } else if w.fallen < FALL { w.step(task, None) }
        }));
        self.tick_no += (self.ticks.len() - n) as u64;
        j.t += CTRL_DT;
        if j.t >= task.duration() - 1e-9 || j.worlds.iter().all(|w| w.fallen >= FALL) { self.finish(None); }
    }
    /// Turbo: bütün nesil bir çırpıda.
    fn generation(&mut self) {
        let t0 = Instant::now();
        let Some(j) = &mut self.job else { return };
        let (body, task) = (self.bodies[j.body].clone(), TASKS[j.skill]);
        let out = self.pool.install(|| { let c = j.pop.cond(); evolve::evaluate(&mut j.worlds, &body, task, &j.born, c) });
        j.t = task.duration();
        self.publish();
        self.finish(Some(out));
        let now = 1.0 / t0.elapsed().as_secs_f32().max(1e-4);
        self.gps = if self.gps == 0.0 { now } else { self.gps + 0.2 * (now - self.gps) };
    }
    fn finish(&mut self, out: Option<Vec<Outcome>>) {
        let Some(j) = &mut self.job else { return };
        let (body, task) = (self.bodies[j.body].clone(), TASKS[j.skill]);
        let out = out.unwrap_or_else(|| j.worlds.iter().map(|w| w.outcome(task)).collect());
        self.pool.install(|| { j.pop.evolve(&body, task, &j.born, &out); j.next(&body); });
        *self.shared.progress.lock().unwrap() = Arc::new(j.pop.progress.clone());
        if !self.turbo || self.saved_at.elapsed().as_secs() >= 5 { self.save(); }
    }
    fn save(&mut self) {
        self.saved_at = Instant::now();
        let Some(j) = &self.job else { return };
        if j.pop.generation == 1 { return; }
        let p = save::path(&self.dir, &self.bodies[j.body].key, TASKS[j.skill].key());
        if let Err(e) = save::write(&p, &self.ids[j.body][j.skill], &j.pop) { eprintln!("kayıt yazılamadı: {}: {e}", p.display()); }
        self.shared.saved.lock().unwrap().insert((j.body, j.skill), j.pop.progress.clone());
    }

    fn publish(&mut self) {
        let mut s = Snapshot { run: self.run, mode: Mode::Idle, body: 0, skill: 0, generation: 0, time: 0.0, duration: 0.0, paused: self.paused, creatures: vec![], poses: vec![], focus: None, gens_per_s: self.gps, support: 0.0 };
        if let Some(j) = &self.job {
            let task: &dyn Task = TASKS[j.skill];
            (s.body, s.skill, s.generation, s.support) = (j.body, j.skill, j.pop.generation, j.pop.support as f32);
            let mut add = |w: &World, id: u64, family: u32| {
                let o = w.outcome(task);
                s.creatures.push(Creature { id, family, hue: Population::hue(family), alive: w.alive, value: o.value as f32, score: o.score as f32 });
                w.poses(&mut s.poses);
            };
            let seen = if let Some(p) = &self.play {
                let b = j.pop.best.as_ref().unwrap();
                add(&p.world, b.info.id, j.pop.families[0].id);
                (s.mode, s.time, s.duration, s.generation, s.support) = (Mode::Champion, p.world.t as f32, SHOW as f32, b.info.generation, b.support);
                Some((0, &p.world))
            } else {
                for (w, n) in j.worlds.iter().zip(&j.born) { add(w, n.id, j.pop.families[n.family].id); }
                (s.mode, s.time, s.duration) = (if self.turbo { Mode::Turbo } else { Mode::Watch }, j.t as f32, task.duration() as f32);
                j.worlds.get(self.focus).map(|w| (self.focus, w))
            };
            s.focus = seen.map(|(creature, w)| {
                let ticks = std::mem::take(&mut self.ticks);
                Focus { creature, first_tick: self.tick_no - ticks.len() as u64, ticks, membrane: w.brain.v.iter().map(|v| *v as f32 / crate::brain::THETA as f32).collect(),
                    command: w.command.clone(), effort: w.effort(), contacts: w.contacts.clone(), spikes: w.brain.spikes, synops: w.brain.synops,
                    energy_uj: (w.brain.energy_j() * 1e6) as f32, rate_hz: w.brain.rate_hz() as f32 }
            });
        }
        let mut slot = self.shared.frame.lock().unwrap();
        // ekranın almadığı karenin tikleri yenisine eklenir
        if let (Some(new), Some(Snapshot { run, focus: Some(old), .. })) = (&mut s.focus, slot.take()) && run == s.run && old.creature == new.creature && old.first_tick + old.ticks.len() as u64 == new.first_tick {
            let mut t = old.ticks;
            new.first_tick = old.first_tick;
            t.append(&mut new.ticks);
            if t.len() > KEEP_TICKS { let cut = t.len() - KEEP_TICKS; t.drain(..cut); new.first_tick += cut as u64; }
            new.ticks = t;
        }
        *slot = Some(s);
    }
}
impl Job {
    fn next(&mut self, body: &Arc<Body>) {
        self.born = self.pop.newborns(&body.layout);
        evolve::prepare(&mut self.worlds, body, &self.born, self.pop.cond());
        self.t = 0.0;
    }
}
