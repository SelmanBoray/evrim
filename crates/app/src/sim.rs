//! Motor ile sahne arasındaki tek kapı: kareleri alır, iki kare arasını doldurur, eksenleri çevirir.
//! Sim ekseni (x ileri, y sol, z yukarı) -> Bevy ekseni (x ileri, y yukarı, z sağ): (x, z, -y).
use bevy::prelude::*;
use evrim_kontrat::{Command, *};
use std::{f32::consts::FRAC_PI_2, sync::{Arc, Mutex}, time::Instant};

#[derive(Resource)]
pub struct Sim {
    engine: Mutex<Box<dyn Engine>>,
    pub bodies: Arc<Vec<BodyInfo>>,
    pub prev: Option<Arc<Snapshot>>, pub cur: Option<Arc<Snapshot>>,
    arrived: Instant, period: f32,
    pub progress: Arc<Progress>, pub ground: Arc<Ground>, pub ground_rev: u32,
    /// Yaratık başına ekranda verilen kulvar kayması (sim y). Motor zaten kulvar verdiyse sıfır.
    pub lanes: Vec<f32>, lanes_for: (u64, u32, Mode, usize),
    /// Ara doldurulmuş pozlar, sim ekseninde, kulvar kayması eklenmiş.
    pub poses: Vec<(Vec3, Quat)>,
    /// Bu karede yeni gelen anlık görüntü var mı (beyin panosu tikleri bir kez işlesin diye).
    pub fresh: bool,
    /// Sürünün çizeceği beden ve yaratık sayısı; menüde seçili beden tek başına durur.
    pub show: (usize, usize),
}
pub const LANE: f32 = 1.2;

pub fn sim_to_bevy(p: Vec3) -> Vec3 { Vec3::new(p.x, p.z, -p.y) }
pub fn axis_quat() -> Quat { Quat::from_rotation_x(-FRAC_PI_2) }

impl Sim {
    pub fn new(engine: Box<dyn Engine>) -> Self {
        let bodies = engine.bodies();
        Self {
            engine: Mutex::new(engine), bodies, prev: None, cur: None, arrived: Instant::now(), period: 1.0 / 60.0, progress: Arc::default(), ground: Arc::default(), ground_rev: 0,
            lanes: vec![], lanes_for: (0, 0, Mode::Idle, 0), poses: vec![], fresh: false, show: (0, 0),
        }
    }
    pub fn send(&self, c: Command) { self.engine.lock().unwrap().send(c); }
    pub fn saved(&self, body: usize, skill: usize) -> Option<Progress> { self.engine.lock().unwrap().saved(body, skill) }
    pub fn mode(&self) -> Mode { self.cur.as_ref().map_or(Mode::Idle, |c| c.mode) }
    pub fn body(&self) -> Option<&BodyInfo> { self.cur.as_ref().map(|c| &self.bodies[c.body]) }
    /// Yaratığın kök konumu, Bevy ekseninde.
    pub fn root(&self, i: usize) -> Option<Vec3> { let n = self.body()?.parts.len(); self.poses.get(i * n).map(|p| sim_to_bevy(p.0)) }
}

pub fn poll(mut sim: ResMut<Sim>, ui: Res<crate::state::Ui>) {
    let s = &mut *sim;
    s.fresh = false;
    let (snap, prog, ground) = { let mut e = s.engine.lock().unwrap(); (e.poll(), e.progress(), e.ground()) };
    if !Arc::ptr_eq(&prog, &s.progress) { s.progress = prog; }
    if !Arc::ptr_eq(&ground, &s.ground) { s.ground = ground; s.ground_rev += 1; }
    if let Some(n) = snap {
        let gap = s.arrived.elapsed().as_secs_f32();
        if gap < 0.25 { s.period += (gap - s.period) * 0.1; }
        s.arrived = Instant::now();
        s.prev = s.cur.replace(n);
        s.fresh = true;
    }
    if ui.menu {
        s.show = (ui.body, 1);
        s.poses = s.bodies[ui.body].parts.iter().map(|p| (Vec3::from(p.rest.pos), Quat::from_xyzw(p.rest.quat[1], p.rest.quat[2], p.rest.quat[3], p.rest.quat[0]))).collect();
        return;
    }
    let Some(cur) = s.cur.clone() else { return };
    s.show = (cur.body, if cur.poses.is_empty() || cur.mode == Mode::Turbo { 0 } else { cur.creatures.len() });
    let np = s.bodies[cur.body].parts.len();
    let key = (cur.run, cur.generation, cur.mode, cur.creatures.len());
    if key != s.lanes_for && !cur.poses.is_empty() {
        s.lanes_for = key;
        // Yaratıklar üst üste başlıyorsa ekranda yan yana diz: 0 ortada, sonrakiler sırayla sağa sola.
        let ys: Vec<f32> = cur.poses.iter().step_by(np).map(|p| p.pos[1]).collect();
        let (lo, hi) = ys.iter().fold((1e9f32, -1e9f32), |a, &y| (a.0.min(y), a.1.max(y)));
        let stacked = ys.len() > 1 && hi - lo < 0.4 * ys.len() as f32;
        s.lanes = (0..ys.len()).map(|i| if stacked { LANE * (i as f32 * 0.5).ceil() * if i % 2 == 0 { 1.0 } else { -1.0 } } else { 0.0 }).collect();
    }
    // Aynı koşunun ardışık iki karesi arasını doldur; değilse son kareyi göster.
    let prev = s.prev.as_ref().filter(|p| p.run == cur.run && p.generation == cur.generation && p.mode == cur.mode && p.poses.len() == cur.poses.len() && p.time <= cur.time);
    let t = (s.arrived.elapsed().as_secs_f32() / s.period.max(1e-3)).clamp(0.0, 1.0);
    let vq = |p: &Pose| (Vec3::from(p.pos), Quat::from_xyzw(p.quat[1], p.quat[2], p.quat[3], p.quat[0]));
    s.poses.clear();
    for (i, p) in cur.poses.iter().enumerate() {
        let (mut v, mut q) = vq(p);
        if let Some(pr) = prev { let (a, b) = vq(&pr.poses[i]); v = a.lerp(v, t); q = b.lerp(q, t); }
        v.y += s.lanes.get(i / np).copied().unwrap_or(0.0);
        s.poses.push((v, q));
    }
}

/// Aile renk tonu (0..1 ya da derece) -> emaye doygunluğunda doğrusal renk.
pub fn family_color(hue: f32) -> LinearRgba {
    let h = if hue > 1.0 { hue } else { hue * 360.0 };
    Oklcha::new(0.66, 0.155, (h + 25.0) % 360.0, 1.0).into()
}
