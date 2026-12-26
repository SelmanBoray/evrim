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
/// Soyların başlangıcından sayılan bu nesillerde en zayıf ailelerin yarısı elenir.
const CULLS: [u32; 6] = [2, 4, 8, 16, 40, 80];
/// Bu kadar nesilde hâlâ yürüyemeyen (Task::learned) soy tükenmiş sayılır, yerine yeni aileler doğar. Bu
/// nesiller ucuzdur: yaratıklar bir iki saniyede düşer.
const PATIENCE: u32 = 180;
/// Şampiyonluk sınavının hiçbir nesilde kullanılmayan koşulları.
pub const EXAM: usize = 16;
/// Kısa sınavı geçenin asıl puanını veren uzun sınav.
pub const FINAL: usize = 64;
const EXAM_SEED: u64 = 0x5EED_E8A4;

#[derive(Clone, Copy, Debug)]
pub struct Tuning { pub sigma: f32, pub lr: f32, pub momentum: f32, pub families: usize }
impl Default for Tuning { fn default() -> Self { Tuning { sigma: 0.12, lr: 0.04, momentum: 0.8, families: 64 } } }

/// Aile ortalaması ve hızı, genin yayılımı cinsinden.
#[derive(Clone, Debug)]
pub struct Family { pub id: u32, pub mean: Vec<f32>, pub speed: Vec<f32>, pub score: f32 }
#[derive(Clone, Debug)]
pub struct Best { pub info: Champion, pub genome: Vec<i16>, pub support: f32, /** sınav puanı */ pub mark: f32, /** doğduğu ailenin numarası */ pub family: u32 }

#[derive(Clone, Debug)]
pub struct Population {
    pub seed: u64, pub generation: u32, pub support: f64, pub tuning: Tuning,
    pub families: Vec<Family>, /** yaşayan soyların başladığı nesil ve o zamandan beri en iyi sınav (m) */ pub since: u32, pub reached: f32, pub best: Option<Best>, pub progress: Progress,
}

pub struct Newborn { pub id: u64, pub family: usize, pub genome: Vec<i16>, /** gürültü tohumu ve işareti; 0: ortalama */ sign: f32, noise: u64 }

impl Population {
    pub fn new(l: &Layout, seed: u64, tuning: Tuning, support: f64) -> Population {
        let families = Self::settlers(l, seed, tuning.families, 0);
        Population { seed, generation: 1, support, tuning, families, since: 0, reached: 0.0, best: None, progress: Progress::default() }
    }
    fn settlers(l: &Layout, seed: u64, n: usize, first: u32) -> Vec<Family> {
        (0..n as u32).map(|i| {
            let id = first + i;
            let g = l.random(&mut Rng::of(seed, 2, id as u64));
            let mean = g.iter().zip(&l.genes).map(|(x, k)| *x as f32 / k.spread).collect();
            Family { id, mean, speed: vec![0.0; l.size()], score: 0.0 }
        }).collect()
    }
    /// Ailenin rengi: altın oran, komşu numaralar uzak renkler alır.
    pub fn hue(id: u32) -> f32 { (id as f32 * 0.618_034).fract() }
    pub fn cond(&self) -> Cond { Cond { seed: mix(mix(self.seed ^ 0xC0).wrapping_add(self.generation as u64)), support: self.support } }

    fn noise(l: &Layout, seed: u64) -> Vec<f32> { let mut r = Rng::new(seed); let mut e: Vec<f32> = (0..l.size()).map(|_| r.normal() as f32).collect(); l.shape(&mut e); e }
    fn express(l: &Layout, z: impl Iterator<Item = f32>) -> Vec<i16> { l.round(&z.zip(&l.genes).map(|(z, k)| z * k.spread).collect::<Vec<_>>()) }

    /// En iyi ailenin ortalaması.
    pub fn mean_genome(&self, l: &Layout) -> Vec<i16> {
        let f = self.families.iter().max_by(|a, b| a.score.total_cmp(&b.score).then(b.id.cmp(&a.id))).unwrap();
        Self::express(l, f.mean.iter().copied())
    }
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
        let far = (0..POP).max_by(|a, b| out[*a].value.total_cmp(&out[*b].value).then(b.cmp(a))).unwrap();
        self.progress.stats.push(GenStats {
            generation: self.generation, best: out[far].value as f32, mean: (out.iter().map(|o| o.value).sum::<f64>() / POP as f64) as f32,
            alive: out.iter().filter(|o| o.alive).count() as u32, rate_hz: (out.iter().map(|o| o.rate_hz).sum::<f64>() / POP as f64) as f32, families: self.families.len() as u32,
        });
        self.examine(body, task, born, [top, far], out);

        let t = self.tuning;
        let families = std::mem::take(&mut self.families);
        self.families = families.into_par_iter().enumerate().map(|(f, mut fam)| {
            let mine: Vec<usize> = (0..POP).filter(|i| born[*i].family == f).collect();
            let mut order: Vec<usize> = mine.iter().copied().filter(|i| born[*i].sign != 0.0).collect();
            fam.score = (mine.iter().map(|i| score(*i)).sum::<f64>() / mine.len() as f64) as f32;
            if order.len() < 2 { fam.score = score(mine[0]).max(fam.score as f64) as f32; }
            // sıra ağırlıkları: en iyi +0.5, en kötü -0.5; çiftin farkı gürültü
            // yönüne ağırlık verir
            order.sort_by(|a, b| score(*a).total_cmp(&score(*b)).then(a.cmp(b)));
            let n = order.len();
            if n >= 2 {
                let mut step = vec![0f32; l.size()];
                let mut weights: Vec<(u64, f32)> = vec![];
                for i in &order {
                    // eşit puanlar eşit sıra alır: farksız çift birbirini götürür, ortalama sebepsiz kaymaz
                    let (low, same) = (order.iter().filter(|j| score(**j) < score(*i)).count(), order.iter().filter(|j| score(**j) == score(*i)).count());
                    let w = ((low as f32 + 0.5 * (same - 1) as f32) / (n - 1) as f32 - 0.5) * born[*i].sign;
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
        let age = self.generation - self.since;
        if CULLS.contains(&age) && self.families.len() > 1 {
            self.families.sort_by(|a, b| b.score.total_cmp(&a.score).then(a.id.cmp(&b.id)));
            self.families.truncate(self.families.len().div_ceil(2));
            if self.families.len() == 1 { self.progress.notes.push((self.generation, format!("Popülasyon tek aileye kaldı: {}", self.families[0].id + 1))); }
        }
        if age >= PATIENCE && !task.learned(body, self.reached as f64) {
            let first = self.families.iter().map(|f| f.id).max().unwrap() + 1;
            self.families = Self::settlers(l, self.seed, t.families, first);
            (self.since, self.reached) = (self.generation, 0.0);
            self.progress.notes.push((self.generation, format!("{age} nesilde yürümeyi öğrenemeyen soylar tükendi, yerlerine rastgele beyinli {} yeni aile geldi", t.families)));
        }
        let held = out.iter().map(|o| o.time).sum::<f64>() / (POP as f64 * task.duration());
        let next = task.next_support(self.support, held);
        if next == 0.0 && self.support > 0.0 { self.progress.notes.push((self.generation, "Dış destek bitti: artık kendi dengeleriyle yürüyorlar".into())); }
        self.support = next;
        self.generation += 1;
    }

    /// Şampiyonluk: neslin en yüksek puanlısı, en uzağa gideni ve en iyi ailenin ortalaması, hep aynı görülmemiş koşullarda sınanır. Tek
    /// denemede öne çıkan çoğunlukla şanslıdır; sınavı kazanan genellikle ortalamadır.
    fn examine(&mut self, body: &Arc<Body>, task: &dyn Task, born: &[Newborn], [top, far]: [usize; 2], out: &[Outcome]) {
        if self.generation > 40 && self.generation % 4 != 0 { return; }
        let nf = self.families.len();
        let total = |f: usize| (0..POP).filter(|i| born[*i].family == f).map(|i| out[i].score).sum::<f64>();
        let first = (0..nf).max_by(|a, b| total(*a).total_cmp(&total(*b)).then(b.cmp(a))).unwrap();
        let mut who = vec![top, born.iter().position(|b| b.family == first && b.sign == 0.0).unwrap(), far];
        who.sort_unstable();
        who.dedup();
        let g: Vec<&[i16]> = who.iter().map(|i| &born[*i].genome[..]).collect();
        let marks = exam(body, task, &g, EXAM, self.support);
        for (i, m) in who.iter().zip(marks) {
            self.reached = self.reached.max(m.value as f32);
            // destekle alınan puan, desteksiz alınanın önüne geçmez
            let now = self.support as f32;
            let beats = |mark: f64| self.best.as_ref().is_none_or(|b| b.support > 0.0 && now == 0.0 || (b.support > 0.0) == (now > 0.0) && mark as f32 > b.mark);
            if !beats(m.score) { continue; }
            // yüzlerce adaydan kısa sınavı geçen biraz da şanslıdır: puanını uzun sınav verir
            let m = exam(body, task, &[&born[*i].genome[..]], FINAL, self.support)[0];
            let mark = m.score as f32;
            if !beats(m.score) { continue; }
            let info = Champion { id: born[*i].id, generation: self.generation, value: m.value as f32, unsupported: now == 0.0 };
            self.best = Some(Best { info: info.clone(), genome: born[*i].genome.clone(), support: now, mark, family: self.families[born[*i].family].id });
            self.progress.champion = Some(info);
        }
    }
}

/// Bir genomun sınav ortalaması; alive: ayakta kalanların payı.
#[derive(Clone, Copy, Debug)]
pub struct Mark { pub value: f64, pub score: f64, pub alive: f64 }
/// Görülmemiş koşullarda sınav.
pub fn exam(body: &Arc<Body>, task: &dyn Task, genomes: &[&[i16]], n: usize, support: f64) -> Vec<Mark> {
    let r: Vec<Outcome> = (0..genomes.len() * n).into_par_iter().map(|k| {
        World::new(body, genomes[k / n], Cond { seed: mix(EXAM_SEED ^ (n as u64) << 32 ^ (k % n) as u64), support }).run(task)
    }).collect();
    r.chunks(n).map(|c| { let m = |f: fn(&Outcome) -> f64| c.iter().map(f).sum::<f64>() / n as f64; Mark { value: m(|o| o.value), score: m(|o| o.score), alive: m(|o| o.alive as u8 as f64) } }).collect()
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
