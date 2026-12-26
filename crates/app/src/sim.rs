//! Motor ile sahne arasındaki tek kapı: kareleri alır, iki kare arasını doldurur, eksenleri çevirir.
//! Sim ekseni (x ileri, y sol, z yukarı) -> Bevy ekseni (x ileri, y yukarı, z sağ): (x, z, -y).
use bevy::prelude::*;
use evrim_kontrat::{Command, *};
use std::{collections::VecDeque, f32::consts::FRAC_PI_2, sync::{Arc, Mutex}, time::Instant};

/// Fiziğin kontrol adımı (s).
const STEP: f64 = 1.0 / 60.0;

#[derive(Resource)]
pub struct Sim {
    engine: Mutex<Option<Box<dyn Engine>>>,
    pub bodies: Arc<Vec<BodyInfo>>,
    /// Motorun son karesi (sayılar bundan yazılır); çizilen poz, `play` anına göre arabellekten gelir.
    pub cur: Option<Arc<Snapshot>>,
    buf: VecDeque<Arc<Snapshot>>, play: f64,
    /// Makine yüklüyken kareler geç gelir: saat o kadar daha geriden gelir (s).
    slack: f64,
    /// Çizim saatine gelince verilecek tikler: (an, tik numarası, satır).
    queue: VecDeque<(f64, u64, Vec<u8>)>, whose: (u64, usize, u32, Mode),
    /// Bu karede sırası gelen tikler. Her tik bir kez verilir.
    pub due: Vec<(u64, Vec<u8>)>,
    /// Kayıt sorunu gibi, geçene kadar ekranda duran ileti.
    pub trouble: Option<Arc<str>>,
    pub progress: Arc<Progress>, pub ground: Arc<Ground>, pub ground_rev: u32,
    /// Yaratık başına ekranda verilen kulvar kayması (sim y): motorda herkes y = 0 çevresinde koşar.
    pub lanes: Vec<f32>,
    /// Ara doldurulmuş pozlar, sim ekseninde, kulvar kayması eklenmiş.
    pub poses: Vec<(Vec3, Quat)>,
    /// Bu karede yeni gelen anlık görüntü var mı.
    pub fresh: bool,
    /// Sürünün çizeceği beden ve yaratık sayısı; menüde seçili beden tek başına durur.
    pub show: (usize, usize),
    /// Ölçüm: çizim saatinin yeni kare beklediği kareler, son kareden bu yana en uzun bekleme (s).
    pub stalls: u32, pub gap: f32, arrived: Instant,
}
pub const LANE: f32 = 1.2;

pub fn sim_to_bevy(p: Vec3) -> Vec3 { Vec3::new(p.x, p.z, -p.y) }
pub fn axis_quat() -> Quat { Quat::from_rotation_x(-FRAC_PI_2) }
/// 0 ortada, sonrakiler sırayla sağa sola.
fn lane(i: usize) -> f32 { LANE * (i as f32 * 0.5).ceil() * if i % 2 == 0 { 1.0 } else { -1.0 } }

impl Sim {
    pub fn new(engine: Box<dyn Engine>) -> Self {
        let bodies = engine.bodies();
        Self {
            engine: Mutex::new(Some(engine)), bodies, cur: None, buf: VecDeque::new(), play: 0.0, slack: 0.0, queue: VecDeque::new(), whose: (0, 0, 0, Mode::Idle), due: vec![],
            trouble: None, progress: Arc::default(), ground: Arc::default(), ground_rev: 0, lanes: vec![], poses: vec![], fresh: false, show: (0, 0), stalls: 0, gap: 0.0, arrived: Instant::now(),
        }
    }
    pub fn send(&self, c: Command) { if let Some(e) = self.engine.lock().unwrap().as_mut() { e.send(c); } }
    pub fn saved(&self, body: usize, skill: usize) -> Option<Progress> { self.engine.lock().unwrap().as_ref()?.saved(body, skill) }
    pub fn mode(&self) -> Mode { self.cur.as_ref().map_or(Mode::Idle, |c| c.mode) }
    pub fn body(&self) -> Option<&BodyInfo> { self.cur.as_ref().map(|c| &self.bodies[c.body]) }
    /// Yaratığın kök konumu, Bevy ekseninde.
    pub fn root(&self, i: usize) -> Option<Vec3> { let n = self.body()?.parts.len(); self.poses.get(i * n).map(|p| sim_to_bevy(p.0)) }
    /// Beyni gösterilen yaratık. Seçim değişince motorun yeni beyni göndermesi bir iki kare sürer; halka ve levha
    /// spike'larla aynı anda geçer ki bir beynin tikleri başka bir yaratığın adıyla görünmesin.
    pub fn shown(&self, ui: &crate::state::Ui) -> Option<usize> { let c = self.cur.as_ref()?; ui.focus.map(|i| c.focus.as_ref().map_or(i, |f| f.creature)) }
    /// Kapanışı başlatır, beklemez; sonucu `closed` söyler (None: sürüyor, false: kaydedilemedi).
    pub fn quit(&self) { if let Some(e) = self.engine.lock().unwrap().as_mut() { e.quit(); } }
    pub fn closed(&self) -> Option<bool> { self.engine.lock().unwrap().as_ref().map_or(Some(true), |e| e.closed()) }
    /// Motoru bırakır; koşu kaydedilmediyse kaydedilir, iş parçacıkları biter.
    pub fn close(&self) { drop(self.engine.lock().unwrap().take()); }

    fn receive(&mut self, n: Arc<Snapshot>, delay: f64) {
        let who = (n.run, n.focus.as_ref().map_or(0, |f| f.creature), n.generation, n.mode);
        let cut = self.buf.back().is_none_or(|b| (b.run, b.generation, b.mode, b.poses.len()) != (n.run, n.generation, n.mode, n.poses.len()) || n.time < b.time || n.clock < b.clock);
        if cut { self.buf.clear(); self.play = n.clock - delay; }
        if cut || who != self.whose { self.queue.clear(); self.whose = who; }
        if let Some(f) = &n.focus {
            let k = f.ticks.len();
            let from = self.buf.back().map_or(n.clock - STEP, |b| b.clock);
            for (i, t) in f.ticks.iter().enumerate() { self.queue.push_back((from + (n.clock - from) * (i + 1) as f64 / k as f64, f.first_tick + i as u64, t.clone())); }
        }
        if self.buf.back().is_some_and(|b| b.clock == n.clock) { self.buf.pop_back(); }
        self.buf.push_back(n.clone());
        self.cur = Some(n);
    }
}

/// Motorun karelerini alır ve çizim saatini ilerletir. Saat, son karenin bir adım kadar gerisinde kendi
/// hızında akar: kareler düzensiz gelse de hareket titremez, ağır çekimde de ara kareler dolar.
pub fn poll(mut sim: ResMut<Sim>, ui: Res<crate::state::Ui>, time: Res<Time>) {
    let s = &mut *sim;
    (s.fresh, s.gap) = (false, s.arrived.elapsed().as_secs_f32());
    s.due.clear();
    let (snap, prog, ground, trouble) = { let mut e = s.engine.lock().unwrap(); let Some(e) = e.as_mut() else { return }; (e.poll(), e.progress(), e.ground(), e.trouble()) };
    if s.trouble != trouble { s.trouble = trouble; }
    if !Arc::ptr_eq(&prog, &s.progress) { s.progress = prog; }
    let speed = ui.speed as f64;
    let delay = STEP.max(speed * STEP) + (0.006 + s.slack) * speed;
    s.slack = (s.slack - 0.002 * time.delta_secs_f64()).max(0.0);
    if let Some(n) = snap { s.receive(n, delay); s.fresh = true; s.arrived = Instant::now(); }
    if ui.menu {
        s.show = (ui.body, 1);
        s.poses = s.bodies[ui.body].parts.iter().map(|p| vq(&p.rest)).collect();
        return;
    }
    let Some(cur) = s.cur.clone() else { return };
    // Bozuk zemin yalnız şampiyon tekrarınındır; karesi gelmeden kurulmaz.
    if !Arc::ptr_eq(&ground, &s.ground) && (ground.blocks.is_empty() || cur.mode == Mode::Champion) { s.ground = ground; s.ground_rev += 1; }
    s.show = (cur.body, if cur.poses.is_empty() || cur.mode == Mode::Turbo { 0 } else { cur.creatures.len() });
    if s.lanes.len() != cur.creatures.len() { s.lanes = (0..cur.creatures.len()).map(lane).collect(); }

    let end = cur.clock;
    if cur.paused { s.play = end; } else {
        let late = end - delay - s.play;
        s.play = if late > 0.1 + 0.2 * speed { end - delay } else { s.play + time.delta_secs_f64() * speed * (1.0 + (late / (0.2 * speed)).clamp(-0.12, 0.25)) };
        if s.play > end { s.play = end; s.stalls += 1; if cur.mode != Mode::Turbo { s.slack = (s.slack + 0.005).min(0.045); } }
    }
    while s.buf.len() > 1 && s.buf[1].clock <= s.play { s.buf.pop_front(); }
    while s.queue.front().is_some_and(|q| q.0 <= s.play + 1e-9) { let q = s.queue.pop_front().unwrap(); s.due.push((q.1, q.2)); }
    let (a, b) = (s.buf[0].clone(), s.buf.get(1).unwrap_or(&s.buf[0]).clone());
    let t = ((s.play - a.clock) / (b.clock - a.clock).max(1e-6)).clamp(0.0, 1.0) as f32;
    let np = s.bodies[cur.body].parts.len();
    s.poses.clear();
    for (i, (a, b)) in a.poses.iter().zip(&b.poses).enumerate() {
        let ((pa, qa), (pb, qb)) = (vq(a), vq(b));
        s.poses.push((pa.lerp(pb, t) + Vec3::Y * s.lanes.get(i / np).copied().unwrap_or(0.0), qa.lerp(qb, t)));
    }
}
fn vq(p: &Pose) -> (Vec3, Quat) { (Vec3::from(p.pos), Quat::from_xyzw(p.quat[1], p.quat[2], p.quat[3], p.quat[0])) }
/// Program kapanırken son güvence; olağan yol `hud::leave`, orada pencere kayıt bitene kadar çizilir.
pub fn close(sim: Res<Sim>, exit: MessageReader<AppExit>) { if !exit.is_empty() { sim.close(); } }

/// Aile renk tonu (0..1) -> emaye doygunluğunda doğrusal renk.
pub fn family_color(hue: f32) -> LinearRgba {
    Oklcha::new(0.66, 0.155, (hue * 360.0 + 25.0) % 360.0, 1.0).into()
}

#[cfg(test)]
pub mod tests {
    use super::*;
    pub struct Mute;
    impl Engine for Mute {
        fn bodies(&self) -> Arc<Vec<BodyInfo>> { Arc::default() }
        fn saved(&self, _: usize, _: usize) -> Option<Progress> { None }
        fn send(&mut self, _: Command) {}
        fn poll(&mut self) -> Option<Arc<Snapshot>> { None }
        fn progress(&self) -> Arc<Progress> { Arc::default() }
        fn ground(&self) -> Arc<Ground> { Arc::default() }
    }
    /// Tikler kareye eşit yayılır, sırası bozulmaz; nesil değişince eskiler atılır.
    #[test]
    fn tikler_saate_dagilir() {
        let mut s = Sim::new(Box::new(Mute));
        let shot = |clock: f64, generation: u32, first_tick: u64| Arc::new(Snapshot { run: 1, mode: Mode::Watch, body: 0, skill: 0, generation, time: clock as f32, clock, duration: 10.0, paused: false, creatures: vec![], poses: vec![],
            focus: Some(Focus { first_tick, ticks: vec![vec![1]; 8], ..Default::default() }), gens_per_s: 0.0, support: 0.0 });
        s.receive(shot(1.0, 1, 0), 0.03);
        s.receive(shot(1.0 + STEP, 1, 8), 0.03);
        assert_eq!(s.queue.iter().map(|q| q.1).collect::<Vec<_>>(), (0..16).collect::<Vec<_>>());
        assert!(s.queue.iter().zip(s.queue.iter().skip(1)).all(|(a, b)| b.0 > a.0));
        assert!((s.queue[15].0 - 1.0 - STEP).abs() < 1e-9 && s.play < 1.0);
        s.receive(shot(1.0 + 2.0 * STEP, 2, 16), 0.03);
        assert_eq!((s.queue.len(), s.buf.len()), (8, 1));
    }
    #[test]
    fn kulvarlar_ayri() { let mut v: Vec<i32> = (0..128).map(|i| (lane(i) / LANE).round() as i32).collect(); v.sort(); v.dedup(); assert_eq!(v.len(), 128); }
}
