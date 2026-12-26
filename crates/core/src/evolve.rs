//! Evrim: aileler halinde evrim stratejisi (ES). Türev, örnek hareket ya da elle yazılmış genom yoktur.
//!
//! Her aile bir ortalama genom taşır (float; çipe giderken tamsayıya yuvarlanır). Nesil, ailelerin
//! ortalamasından ayna çiftleri (ortalama ± gürültü) olarak doğar; ortalama, yavruların sıralamasıyla
//! ağırlıklı gürültüye doğru kayar. Başta çok ve küçük aile vardır (rastgele beyinlerin taraması);
//! aileler elendikçe yerleri kalanlara geçer. Her ailenin ilk bireyi ortalamanın kendisidir.
use crate::body::Body;
use crate::brain::Layout;
use crate::rng::{Rng, mix};
use crate::world::{Cond, Outcome, Task, World};
use evrim_kontrat::{Champion, GenStats, Progress};
use rayon::prelude::*;
use std::sync::Arc;

pub const POP: usize = 128;
/// Bu nesillerde en zayıf ailelerin yarısı elenir.
const CULLS: [u32; 6] = [2, 4, 8, 16, 40, 80];
/// Şampiyonluk sınavının hiçbir nesilde kullanılmayan koşulları.
pub const EXAM: usize = 8;
const EXAM_SEED: u64 = 0x5EED_E8A4;

#[derive(Clone, Copy, Debug)]
pub struct Tuning { pub sigma: f32, pub lr: f32, pub momentum: f32, pub families: usize }
impl Default for Tuning { fn default() -> Self { Tuning { sigma: 0.12, lr: 0.15, momentum: 0.8, families: 64 } } }

/// Aile ortalaması ve hızı, genin yayılımı cinsinden.
#[derive(Clone, Debug)]
pub struct Family { pub id: u32, pub mean: Vec<f32>, pub speed: Vec<f32>, pub score: f32 }
#[derive(Clone, Debug)]
pub struct Best { pub info: Champion, pub genome: Vec<i16>, pub support: f32 }

#[derive(Clone, Debug)]
pub struct Population {
    pub seed: u64, pub generation: u32, pub support: f64, pub tuning: Tuning,
    pub families: Vec<Family>, pub best: Option<Best>, pub progress: Progress,
}

pub struct Newborn { pub id: u64, pub family: usize, pub genome: Vec<i16>, /** gürültü tohumu ve işareti; 0: ortalama */ sign: f32, noise: u64 }

impl Population {
    pub fn new(l: &Layout, seed: u64, tuning: Tuning, support: f64) -> Population {
        let families = (0..tuning.families).map(|i| {
            let g = l.random(&mut Rng::of(seed, 2, i as u64));
            let mean = g.iter().zip(&l.genes).map(|(x, k)| *x as f32 / k.spread).collect();
            Family { id: i as u32, mean, speed: vec![0.0; l.size()], score: 0.0 }
        }).collect();
        Population { seed, generation: 1, support, tuning, families, best: None, progress: Progress::default() }
    }
    /// Ailenin rengi: altın oran, komşu numaralar uzak renkler alır.
    pub fn hue(id: u32) -> f32 { (id as f32 * 0.618_034).fract() }
    pub fn cond(&self) -> Cond { Cond { seed: mix(mix(self.seed ^ 0xC0).wrapping_add(self.generation as u64)), support: self.support } }

    fn noise(l: &Layout, seed: u64) -> Vec<f32> { let mut r = Rng::new(seed); (0..l.size()).map(|_| r.normal() as f32).collect() }
    fn express(l: &Layout, z: impl Iterator<Item = f32>) -> Vec<i16> { l.round(&z.zip(&l.genes).map(|(z, k)| z * k.spread).collect::<Vec<_>>()) }

    /// Bu neslin yaratıkları. Yalnız durumdan hesaplanır: kayıttan dönünce aynı nesil doğar.
    pub fn newborns(&self, l: &Layout) -> Vec<Newborn> {
        let nf = self.families.len();
        (0..POP).into_par_iter().map(|i| {
            let (f, k) = (i % nf, i / nf);
            let fam = &self.families[f];
            let noise = mix(mix(self.seed ^ self.generation as u64) ^ ((fam.id as u64) << 32 | (k as u64 + 1) / 2));
            let sign = if k == 0 { 0.0 } else if k % 2 == 1 { 1.0 } else { -1.0 };
            let genome = if k == 0 { Self::express(l, fam.mean.iter().copied()) } else {
                Self::express(l, fam.mean.iter().zip(Self::noise(l, noise)).map(|(m, e)| m + sign * self.tuning.sigma * e))
            };
            Newborn { id: (self.generation as u64 - 1) * POP as u64 + i as u64 + 1, family: f, genome, sign, noise }
        }).collect()
    }

    /// Neslin sonucunu işler ve sonrakini hazırlar.
    pub fn evolve(&mut self, body: &Arc<Body>, task: &dyn Task, born: &[Newborn], out: &[Outcome]) {
        let l = &body.layout;
        let score = |i: usize| if out[i].score.is_finite() { out[i].score } else { -1e9 };
        let top = (0..POP).max_by(|a, b| score(*a).total_cmp(&score(*b)).then(b.cmp(a))).unwrap();
        self.progress.stats.push(GenStats {
            generation: self.generation, best: out[top].value as f32, mean: (out.iter().map(|o| o.value).sum::<f64>() / POP as f64) as f32,
            alive: out.iter().filter(|o| o.alive).count() as u32, rate_hz: (out.iter().map(|o| o.rate_hz).sum::<f64>() / POP as f64) as f32, families: self.families.len() as u32,
        });
        self.examine(body, task, born, top, out);

        let t = self.tuning;
        let families = std::mem::take(&mut self.families);
        self.families = families.into_par_iter().enumerate().map(|(f, mut fam)| {
            let mine: Vec<usize> = (0..POP).filter(|i| born[*i].family == f).collect();
            let mut order: Vec<usize> = mine.iter().copied().filter(|i| born[*i].sign != 0.0).collect();
            fam.score = (mine.iter().map(|i| score(*i)).sum::<f64>() / mine.len() as f64) as f32;
            if order.len() < 2 { fam.score = score(mine[0]).max(fam.score as f64) as f32; }
            // sıra ağırlıkları: en iyi +0.5, en kötü -0.5; çiftin farkı gürültü yönüne ağırlık verir
            order.sort_by(|a, b| score(*a).total_cmp(&score(*b)).then(a.cmp(b)));
            let n = order.len();
            if n >= 2 {
                let mut step = vec![0f32; l.size()];
                let mut weights: Vec<(u64, f32)> = vec![];
                for (r, i) in order.iter().enumerate() {
                    let w = (r as f32 / (n - 1) as f32 - 0.5) * born[*i].sign;
                    match weights.iter_mut().find(|x| x.0 == born[*i].noise) { Some(x) => x.1 += w, None => weights.push((born[*i].noise, w)) }
                }
                weights.sort_by_key(|w| w.0);
                let norm = weights.iter().map(|w| w.1 * w.1).sum::<f32>().sqrt().max(1e-6);
                for (seed, w) in weights { for (s, e) in step.iter_mut().zip(Self::noise(l, seed)) { *s += w / norm * e; } }
                for ((m, v), (s, k)) in fam.mean.iter_mut().zip(&mut fam.speed).zip(step.iter().zip(&l.genes)) {
                    *v = t.momentum * *v + (1.0 - t.momentum) * s;
                    *m = (*m + t.lr * *v).clamp(k.lo as f32 / k.spread, k.hi as f32 / k.spread);
                }
            }
            fam
        }).collect();
        if CULLS.contains(&self.generation) && self.families.len() > 1 {
            self.families.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.id.cmp(&b.id)));
            self.families.truncate(self.families.len().div_ceil(2));
            if self.families.len() == 1 { self.progress.notes.push((self.generation, format!("Popülasyon tek aileye kaldı: {}", self.families[0].id + 1))); }
        }
        let held = out.iter().map(|o| o.time).sum::<f64>() / (POP as f64 * task.duration());
        let next = task.next_support(self.support, held);
        if next == 0.0 && self.support > 0.0 { self.progress.notes.push((self.generation, "Dış destek bitti: artık kendi dengeleriyle yürüyorlar".into())); }
        self.support = next;
        self.generation += 1;
    }

    /// Şampiyonluk: neslin en iyisi ve onun ailesinin ortalaması, görülmemiş koşullarda sınanır.
    fn examine(&mut self, body: &Arc<Body>, task: &dyn Task, born: &[Newborn], top: usize, out: &[Outcome]) {
        let mean = born.iter().position(|b| b.family == born[top].family && b.sign == 0.0).unwrap();
        let mut who = vec![top, mean];
        who.dedup();
        // şampiyona yaklaşamayan nesil sınava girmez
        // Desteksiz en az 1 m yürüyen, destekle yürüyen herkesin önündedir; destekle alınan metre az sayılır.
        let worth = |value: f32, support: f32| if support == 0.0 && value >= 1.0 { 1000.0 + value } else { value * (1.0 - 0.7 * support) };
        let now = self.support as f32;
        if let Some(b) = &self.best && worth(out[top].value as f32 / 0.7, now) < worth(b.info.value, b.support) { return; }
        let g: Vec<&[i16]> = who.iter().map(|i| &born[*i].genome[..]).collect();
        let marks = exam(body, task, &g, EXAM, self.support);
        for (k, i) in who.iter().enumerate() {
            let value = marks[k].0 as f32;
            let better = self.best.as_ref().is_none_or(|b| worth(value, now) > worth(b.info.value, b.support));
            if better {
                let info = Champion { id: born[*i].id, generation: self.generation, value, unsupported: self.support == 0.0 };
                self.best = Some(Best { info: info.clone(), genome: born[*i].genome.clone(), support: self.support as f32 });
                self.progress.champion = Some(info);
            }
        }
    }
}

/// Görülmemiş koşullarda sınav: genom başına (ortalama metre, ayakta kalanların payı).
pub fn exam(body: &Arc<Body>, task: &dyn Task, genomes: &[&[i16]], n: usize, support: f64) -> Vec<(f64, f64)> {
    let r: Vec<Outcome> = (0..genomes.len() * n).into_par_iter().map(|k| {
        World::new(body, genomes[k / n], Cond { seed: mix(EXAM_SEED ^ (n as u64) << 32 ^ (k % n) as u64), support }).run(task)
    }).collect();
    r.chunks(n).map(|c| (c.iter().map(|o| o.value).sum::<f64>() / n as f64, c.iter().filter(|o| o.alive).count() as f64 / n as f64)).collect()
}

/// Bütün nesli olabildiğince hızlı koşar. Dünyalar nesiller arasında yeniden kullanılır.
pub fn evaluate(worlds: &mut Vec<World>, body: &Arc<Body>, task: &dyn Task, born: &[Newborn], c: Cond) -> Vec<Outcome> {
    prepare(worlds, body, born, c);
    worlds.par_iter_mut().with_max_len(1).map(|w| w.run(task)).collect()
}
pub fn prepare(worlds: &mut Vec<World>, body: &Arc<Body>, born: &[Newborn], c: Cond) {
    if worlds.len() != born.len() || !Arc::ptr_eq(&worlds[0].body, body) {
        *worlds = born.par_iter().map(|b| World::new(body, &b.genome, c)).collect();
    } else {
        worlds.par_iter_mut().zip(born).for_each(|(w, b)| w.restart(&b.genome, c));
    }
}
