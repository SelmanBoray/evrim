//! Kamera: odaktaki yaratığı izler; sağ/orta sürükle döndürür, tekerlek yaklaştırır, tık yaratık seçer.
use crate::{sim::*, state::*, world::EnvMaps};
use bevy::{anti_alias::fxaa::Fxaa, camera::{Exposure, Hdr, RenderTarget}, core_pipeline::tonemapping::Tonemapping, input::mouse::{AccumulatedMouseMotion, AccumulatedMouseScroll}, light::{EnvironmentMapLight, ShadowFilteringMethod}, picking::hover::Hovered, pbr::{DistanceFog, FogFalloff}, post_process::bloom::Bloom, prelude::*, render::view::ColorGrading, window::PrimaryWindow};
use evrim_kontrat::{Command, *};

#[derive(Resource)]
pub struct Rig { pub yaw: f32, pub pitch: f32, pub dist: f32, target: Vec3, smooth: Vec3, ds: f32, drag: f32, shift: f32, pub run: u64 }
impl Default for Rig { fn default() -> Self { Self { yaw: 1.02, pitch: 0.16, dist: 6.0, target: Vec3::Y, smooth: Vec3::Y, ds: 6.0, drag: 0.0, shift: 0.0, run: 0 } } }
/// Ekran dışı çekimde hedef resim.
#[derive(Resource, Default)]
pub struct Offscreen(pub Option<Handle<Image>>);
#[derive(Component)]
pub struct MainCam;

pub fn setup(mut commands: Commands, env: Res<EnvMaps>, off: Res<Offscreen>) {
    let mut e = commands.spawn((
        MainCam, IsDefaultUiCamera, Camera3d::default(), Hdr, Msaa::Sample4, Projection::from(PerspectiveProjection { fov: 0.70, near: 0.05, far: 4000.0, ..default() }), Transform::from_xyz(-4.0, 2.0, 6.0).looking_at(Vec3::Y, Vec3::Y),
        Tonemapping::TonyMcMapface, Exposure { ev100: 10.15 }, Bloom { intensity: 0.09, ..Bloom::NATURAL },
        DistanceFog { color: Color::linear_rgb(0.62, 0.64, 0.62), directional_light_color: Color::linear_rgba(1.0, 0.76, 0.5, 0.22), directional_light_exponent: 9.0, falloff: FogFalloff::Exponential { density: 0.00062 } },
        EnvironmentMapLight { diffuse_map: env.diffuse.clone(), specular_map: env.specular.clone(), intensity: 1250.0, ..default() },
    ));
    let mut g = ColorGrading::default();
    g.global.post_saturation = 1.22;
    for s in [&mut g.shadows, &mut g.midtones, &mut g.highlights] { s.contrast = 1.06; }
    e.insert(g);
    if let Some(h) = &off.0 { e.insert(RenderTarget::Image(h.clone().into())); }
}

pub fn quality(q: Res<Quality>, cam: Query<Entity, With<MainCam>>, mut commands: Commands) {
    if !q.is_changed() { return; }
    for e in &cam {
        let mut c = commands.entity(e);
        match *q {
            Quality::Low => { c.insert((Msaa::Off, Fxaa::default(), ShadowFilteringMethod::Hardware2x2)).remove::<Bloom>(); }
            Quality::Mid => { c.insert((Msaa::Off, Fxaa::default(), ShadowFilteringMethod::Gaussian, Bloom { intensity: 0.09, ..Bloom::NATURAL })); }
            Quality::High => { c.insert((Msaa::Sample4, ShadowFilteringMethod::Gaussian, Bloom { intensity: 0.09, ..Bloom::NATURAL })).remove::<Fxaa>(); }
        }
    }
}

/// Lider: ayaktakiler içinde değeri en yüksek; önde gideni saniyede bir kez değiştirir ki kamera zıplamasın.
pub fn focus(sim: Res<Sim>, mut ui: ResMut<Ui>, time: Res<Time>, mut wait: Local<f32>) {
    let Some(c) = &sim.cur else { return };
    if c.creatures.is_empty() || c.mode == Mode::Idle { ui.focus = None; return; }
    *wait -= time.delta_secs();
    let want = match ui.picked {
        Some(i) if i < c.creatures.len() => i,
        _ => {
            let best = (0..c.creatures.len()).max_by(|&a, &b| { let k = |i: usize| c.creatures[i].value + if c.creatures[i].alive { 1e4 } else { 0.0 }; k(a).total_cmp(&k(b)) }).unwrap_or(0);
            match ui.focus { Some(f) if f < c.creatures.len() && (*wait > 0.0 || (c.creatures[f].alive && c.creatures[best].value - c.creatures[f].value < 0.35)) => f, _ => { *wait = 1.0; best } }
        }
    };
    if ui.focus != Some(want) || c.focus.as_ref().is_some_and(|f| f.creature != want) {
        // Motorun odağı farklıysa iste; aynı isteği her kare yineleme.
        if ui.focus != Some(want) || sim.fresh { sim.send(Command::Focus(want)); }
        if ui.focus != Some(want) { ui.focus = Some(want); }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn drive(
    mut rig: ResMut<Rig>, sim: Res<Sim>, ui: Res<Ui>, time: Res<Time>, buttons: Res<ButtonInput<MouseButton>>, motion: Res<AccumulatedMouseMotion>, scroll: Res<AccumulatedMouseScroll>,
    windows: Query<&Window, With<PrimaryWindow>>, mut cams: Query<(&mut Transform, &GlobalTransform, &Camera), With<MainCam>>, hovered: Query<&Hovered>, mut acts: MessageWriter<Act>,
) {
    let Ok((mut tf, gt, cam)) = cams.single_mut() else { return };
    let dt = time.delta_secs().min(0.1);
    let over_ui = hovered.iter().any(|h| h.get());
    let size = sim.bodies.get(if ui.menu { ui.body } else { sim.show.0 }).map_or(1.75, |b| b.parts.iter().map(|p| p.rest.pos[2]).fold(0.0, f32::max) + 0.2).max(0.45);
    if sim.cur.as_ref().is_some_and(|c| c.run != rig.run) { rig.run = sim.cur.as_ref().unwrap().run; rig.yaw = 1.02; rig.pitch = 0.13; rig.dist = 2.6 + size * 2.3; rig.smooth = Vec3::Y * size * 0.5; }
    if !ui.menu {
        if buttons.pressed(MouseButton::Left) || buttons.pressed(MouseButton::Right) || buttons.pressed(MouseButton::Middle) {
            if !over_ui || rig.drag > 0.0 { rig.drag += motion.delta.length(); if rig.drag > 4.0 { rig.yaw -= motion.delta.x * 0.005; rig.pitch = (rig.pitch + motion.delta.y * 0.004).clamp(-0.05, 1.45); } }
        }
        if buttons.just_released(MouseButton::Left) {
            if rig.drag <= 4.0 && !over_ui && let Some(p) = windows.iter().next().and_then(|w| w.cursor_position()) && let Ok(ray) = cam.viewport_to_world(gt, p) {
                // Işına en yakın yaratık.
                let n = sim.cur.as_ref().map_or(0, |c| c.creatures.len());
                let hit = (0..n).filter_map(|i| sim.root(i).map(|r| { let t = (r - ray.origin).dot(*ray.direction).max(0.0); (i, (ray.origin + *ray.direction * t).distance(r) - size * 0.32 - t * 0.004) })).filter(|h| h.1 < 0.0).min_by(|a, b| a.1.total_cmp(&b.1));
                if let Some((i, _)) = hit { acts.write(Act::Pick(i)); }
            }
        }
        if !buttons.any_pressed([MouseButton::Left, MouseButton::Right, MouseButton::Middle]) { rig.drag = 0.0; }
        if !over_ui && scroll.delta.y != 0.0 { rig.dist = (rig.dist * (-scroll.delta.y * 0.11).exp()).clamp(0.7, 90.0); }
        if let Some(r) = ui.focus.and_then(|i| sim.root(i)) { 
            // Yakında yüze, uzakta bütün bedene bak.
            let near = ((3.4 - rig.dist) / 2.2).clamp(0.0, 1.0);
            rig.target = Vec3::new(r.x, (r.y * 0.5 + size * 0.25).max(size * 0.32) + near * size * 0.33, r.z);
         }
    } else {
        // Menüde yavaş salınım; seçili beden sağ yarıda durur.
        rig.yaw = 0.42 + (time.elapsed_secs() * 0.07).sin() * 0.20; rig.pitch = 0.10; rig.dist = 2.2 + size * 1.5; rig.target = Vec3::new(0.0, size * 0.52, 0.0);
    }
    let k = 1.0 - (-dt * 5.0).exp();
    let far = rig.smooth.distance(rig.target) > 12.0;
    rig.smooth = if far { rig.target } else { rig.smooth.lerp(rig.target, k) };
    let kd = 1.0 - (-dt * 9.0).exp();
    rig.ds = rig.ds + (rig.dist - rig.ds) * kd;
    let d = Vec3::new(rig.yaw.cos() * rig.pitch.cos(), rig.pitch.sin(), rig.yaw.sin() * rig.pitch.cos());
    let mut eye = rig.smooth + d * rig.ds;
    eye.y = eye.y.max(0.12);
    *tf = Transform::from_translation(eye).looking_at(rig.smooth, Vec3::Y);
    if ui.menu { let r = tf.right() * -rig.ds * 0.24; tf.translation += r; }
    // Beyin görünümünde alttaki pano ayakları örtmesin: bakış aşağı döner, yaratık üstteki boş alana çıkar.
    rig.shift += (if ui.panels && ui.brain && !ui.menu { 0.150 } else { 0.0 } - rig.shift) * k;
    if rig.shift > 1e-4 { tf.rotate_local_x(-rig.shift.atan()); }
}
