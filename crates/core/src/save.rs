//! Kayıt: tek dosya, sonunda SHA-256 özeti. Başında kuralların kimliği durur; kimliği tutmayan ya da
//! bozuk kayıt silinmez, üstüne yazılmaz, `-eski-N` adıyla kenara alınır. Aynı kaydı tek süreç yazar (`Slot`).
use crate::body::Body;
use crate::evolve::{Best, FINAL, Family, POP, Population, Tuning, exam};
use crate::rng::Rng;
use crate::world::{Cond, Task, World};
use evrim_kontrat::{Champion, GenStats, Progress};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, atomic::{AtomicU64, Ordering}};
use std::time::Instant;

const MAGIC: &[u8; 8] = b"EVRIM3D2";
fn sha(parts: &[&[u8]]) -> [u8; 32] { let mut h = Sha256::new(); for p in parts { h.update((p.len() as u64).to_le_bytes()); h.update(p); } h.finalize().into() }

/// Kuralların kimliği: gövde dosyası, görev kuralları ve iki sabit beynin kısa koşusu. Koşu; beyin, algı,
/// kas, destek ve fizik kodundaki her değişikliği elle tutulan bir sürüm numarası olmadan yakalar.
///
/// Seçilim ve mutasyon ayarları (eleme nesilleri, adım boyu, sıra ağırlıkları, şampiyon seçimi) bilerek dışarıda
/// kalır: bir genomun nasıl yürüdüğünü değiştirmezler, eski kayıt yeni ayarlarla evrilmeyi sürdürebilir. Tek
/// istisna şampiyonun rekorudur; o, sınavın koşullarına bağlıdır (`exam_tag`).
pub fn fingerprint(body: &Arc<Body>, task: &dyn Task) -> [u8; 32] {
    let (l, mut r) = (&body.layout, Rng::new(9));
    let mut probe = vec![];
    for (k, support) in [(1u64, 0.0), (2, 1.0)] {
        let g: Vec<i16> = l.genes.iter().map(|k| { let x = k.lo + r.below((k.hi - k.lo) as usize + 1) as i16; if k.pre.is_some() && r.chance(0.8) { 0 } else { x } }).collect();
        let (mut w, mut log) = (World::new(body, &g, Cond { seed: k, support }), vec![]);
        for _ in 0..90 { w.step(task, Some(&mut log)); }
        for x in w.d.qpos() { probe.extend(((x * 1e4).round() as i64).to_le_bytes()); }
        for t in log { probe.extend(t); }
        let o = w.outcome(task);
        for x in [o.value, o.score] { probe.extend(((x * 1e4).round() as i64).to_le_bytes()); }
    }
    let genes: Vec<u8> = l.genes.iter().flat_map(|g| [g.lo.to_le_bytes(), g.hi.to_le_bytes(), ((g.spread * 16.0) as i16).to_le_bytes(), ((g.density * 1e4) as i16).to_le_bytes()].concat()).collect();
    // gürültünün biçimi koşuya girmez, ayrıca örneklenir
    let mut e: Vec<f32> = (0..l.size()).map(|_| r.normal() as f32).collect();
    l.shape(&mut e);
    let shape: Vec<u8> = e.iter().flat_map(|x| ((x * 1e3).round() as i32).to_le_bytes()).collect();
    sha(&[MAGIC, format!("{:?}", l.plan).as_bytes(), &shape, b"mujoco 4.2.0", body.xml.as_bytes(), task.rules().as_bytes(), &genes, &probe])
}

pub fn path(dir: &Path, body: &str, skill: &str) -> PathBuf { dir.join(format!("{body}-{skill}.evrim")) }

/// Sınavın kimliği: sabit bir beynin sınav sonucu. Kayıtla birlikte yazılır; açılışta tutmuyorsa şampiyonun
/// rekoru başka bir ölçekle alınmıştır ve yeniden ölçülür. 0: bilinmiyor.
pub fn exam_tag(body: &Arc<Body>, task: &dyn Task) -> u64 {
    let g = body.layout.random(&mut Rng::new(5));
    let probe: Vec<u8> = exam(body, task, &[&g], FINAL, 0.0).iter().flat_map(|m| [m.value, m.score]).flat_map(|x| ((x * 1e4).round() as i64).to_le_bytes()).collect();
    u64::from_le_bytes(sha(&[&probe, &(FINAL as u64).to_le_bytes()])[..8].try_into().unwrap()).max(1)
}
/// Şampiyonun değerini ve puanını bugünkü uzun sınavla (rekoru veren sınav) yeniden ölçer.
pub fn remeasure(pop: &mut Population, body: &Arc<Body>, task: &dyn Task) {
    let Some(b) = &mut pop.best else { return };
    let m = exam(body, task, &[&b.genome], FINAL, b.support as f64)[0];
    (b.info.value, b.mark) = (m.value as f32, m.score as f32);
    pop.progress.champion = Some(b.info.clone());
}

/// Bir kaydın sahipliği. Yaşadığı sürece aynı kaydı başka pencere açamaz; süreç nasıl biterse bitsin kilidi
/// işletim sistemi bırakır. Yazma ve kenara alma yalnız sahibinden geçer, birbirinin arasına giremez.
pub struct Slot { path: PathBuf, _lock: File, /** dosya sistemi kilit tanımıyorsa açılış anı: başka bir pencere aynı kaydı yazabilir, oyuncuya söylenir */ pub unlocked: Option<Instant> }
impl Slot {
    /// `ErrorKind::WouldBlock`: kayıt başka bir pencerede açık.
    pub fn open(p: &Path) -> io::Result<Slot> {
        std::fs::create_dir_all(p.parent().unwrap())?;
        let lock = OpenOptions::new().create(true).truncate(false).write(true).open(p.with_extension("kilit"))?;
        #[cfg(test)] let tried = if p.ends_with("kilitsiz-yuru.evrim") { Err(TryLockError::Error(ErrorKind::Unsupported.into())) } else { lock.try_lock() };
        #[cfg(not(test))] let tried = lock.try_lock();
        let mut unlocked = None;
        match tried {
            Ok(()) => sweep(p),
            Err(TryLockError::WouldBlock) => return Err(io::Error::new(ErrorKind::WouldBlock, "bu koşu başka bir EVRİM penceresinde açık")),
            // kilit tanımayan dosya sistemi (kimi ağ diskleri; 37: ENOLCK): oyun yine oynanır, sahiplik güvencesi yoktur
            Err(TryLockError::Error(e)) if e.kind() == ErrorKind::Unsupported || cfg!(target_os = "linux") && e.raw_os_error() == Some(37) => unlocked = Some(Instant::now()),
            Err(TryLockError::Error(e)) => return Err(e),
        }
        Ok(Slot { path: p.into(), _lock: lock, unlocked })
    }
    /// Kaydı silmeden boş bir ada taşır. Ad önce boş bir dosyayla ayrılır; hiçbir kaydın üstüne yazılmaz.
    pub fn set_aside(&self) -> io::Result<PathBuf> {
        let stem = self.path.file_stem().unwrap().to_string_lossy().into_owned();
        let mut k = 0;
        let to = loop {
            k += 1;
            let q = self.path.with_file_name(format!("{stem}-eski-{k}.evrim"));
            match OpenOptions::new().write(true).create_new(true).open(&q) { Ok(_) => break q, Err(e) if e.kind() == ErrorKind::AlreadyExists => {} Err(e) => return Err(e) }
        };
        if let Err(e) = rename(&self.path, &to) { let _ = std::fs::remove_file(&to); return Err(e); }
        let _ = sync_dir(&to);                                   // kayıt iki addan birinde durur; bu klasöre sıradaki yazma sorunu bildirir
        Ok(to)
    }
    /// Dönünce kayıt diskte kalıcıdır. Hata olursa diskte ya eski kayıt ya da kalıcılığı doğrulanamamış yenisi vardır, ikisi de bütündür.
    pub fn write(&self, id: &[u8; 32], exam: u64, pop: &Population) -> io::Result<()> {
        static N: AtomicU64 = AtomicU64::new(0);
        let data = encode(id, exam, pop);
        let (tmp, mut f) = loop {
            let q = self.path.with_extension(format!("{}-{}.tmp", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
            match OpenOptions::new().write(true).create_new(true).open(&q) { Ok(f) => break (q, f), Err(e) if e.kind() == ErrorKind::AlreadyExists => {} Err(e) => return Err(e) }
        };
        let done = f.write_all(&data).and_then(|_| f.sync_all());
        drop(f);
        let done = done.and_then(|_| rename(&tmp, &self.path));
        if done.is_err() { let _ = std::fs::remove_file(&tmp); }
        done.and_then(|_| sync_dir(&self.path))
    }
}
/// Çöken bir sürecin yarım bıraktığı ara dosyalar.
fn sweep(p: &Path) {
    let stem = format!("{}.", p.file_stem().unwrap().to_string_lossy());
    for e in std::fs::read_dir(p.parent().unwrap()).into_iter().flatten().flatten() {
        if e.file_name().to_string_lossy().strip_prefix(&stem).and_then(|n| n.strip_suffix(".tmp")).is_some_and(|n| n.contains('-')) { let _ = std::fs::remove_file(e.path()); }
    }
}
/// Ad değişikliğini diske işletir: buradan hata dönerse elektrik kesilince eski ad geri gelebilir.
#[cfg(not(windows))]
fn sync_dir(p: &Path) -> io::Result<()> {
    let dir = p.parent().unwrap();
    #[cfg(test)] if dir.to_string_lossy().contains("eslenmeyen") { return Err(io::Error::from_raw_os_error(5)); }
    match File::open(if dir.as_os_str().is_empty() { Path::new(".") } else { dir }).and_then(|d| d.sync_all()) { Err(e) if !cannot_sync(&e) => Err(e), _ => Ok(()) }
}
/// Klasör eşitlemeyi hiç tanımayan dosya sistemi (EINVAL, EBADF, desteklenmiyor) ya da okunamayan klasör: yeniden
/// denemek bir şey değiştirmez, kalıcılık sistemin düzenine kalır. G/Ç hatası ve dolu disk bunlardan değildir.
#[cfg(not(windows))]
fn cannot_sync(e: &io::Error) -> bool { matches!(e.kind(), ErrorKind::InvalidInput | ErrorKind::Unsupported | ErrorKind::PermissionDenied) || e.raw_os_error() == Some(9) }
/// Ad değişikliğini Windows'ta `rename` diske işletir (WRITE_THROUGH).
#[cfg(windows)]
fn sync_dir(_: &Path) -> io::Result<()> { Ok(()) }

/// Adı değiştirir; hedef varsa yerine geçer.
#[cfg(not(windows))]
fn rename(from: &Path, to: &Path) -> io::Result<()> { std::fs::rename(from, to) }
#[cfg(windows)]
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" { fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32; }
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<u16>>();
    let (a, b) = (wide(from), wide(to));
    let mut left = 10;
    loop {
        // 1 | 8: MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH
        if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 9) } != 0 { return Ok(()); }
        // virüs tarayıcısı yeni dosyayı kısa süre açık tutabilir (5: erişim yok, 32: paylaşım ihlali)
        let e = io::Error::last_os_error();
        left -= 1;
        if left == 0 || !matches!(e.raw_os_error(), Some(5 | 32)) { return Err(e); }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

struct W(Vec<u8>);
impl W {
    fn u(&mut self, x: u64) { self.0.extend(x.to_le_bytes()) }
    fn f(&mut self, x: f32) { self.0.extend(x.to_le_bytes()) }
    fn fs(&mut self, x: &[f32]) { self.u(x.len() as u64); for x in x { self.f(*x) } }
}
struct R<'a>(&'a [u8]);
impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { if n > self.0.len() { return None; } let (a, b) = self.0.split_at(n); self.0 = b; Some(a) }
    fn u(&mut self) -> Option<u64> { Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?)) }
    fn f(&mut self) -> Option<f32> { Some(f32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    fn n(&mut self) -> Option<usize> { let n = self.u()? as usize; (n <= self.0.len()).then_some(n) }
    fn fs(&mut self) -> Option<Vec<f32>> { let n = self.n()?; (0..n).map(|_| self.f()).collect() }
}

/// Tek seferlik yazma; sürekli yazan, `Slot`u elinde tutar.
pub fn write(p: &Path, id: &[u8; 32], pop: &Population) -> io::Result<()> { Slot::open(p)?.write(id, 0, pop) }
fn encode(id: &[u8; 32], exam: u64, pop: &Population) -> Vec<u8> {
    let mut w = W(vec![]);
    w.0.extend(MAGIC); w.0.extend(id);
    w.u(pop.seed); w.u(pop.generation as u64); w.u(pop.support.to_bits()); w.u(pop.since as u64); w.f(pop.reached);
    let t = pop.tuning;
    w.fs(&[t.sigma, t.lr, t.momentum, t.families as f32]);
    w.u(pop.families.len() as u64);
    for f in &pop.families { w.u(f.id as u64); w.f(f.score); w.fs(&f.mean); w.fs(&f.speed); }
    w.u(pop.best.is_some() as u64);
    if let Some(b) = &pop.best {
        w.u(b.info.id); w.u(b.info.generation as u64); w.fs(&[b.info.value, b.support, b.mark]);
        w.u(b.genome.len() as u64); for g in &b.genome { w.0.extend(g.to_le_bytes()) }
    }
    w.u(pop.progress.stats.len() as u64);
    for s in &pop.progress.stats { w.u(s.generation as u64); w.u(s.alive as u64); w.u(s.families as u64); for x in [s.best, s.mean, s.rate_hz] { w.f(x) } }
    w.u(pop.progress.notes.len() as u64);
    for (g, t) in &pop.progress.notes { w.u(*g as u64); w.u(t.len() as u64); w.0.extend(t.as_bytes()) }
    w.u(exam);
    w.u(pop.best.as_ref().map_or(0, |b| b.family as u64));
    let digest = sha(&[&w.0]);
    w.0.extend(digest);
    w.0
}

/// Diskteki kaydı sürdürmek ya da yeni bir koşuya yer açmak için açar. Sürdürülemeyen (bozuk, başka kurallarla
/// evrilmiş) ya da `fresh` ile bırakılan kayıt kenara alınır, adı ikinci değerdir; alınamıyorsa hata döner ve
/// üstüne yazılmamalıdır. `slot` yoksa klasör yazılamıyordur: yalnız okunur.
pub fn resume(slot: Option<&Slot>, p: &Path, id: &[u8; 32], body: &Body, fresh: bool) -> io::Result<(Option<(Population, u64)>, Option<PathBuf>)> {
    let old = open(p, id, body);
    // ilk neslini bitirmemiş kayıt yalnız bir tohumdur, yedeklenmez
    let aside = if p.exists() && (old.is_none() || fresh && old.as_ref().is_some_and(|o| o.0.generation > 1)) { Some(slot.ok_or(ErrorKind::PermissionDenied)?.set_aside()?) } else { None };
    Ok((old.filter(|_| !fresh), aside))
}
/// Ailesi yazılmamış kayıttaki şampiyonun ailesi: `Newborn::id` aile sırasını taşır. O nesilden beri eleme ya da
/// yenilenme olduysa sıra değişmiştir ve gerçek aile bilinemez; yaşayan en iyi aile gösterilir.
fn origin(c: &Champion, families: &[Family], stats: &[GenStats], since: u32) -> u32 {
    let n = families.len();
    let same = c.id > 0 && c.generation > since && stats.iter().filter(|s| s.generation >= c.generation).all(|s| s.families as usize == n);
    families[if same { (c.id - 1) as usize % POP % n } else { 0 }].id
}

/// None: bozuk ya da başka kurallarla evrilmiş.
pub fn read(p: &Path, id: &[u8; 32], body: &Body) -> Option<Population> { open(p, id, body).map(|x| x.0) }
/// Kayıt ve rekorun alındığı sınavın kimliği (`exam_tag`).
pub fn open(p: &Path, id: &[u8; 32], body: &Body) -> Option<(Population, u64)> {
    let bytes = std::fs::read(p).ok()?;
    let (data, digest) = bytes.split_at(bytes.len().checked_sub(32)?);
    if sha(&[data]) != digest { return None; }
    let mut r = R(data);
    if r.take(8)? != MAGIC || r.take(32)? != id { return None; }
    let (seed, generation, support) = (r.u()?, r.u()? as u32, f64::from_bits(r.u()?));
    let (since, reached) = (r.u()? as u32, r.f()?);
    let t = r.fs()?;
    let size = body.layout.size();
    let families: Vec<Family> = (0..r.n()?).map(|_| Some(Family { id: r.u()? as u32, score: r.f()?, mean: r.fs()?, speed: r.fs()? })).collect::<Option<_>>()?;
    if t.len() != 4 || families.is_empty() || families.iter().any(|f| f.mean.len() != size || f.speed.len() != size) { return None; }
    let mut best = if r.u()? == 1 {
        let (id, generation, v) = (r.u()?, r.u()? as u32, r.fs()?);
        let genome: Vec<i16> = (0..r.n()?).map(|_| Some(i16::from_le_bytes(r.take(2)?.try_into().ok()?))).collect::<Option<_>>()?;
        if v.len() != 3 || !body.layout.valid(&genome) { return None; }
        Some(Best { info: Champion { id, generation, value: v[0], unsupported: v[1] == 0.0 }, genome, support: v[1], mark: v[2], family: 0 })
    } else { None };
    let stats: Vec<GenStats> = (0..r.n()?).map(|_| Some(GenStats { generation: r.u()? as u32, alive: r.u()? as u32, families: r.u()? as u32, best: r.f()?, mean: r.f()?, rate_hz: r.f()? })).collect::<Option<_>>()?;
    let notes = (0..r.n()?).map(|_| { let g = r.u()? as u32; let n = r.n()?; Some((g, String::from_utf8(r.take(n)?.into()).ok()?)) }).collect::<Option<_>>()?;
    let exam = r.u().unwrap_or(0);                               // ilk kayıtlarda yoktu
    let family = r.u();                                          // sonradan eklendi
    if let Some(b) = &mut best { b.family = family.map_or_else(|| origin(&b.info, &families, &stats, since), |f| f as u32); }
    Some((Population { seed, generation, support, tuning: Tuning { sigma: t[0], lr: t[1], momentum: t[2], families: t[3] as usize }, families, since, reached,
        progress: Progress { stats, champion: best.as_ref().map(|b| b.info.clone()), notes }, best }, exam))
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Klasör eşitlenemezse yazma başarılı sayılmaz; kenara alınan kayıt ise silinmez.
    #[cfg(not(windows))]
    #[test]
    fn unsynced_folder_is_not_a_saved_run() {
        let dir = std::env::temp_dir().join(format!("evrim-sinama-eslenmeyen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (body, p) = (crate::body::stand_in(false), path(&dir, "dort", "yuru"));
        let (pop, slot) = (Population::new(&body.layout, 5, Tuning::default(), 0.0), Slot::open(&p).unwrap());
        assert_eq!(slot.write(&[0; 32], 0, &pop).unwrap_err().raw_os_error(), Some(5));
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(std::fs::read(slot.set_aside().unwrap()).unwrap(), bytes);
        std::fs::remove_dir_all(dir).unwrap();
        for (code, fine) in [(22, true), (95, true), (9, true), (13, true), (5, false), (28, false), (122, false)] { assert_eq!(cannot_sync(&io::Error::from_raw_os_error(code)), fine, "{code}"); }
    }
}
