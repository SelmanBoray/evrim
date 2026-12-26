//! Kayıt: tek dosya, sonunda SHA-256 özeti. Başında kuralların kimliği durur; kimliği tutmayan ya da
//! bozuk kayıt silinmez, üstüne yazılmaz, `-eski-N` adıyla kenara alınır.
use crate::body::Body;
use crate::evolve::{Best, Family, Population, Tuning};
use crate::rng::Rng;
use crate::world::{Cond, Task, World};
use evrim_kontrat::{Champion, GenStats, Progress};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const MAGIC: &[u8; 8] = b"EVRIM3D2";
fn sha(parts: &[&[u8]]) -> [u8; 32] { let mut h = Sha256::new(); for p in parts { h.update((p.len() as u64).to_le_bytes()); h.update(p); } h.finalize().into() }

/// Kuralların kimliği: gövde dosyası, görev kuralları ve iki sabit beynin kısa koşusu. Koşu; beyin, algı,
/// kas, destek ve fizik kodundaki her değişikliği elle tutulan bir sürüm numarası olmadan yakalar.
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
/// Kaydı silmeden boş bir ada taşır.
pub fn set_aside(p: &Path) -> std::io::Result<PathBuf> {
    let stem = p.file_stem().unwrap().to_string_lossy().into_owned();
    let to = (1..).map(|k| p.with_file_name(format!("{stem}-eski-{k}.evrim"))).find(|q| !q.exists()).unwrap();
    std::fs::rename(p, &to)?;
    Ok(to)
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

pub fn write(p: &Path, id: &[u8; 32], pop: &Population) -> std::io::Result<()> {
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
    let digest = sha(&[&w.0]);
    w.0.extend(digest);
    std::fs::create_dir_all(p.parent().unwrap())?;
    let tmp = p.with_extension("tmp");
    std::fs::write(&tmp, &w.0)?;
    std::fs::rename(tmp, p)
}

/// None: bozuk ya da başka kurallarla evrilmiş.
pub fn read(p: &Path, id: &[u8; 32], body: &Body) -> Option<Population> {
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
    let best = if r.u()? == 1 {
        let (id, generation, v) = (r.u()?, r.u()? as u32, r.fs()?);
        let genome: Vec<i16> = (0..r.n()?).map(|_| Some(i16::from_le_bytes(r.take(2)?.try_into().ok()?))).collect::<Option<_>>()?;
        if v.len() != 3 || !body.layout.valid(&genome) { return None; }
        Some(Best { info: Champion { id, generation, value: v[0], unsupported: v[1] == 0.0 }, genome, support: v[1], mark: v[2] })
    } else { None };
    let stats = (0..r.n()?).map(|_| Some(GenStats { generation: r.u()? as u32, alive: r.u()? as u32, families: r.u()? as u32, best: r.f()?, mean: r.f()?, rate_hz: r.f()? })).collect::<Option<_>>()?;
    let notes = (0..r.n()?).map(|_| { let g = r.u()? as u32; let n = r.n()?; Some((g, String::from_utf8(r.take(n)?.into()).ok()?)) }).collect::<Option<_>>()?;
    Some(Population { seed, generation, support, tuning: Tuning { sigma: t[0], lr: t[1], momentum: t[2], families: t[3] as usize }, families, since, reached,
        progress: Progress { stats, champion: best.as_ref().map(|b| b.info.clone()), notes }, best })
}
