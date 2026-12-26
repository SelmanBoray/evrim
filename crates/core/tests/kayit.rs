//! Koşu kaybolmaz: iki pencere, bozuk dosya, dolu ya da yazılamayan disk, beden değiştirme, ilk nesilde çıkış, değişen sınav, ekransız program.
use evrim_core::{body, engine::Simulation, evolve::*, kontrat::*, mj, save, world::*};
use sha2::{Digest, Sha256};
use std::{io::ErrorKind, path::{Path, PathBuf}, sync::Arc, time::{Duration, Instant}};

fn stand(rough: bool) -> Vec<body::Body> { vec![body::stand_in(rough)] }
/// Sınama bitince silinen klasör.
struct Temp(PathBuf);
impl Temp { fn new(name: &str) -> Temp { let p = std::env::temp_dir().join(format!("evrim-sinama-{name}-{}", std::process::id())); let _ = std::fs::remove_dir_all(&p); std::fs::create_dir_all(&p).unwrap(); Temp(p) } fn file(&self) -> PathBuf { save::path(&self.0, "dort", "yuru") } }
impl Drop for Temp { fn drop(&mut self) { writable(&self.0, true); let _ = std::fs::remove_dir_all(&self.0); } }
fn writable(p: &Path, on: bool) { #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(if on { 0o755 } else { 0o555 })); } #[cfg(not(unix))] let _ = (p, on); }
fn names(p: &Path) -> Vec<String> { let mut v: Vec<String> = std::fs::read_dir(p).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect(); v.sort(); v }
fn until<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(60) { if let Some(x) = f() { return x; } std::thread::sleep(Duration::from_millis(3)); }
    panic!("beklenen olmadı: {what}");
}
fn frame(e: &mut Simulation, what: &str, f: impl Fn(&Snapshot) -> bool) -> Arc<Snapshot> { until(what, || e.poll().filter(|s| f(s))) }
const START: Command = Command::Start { body: 0, skill: 0, fresh: false };

/// Aynı kaydı durmadan yazan iki yazar: okuyan her an ya birinin ya ötekinin bütün kaydını görür.
#[test]
fn two_writers_never_mix() {
    let (t, body) = (Temp::new("iki"), Arc::new(body::stand_in(false)));
    let (file, id) = (t.file(), save::fingerprint(&body, TASKS[0]));
    let pops = [11, 22].map(|s| Population::new(&body.layout, s, Tuning::default(), 1.0));
    save::write(&file, &id, &pops[0]).unwrap();
    let left = std::sync::atomic::AtomicUsize::new(2);
    let wrote: usize = std::thread::scope(|s| {
        let w: Vec<_> = pops.iter().map(|p| s.spawn(|| {
            let mut n = 0;
            let t = Instant::now();
            while t.elapsed() < Duration::from_millis(1200) { match save::write(&file, &id, p) { Ok(()) => n += 1, Err(e) => assert_eq!(e.kind(), ErrorKind::WouldBlock, "{e}") } }
            left.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            n
        })).collect();
        while left.load(std::sync::atomic::Ordering::SeqCst) > 0 { assert!([11, 22].contains(&save::read(&file, &id, &body).expect("yarım kayıt göründü").seed)); }
        w.into_iter().map(|h| h.join().unwrap()).sum()
    });
    assert!(wrote > 4, "{wrote}");
    assert_eq!(names(&t.0), ["dort-yuru.evrim", "dort-yuru.kilit"]);
}
#[test]
fn second_window_cannot_take_an_open_run() {
    let t = Temp::new("pencere");
    let (mut a, mut b) = (Simulation::at(t.0.clone(), stand), Simulation::at(t.0.clone(), stand));
    a.send(START);
    frame(&mut a, "ilk pencere", |s| s.mode == Mode::Watch);
    b.send(START);
    let s = frame(&mut b, "geri çevrilen başlangıç", |s| s.run > 0);
    assert_eq!(s.mode, Mode::Idle);
    assert!(b.trouble().unwrap().contains("başka bir EVRİM penceresinde"));
    drop(a);
    b.send(START);
    frame(&mut b, "kilit bırakıldı", |s| s.mode == Mode::Watch);
    assert!(b.trouble().is_none());
}
#[test]
fn quarantine_never_overwrites() {
    let t = Temp::new("kenar");
    let slot = save::Slot::open(&t.file()).unwrap();
    std::fs::write(t.0.join("dort-yuru-eski-1.evrim"), b"ilk").unwrap();
    std::fs::write(t.file(), b"ikinci").unwrap();
    assert_eq!(slot.set_aside().unwrap(), t.0.join("dort-yuru-eski-2.evrim"));
    assert_eq!((std::fs::read(t.0.join("dort-yuru-eski-1.evrim")).unwrap(), std::fs::read(t.0.join("dort-yuru-eski-2.evrim")).unwrap()), (b"ilk".to_vec(), b"ikinci".to_vec()));
    assert!(slot.set_aside().is_err());                          // kayıt yoksa boş yedek de bırakmaz
    assert!(!t.0.join("dort-yuru-eski-3.evrim").exists());
}
/// Yarıda kesilmiş dosya kenara alınır, baytları durur; çöken sürecin ara dosyası temizlenir.
#[test]
fn damaged_file_is_kept_aside() {
    let (t, body) = (Temp::new("bozuk"), Arc::new(body::stand_in(false)));
    save::write(&t.file(), &save::fingerprint(&body, TASKS[0]), &Population::new(&body.layout, 3, Tuning::default(), 1.0)).unwrap();
    let bytes = std::fs::read(t.file()).unwrap();
    let half = &bytes[..bytes.len() / 2];
    std::fs::write(t.file(), half).unwrap();
    std::fs::write(t.0.join("dort-yuru.123-0.tmp"), half).unwrap();
    let mut e = Simulation::at(t.0.clone(), stand);
    assert!(e.saved(0, 0).is_none());
    e.send(START);
    frame(&mut e, "bozuk kayıttan sonra başlangıç", |s| s.mode == Mode::Watch);
    assert!(e.progress().notes[0].1.contains("kenara alındı"));
    assert_eq!(std::fs::read(t.0.join("dort-yuru-eski-1.evrim")).unwrap(), half);
    assert!(!t.0.join("dort-yuru.123-0.tmp").exists());
}
#[cfg(unix)]
#[test]
fn failed_save_is_told_and_the_run_waits() {
    let t = Temp::new("dolu");
    writable(&t.0, false);
    if std::fs::write(t.0.join("x"), b"").is_ok() { return; }    // kök kullanıcı izin tanımaz
    let mut e = Simulation::at(t.0.clone(), stand);
    e.send(START);
    frame(&mut e, "kayıtsız koşu", |s| s.mode == Mode::Watch);
    assert!(until("ileti", || e.trouble()).contains("kaydedilemiyor"));
    e.send(Command::Turbo(true));
    frame(&mut e, "ikinci nesil", |s| s.generation >= 2);
    e.send(Command::Stop);
    frame(&mut e, "menü", |s| s.mode == Mode::Idle);
    assert!(e.saved(0, 0).is_none(), "yazılmamış nesil kayıtlı görünmemeli");
    let done = e.progress().stats.len();
    // menüden dönünce bellekteki koşu sürer
    e.send(START);
    let s = frame(&mut e, "bellekten devam", |s| s.mode == Mode::Watch);
    assert_eq!(s.generation as usize, done + 1);
    e.quit();
    assert!(!until("kapanış", || e.closed()));
    writable(&t.0, true);
    e.quit();
    assert!(until("yeniden kapanış", || e.closed()));
    assert!(e.trouble().is_none());
    drop(e);
    assert!(Simulation::at(t.0.clone(), stand).saved(0, 0).unwrap().stats.len() >= done);
}
fn pair(rough: bool) -> Vec<body::Body> { let (a, mut b) = (body::stand_in(rough), body::stand_in(rough)); b.key = "iki".into(); vec![a, b] }
/// Yazılamayan koşu, başka bedene geçince de sıfırdan başlamak istenince de atılmaz; klasör yazılır olunca kaydedilir.
#[cfg(unix)]
#[test]
fn unsaved_run_survives_a_body_switch() {
    let t = Temp::new("gecis");
    writable(&t.0, false);
    if std::fs::write(t.0.join("x"), b"").is_ok() { return; }
    let mut e = Simulation::at(t.0.clone(), pair);
    e.send(START);
    e.send(Command::Turbo(true));
    frame(&mut e, "ikinci nesil", |s| s.generation >= 2);
    e.send(Command::Turbo(false));
    let g = frame(&mut e, "izleme", |s| s.mode == Mode::Watch && s.generation >= 2).generation;
    e.send(Command::Start { body: 1, skill: 0, fresh: false });
    frame(&mut e, "öteki beden", |s| s.mode == Mode::Watch && s.body == 1);
    assert!(until("ileti", || e.trouble()).contains("Bellekte bekleyen"));
    // bekleyen koşu varken sıfırdan başlanmaz: yedeklenemezdi
    e.send(Command::Start { body: 0, skill: 0, fresh: true });
    frame(&mut e, "geri çevrilen başlangıç", |s| s.mode == Mode::Idle);
    assert!(e.trouble().unwrap().contains("Sıfırdan başlanmadı"));
    e.send(START);
    let s = frame(&mut e, "bellekten devam", |s| s.mode == Mode::Watch && s.body == 0);
    assert!(s.generation >= g && e.progress().stats.len() + 1 == s.generation as usize, "{} {g}", s.generation);
    e.quit();
    assert!(!until("kapanış", || e.closed()), "iki koşu da bellekte");
    // oyuncu bir şey yapmasa da kurtulur: menüde birkaç saniyede bir denenir
    e.send(Command::Stop);
    writable(&t.0, true);
    until("kendiliğinden kayıt", || e.saved(0, 0).and(e.saved(1, 0)));
    assert!(until("geçen sorun", || Some(e.trouble().is_none())));
    e.quit();
    assert!(until("yeniden kapanış", || e.closed()));
    drop(e);
    let e = Simulation::at(t.0.clone(), pair);
    assert!(e.saved(0, 0).unwrap().stats.len() + 1 >= g as usize && e.saved(1, 0).is_some());
}
/// Ekransız program: bozuk kaydı kenara alır, kaydı koşu boyunca tek başına tutar, sağlam kaydı sürdürür.
#[test]
fn headless_run_owns_its_save() {
    let t = Temp::new("ekransiz");
    let dir = t.0.join("kayitlar/3d");
    let (file, aside) = (save::path(&dir, "dort-t7", "yuru"), |k: u32| dir.join(format!("dort-t7-yuru-eski-{k}.evrim")));
    let run = |more: &[&str]| std::process::Command::new(env!("CARGO_BIN_EXE_evrim-basliksiz")).args(["evrim", "--tohum", "7", "--is", "4"]).args(more).current_dir(&t.0).output().unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(&file, b"bozuk").unwrap();
    let held = save::Slot::open(&file).unwrap();
    let o = run(&["--surdur", "--nesil", "1"]);
    assert!(!o.status.success() && String::from_utf8_lossy(&o.stderr).contains("başka bir süreçte açık"));
    assert_eq!(std::fs::read(&file).unwrap(), b"bozuk");
    drop(held);
    let o = run(&["--surdur", "--nesil", "1"]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(std::fs::read(aside(1)).unwrap(), b"bozuk");
    let body = Arc::new(body::stand_in(false));
    let gen_ = || save::read(&file, &save::fingerprint(&body, TASKS[0]), &body).unwrap().generation;
    assert_eq!(gen_(), 2);
    assert!(run(&["--surdur", "--nesil", "2"]).status.success());
    assert_eq!((gen_(), aside(2).exists()), (3, false), "sağlam kayıt sürer");
    assert!(run(&["--nesil", "1"]).status.success());
    assert_eq!((gen_(), aside(2).exists()), (2, true), "sürdürülmeyen koşu kenarda durur");
}
#[test]
fn quitting_in_generation_one_keeps_the_run() {
    let (t, body) = (Temp::new("ilk"), Arc::new(body::stand_in(false)));
    let id = save::fingerprint(&body, TASKS[0]);
    let mut e = Simulation::at(t.0.clone(), stand);
    e.send(START);
    frame(&mut e, "ilk nesil", |s| s.mode == Mode::Watch);
    e.send(Command::Turbo(true));                                // yarım turbo nesli kapanışı bekletmez
    e.quit();
    assert!(until("kapanış", || e.closed()));
    drop(e);
    let first = save::read(&t.file(), &id, &body).expect("ilk nesil kaydı");
    let mut e = Simulation::at(t.0.clone(), stand);
    assert!(e.saved(0, 0).is_some());
    e.send(START);
    frame(&mut e, "aynı koşu", |s| s.mode == Mode::Watch);
    drop(e);
    let again = save::read(&t.file(), &id, &body).unwrap();
    assert_eq!((first.seed, first.generation), (again.seed, again.generation));
    assert_eq!(names(&t.0), ["dort-yuru.evrim", "dort-yuru.kilit"], "tohumdan ibaret kayıt yedeklenmez");
}
/// Rekor, başka bir sınavla alınmışsa devam ederken yeniden ölçülür; ilk biçimdeki (sınavı yazılmamış) kayıt da açılır.
#[test]
fn champion_value_stays_comparable() {
    let (t, body, task) = (Temp::new("rekor"), Arc::new(body::stand_in(false)), TASKS[0]);
    let id = save::fingerprint(&body, task);
    let mut p = Population::new(&body.layout, 8, Tuning::default(), 0.0);
    let b = p.newborns(&body.layout);
    let o = evaluate(&mut vec![], &body, task, &b, p.cond());
    p.evolve(&body, task, &b, &o);
    let (real, tag) = (p.best.as_ref().unwrap().info.value, save::exam_tag(&body, task));
    p.best.as_mut().unwrap().info.value = 99.0;
    let resumed = |tag: Option<u64>| {
        save::Slot::open(&t.file()).unwrap().write(&id, tag.unwrap_or(0), &p).unwrap();
        if tag.is_none() {
            let b = std::fs::read(t.file()).unwrap();
            let mut b = b[..b.len() - 48].to_vec();                  // özet, aile, sınav
            let d = Sha256::new().chain_update((b.len() as u64).to_le_bytes()).chain_update(&b).finalize();
            b.extend(d);
            std::fs::write(t.file(), b).unwrap();
        }
        let mut e = Simulation::at(t.0.clone(), stand);
        e.send(START);
        frame(&mut e, "devam", |s| s.mode == Mode::Watch);
        assert_eq!(e.progress().stats.len(), 1);
        e.progress().champion.as_ref().unwrap().value
    };
    assert_eq!(resumed(Some(tag)), 99.0);
    assert_eq!(resumed(Some(tag ^ 1)), real);
    assert_eq!(resumed(None), real);
}
/// Şampiyon tekrarı ve kayıt şampiyonun kendi ailesini taşır. Ailesi yazılmamış eski kayıt aynı şampiyonla sürer;
/// ailesi, o nesilden beri soylar elenmediyse numarasından bulunur.
#[test]
fn champion_keeps_its_family() {
    let (t, body, task) = (Temp::new("aile"), Arc::new(body::stand_in(false)), TASKS[0]);
    let id = save::fingerprint(&body, task);
    let mut p = Population::new(&body.layout, 8, Tuning::default(), 0.0);
    let b = p.newborns(&body.layout);
    let o = evaluate(&mut vec![], &body, task, &b, p.cond());
    p.evolve(&body, task, &b, &o);
    let best = p.best.clone().unwrap();
    assert_eq!(best.family as usize, b.iter().find(|b| b.id == best.info.id).unwrap().family);
    let put = |p: &Population| save::Slot::open(&t.file()).unwrap().write(&id, 0, p).unwrap();
    let old = |p: &Population| {
        put(p);
        let b = std::fs::read(t.file()).unwrap();
        let mut b = b[..b.len() - 40].to_vec();
        let d = Sha256::new().chain_update((b.len() as u64).to_le_bytes()).chain_update(&b).finalize();
        b.extend(d);
        std::fs::write(t.file(), b).unwrap();
        save::read(&t.file(), &id, &body).expect("eski biçim").best.unwrap()
    };
    let was = old(&p);
    assert_eq!((was.family, was.info.id, &was.genome, was.mark), (best.family, best.info.id, &best.genome, best.mark));
    // elenmiş soy: gerçek aile bilinemez, yaşayan biri gösterilir
    let mut late = p.clone();
    late.families.truncate(1);
    late.families[0].id = 9;
    assert_eq!(old(&late).family, 9);
    p.best.as_mut().unwrap().family = 41;
    put(&p);
    let mut e = Simulation::at(t.0.clone(), stand);
    e.send(START);
    e.send(Command::PlayChampion(true));
    let s = frame(&mut e, "şampiyon", |s| s.mode == Mode::Champion);
    assert_eq!((s.creatures[0].family, s.creatures[0].hue, s.creatures[0].id), (41, Population::hue(41), best.info.id));
}
#[test]
#[should_panic(expected = "temas 0 yok")]
fn contact_index_is_checked() { let b = body::stand_in(false); let mut d = mj::Data::new(&b.model); d.qpos_mut()[2] = 50.0; d.forward(); d.contact(0); }
#[test]
#[should_panic(expected = "cisim 9999 yok")]
fn body_index_is_checked() { let b = body::stand_in(false); mj::Data::new(&b.model).body_velocity(9999); }
