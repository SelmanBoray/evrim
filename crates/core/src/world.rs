//! Bir yaratığın bir denemesi: algı -> beyin -> kas -> fizik, 60 Hz. Aynı genom ve koşul, hangi iş
//! parçacığında ve kimlerle koşarsa koşsun aynı bitleri verir: her yaratığın kendi MuJoCo verisi vardır.
use crate::body::{Body, CTRL_DT, frame};
use crate::brain::Brain;
use crate::mj::Data;
use crate::rng::Rng;
use evrim_kontrat::{Pose, Side};
use std::sync::Arc;

/// Bir neslin herkese ortak koşulu: başlangıç sapması, itmeler ve dış destek (0..1).
#[derive(Clone, Copy, Debug)]
pub struct Cond { pub seed: u64, pub support: f64 }

/// value: ekranda gösterilen gerçek uzunluk; score: seçilimin baktığı puan.
#[derive(Clone, Copy, Debug, Default)]
pub struct Outcome { pub value: f64, pub score: f64, pub time: f64, pub alive: bool, pub rate_hz: f64 }

/// Takılabilir görev. Yeni beceri = bu arayüzün yeni bir uygulaması ve TASKS satırı.
pub trait Task: Sync + Send {
    fn key(&self) -> &'static str;
    /// Bir denemenin süresi (s).
    fn duration(&self) -> f64;
    /// Seçilimin tohumdan bağımsız kuralları; kayıt kimliğine girer.
    fn rules(&self) -> String;
    /// Her kontrol adımından sonra. false: yaratık elendi.
    fn after(&self, b: &Body, w: &mut World) -> bool;
    fn outcome(&self, b: &Body, w: &World) -> (f64, f64);
    /// Sıradaki neslin desteği; `held`: neslin ayakta kaldığı ortalama sürenin payı.
    fn next_support(&self, now: f64, held: f64) -> f64;
}
pub static TASKS: [&dyn Task; 1] = [&Walk];

#[derive(Clone, Debug, Default)]
struct Tally { path: f64, reach: [f64; 2], shaped: f64 }

pub struct World {
    pub body: Arc<Body>, pub d: Data, pub brain: Brain,
    pub t: f64, pub alive: bool, pub support: f64,
    /// Düşeli geçen süre (s).
    pub fallen: f64,
    pub command: Vec<f32>, pub contacts: Vec<bool>,
    x: Vec<f64>, pushes: Vec<(f64, [f64; 2])>, last: [f64; 2], feet0: [f64; 2], tally: Tally,
}

impl World {
    pub fn new(body: &Arc<Body>, genome: &[i16], c: Cond) -> World {
        let mut w = World {
            d: Data::new(&body.model), brain: Brain::new(&body.layout, genome), body: body.clone(), t: 0.0, alive: true, support: 0.0, fallen: 0.0,
            command: vec![0.0; body.motors.len()], contacts: vec![false; body.touch.len()], x: vec![], pushes: vec![], last: [0.0; 2], feet0: [0.0; 2], tally: Tally::default(),
        };
        w.start(c);
        w
    }
    /// Belleği yeniden ayırmadan başka bir deneme.
    pub fn restart(&mut self, genome: &[i16], c: Cond) { self.brain = Brain::new(&self.body.layout, genome); self.start(c); }

    fn start(&mut self, c: Cond) {
        let b = self.body.clone();
        let mut r = Rng::of(c.seed, 1, 0);
        self.d.reset();
        let q = self.d.qpos_mut();
        q.copy_from_slice(&b.rest);
        for m in &b.motors { q[m.qadr] = (q[m.qadr] + r.range(-0.04, 0.04)).clamp(m.lo, m.hi); }
        let (yaw, pitch) = (r.range(-0.04, 0.04), r.range(-0.03, 0.03));
        let r0 = [q[3], q[4], q[5], q[6]];
        q[3..7].copy_from_slice(&mul(mul([1.0, 0.0, 0.0, yaw / 2.0], [1.0, 0.0, pitch / 2.0, 0.0]), r0));
        q[2] += 0.01 * b.height;                                 // eklem sapması ayağı zemine gömmesin
        let v = self.d.qvel_mut();
        v[0] = r.range(-0.15, 0.25); v[1] = r.range(-0.08, 0.08); v[4] = r.range(-0.1, 0.1);
        self.pushes = (0..3).map(|k| (1.0 + 3.0 * k as f64 + r.range(0.0, 3.0), [r.range(-0.15, 0.15), r.range(-0.12, 0.12)])).collect();
        self.d.ctrl_mut().copy_from_slice(b.model.key(0).1);
        self.d.forward();
        (self.t, self.alive, self.support, self.fallen, self.tally) = (0.0, !self.d.diverged(), c.support, 0.0, Tally::default());
        self.command.fill(0.0);
        self.contacts.fill(false);
        self.last = [self.d.qpos()[0], self.d.qpos()[1]];
        self.feet0 = self.feet(&b, |_| true).map(|x| x.unwrap_or(self.last[0]));
    }
    /// Yan başına en ilerideki (seçilmiş) dokunma noktasının x'i. Orta hat algısı iki yana da sayılır.
    fn feet(&self, b: &Body, on: impl Fn(usize) -> bool) -> [Option<f64>; 2] {
        let mut r = [None; 2];
        for (_, t) in b.touch.iter().enumerate().filter(|(i, _)| on(*i)) {
            let x = self.d.site_xpos()[t.1 * 3];
            for (k, s) in [Side::Left, Side::Right].into_iter().enumerate() {
                if (t.2 == s || t.2 == Side::Middle) && r[k].is_none_or(|r| x > r) { r[k] = Some(x); }
            }
        }
        r
    }
    /// Kullanıcı dürtmesi ya da itme: bütün gövdeye hız ekler (m/s).
    pub fn poke(&mut self, dv: [f64; 3]) { for (v, d) in self.d.qvel_mut().iter_mut().zip(dv) { *v += d; } }

    /// Bir kontrol adımı. Elenen yaratığın beyni durur, bedeni kısa süre daha düşer.
    pub fn step(&mut self, task: &dyn Task, log: Option<&mut Vec<Vec<u8>>>) {
        let b = self.body.clone();
        if self.alive {
            b.sense(&self.d, &mut self.x);
            self.brain.control(&self.x, log);
            b.drive(&self.brain.out, self.d.ctrl_mut(), &mut self.command);
            if let Some(&(_, [x, y])) = self.pushes.iter().find(|p| p.0 >= self.t && p.0 < self.t + CTRL_DT) { self.poke([x, y, 0.0]); }
        }
        for _ in 0..b.substeps {
            if self.alive { self.lean(&b); }
            self.d.step();
        }
        if !self.alive { self.fallen += CTRL_DT; return; }
        self.t += CTRL_DT;
        for (c, t) in self.contacts.iter_mut().zip(&b.touch) { *c = self.d.sensors()[t.0] > 0.02 * b.mass * 9.81; }
        self.alive = !self.d.diverged() && task.after(&b, self);
        if !self.alive { self.d.xfrc_mut().fill(0.0); }
    }
    /// Dış destek, bir yürüme askısı gibi: gövdeyi dik ve ileri dönük tutan yaylı tork, alçaldıkça ağırlığı
    /// taşıyan kayış. İleri itmez. Pay azaldıkça ikisi de zayıflar.
    fn lean(&mut self, b: &Body) {
        if self.support <= 0.0 { return; }
        let (q, w) = (self.d.qpos(), self.d.body_velocity(b.root).0);
        let f = frame(&q[3..7]);
        // Tork tek cisme ve açık (explicit) uygulanır: sönüm, o cismin ataletinin bir fizik adımında
        // kaldırabileceğinden büyük olursa salınım büyür ve fizik patlar.
        let (dt, inertia) = (b.model.timestep(), b.model.body_inertia()[b.root * 3..][..3].iter().fold(f64::MAX, |a, i| a.min(*i)));
        let k = self.support * (b.mass * 9.81 * b.height).min(0.2 * inertia / (dt * dt));
        let c = self.support * (0.15 * b.mass * 9.81 * b.height).min(0.3 * inertia / dt);
        let r = b.root * 6;
        let lift = (0.2 + 4.0 * (1.0 - q[2] / b.height)).clamp(0.0, 1.0);
        let force = [0.0, 0.0, self.support * lift * b.mass * 9.81, k * f.up[1] - c * w[0], -k * f.up[0] - c * w[1], -0.3 * k * f.yaw - c * w[2]];
        self.d.xfrc_mut()[r..r + 6].copy_from_slice(&force);
    }
    pub fn outcome(&self, task: &dyn Task) -> Outcome {
        let (value, score) = task.outcome(&self.body, self);
        Outcome { value, score, time: self.t, alive: self.alive, rate_hz: self.brain.rate_hz() }
    }
    /// Bütün denemeyi baştan sona koşar (elenince durur).
    pub fn run(&mut self, task: &dyn Task) -> Outcome {
        let n = (task.duration() / CTRL_DT).round() as usize;
        for _ in 0..n { if !self.alive { break; } self.step(task, None); }
        self.outcome(task)
    }
    pub fn poses(&self, out: &mut Vec<Pose>) {
        let (p, q) = (self.d.xpos(), self.d.xquat());
        for b in 1..self.body.model.nbody {
            out.push(Pose { pos: std::array::from_fn(|k| p[b * 3 + k] as f32), quat: std::array::from_fn(|k| q[b * 4 + k] as f32) });
        }
    }
    /// Kas torku / tepe tork, 0..1.
    pub fn effort(&self) -> Vec<f32> {
        self.body.motors.iter().zip(self.d.act_force()).map(|(m, f)| (f / if *f > 0.0 { m.peak[1] } else { m.peak[0] }).clamp(0.0, 1.0) as f32).collect()
    }
}
fn mul(a: [f64; 4], b: [f64; 4]) -> [f64; 4] {
    let r = [a[0] * b[0] - a[1] * b[1] - a[2] * b[2] - a[3] * b[3], a[0] * b[1] + a[1] * b[0] + a[2] * b[3] - a[3] * b[2],
        a[0] * b[2] - a[1] * b[3] + a[2] * b[0] + a[3] * b[1], a[0] * b[3] + a[1] * b[2] - a[2] * b[1] + a[3] * b[0]];
    let n = r.iter().map(|x| x * x).sum::<f64>().sqrt();
    r.map(|x| x / n)
}

/// Yürüme. Uzunluk = gövdenin yerde ayak varken aldığı yol, ama iki yanın ayaklarının gerçekten bastığı
/// yerden ileri sayılmaz: öne düşmek ve uçmak metre kazandırmaz (sıçrayan gövdelerde uçuş sayılır).
pub struct Walk;
impl Walk {
    const PACE: f64 = 1.4;                 // bundan hızlısı puan getirmez (m/s), boy 1 m için; √boy ile ölçeklenir
    const LOW: f64 = 0.6;                  // gövde bu oranın altına inerse düştü sayılır
    const TILT: f64 = 0.5;                 // gövdenin yukarı ekseninin dikey payı (60°)
    fn pace(b: &Body) -> f64 { Self::PACE * b.height.sqrt() }
}
impl Task for Walk {
    fn key(&self) -> &'static str { "yuru" }
    fn duration(&self) -> f64 { 10.0 }
    fn rules(&self) -> String { format!("yuru 2 {} {} {} {}", Self::PACE, Self::LOW, Self::TILT, self.duration()) }
    fn after(&self, b: &Body, w: &mut World) -> bool {
        let (x, y, z) = (w.d.qpos()[0], w.d.qpos()[1], w.d.qpos()[2]);
        let f = frame(&w.d.qpos()[3..7]);
        let (dx, pace) = (x - w.last[0], Self::pace(b));
        w.last = [x, y];
        let ground = w.contacts.iter().any(|c| *c);
        if ground || b.hops { w.tally.path += dx.min(2.0 * pace * CTRL_DT); }
        let feet = w.feet(b, |i| w.contacts[i]);
        for k in 0..2 { if let Some(p) = feet[k] { w.tally.reach[k] = w.tally.reach[k].max(p - w.feet0[k]); } }
        let effort = w.effort().iter().map(|e| (e * e) as f64).sum::<f64>() / b.motors.len() as f64;
        let forward = if ground || b.hops { dx.clamp(-pace * CTRL_DT, pace * CTRL_DT) } else { 0.0 };
        w.tally.shaped += forward + CTRL_DT * pace * (0.25 - 0.15 * effort - 0.25 * (y.abs() / b.height).min(1.0) - 0.15 * (1.0 - f.yaw.cos()));
        z > Self::LOW * b.height && f.up[2] > Self::TILT
    }
    fn outcome(&self, b: &Body, w: &World) -> (f64, f64) {
        let walked = w.tally.path.min(w.tally.reach[0].min(w.tally.reach[1])).max(0.0);
        (walked, w.tally.shaped + walked.min(Self::pace(b) * w.t))        // hızlı koşmak puan getirmez
    }
    /// Yavaş azalır: destek hızlı çekilince popülasyon denge kurmayı öğrenemeden topluca düşüyor.
    fn next_support(&self, now: f64, held: f64) -> f64 {
        if now == 0.0 { return 0.0; }
        let next = if held > 0.6 { now - 0.01 } else if held < 0.35 { now + 0.01 } else { now };
        if next < 0.005 { 0.0 } else { next.min(1.0) }
    }
}
