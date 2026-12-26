//! Sürü: bütün yaratıklar tek ağ + tek malzeme; pozlar kare başına tek tampona yazılır (96 yaratıkta ~50 KB).
//! Deri giydirme köşe gölgelendiricisinde olur; uzaktakiler kaba ağ kullanır.
use crate::{looks, sim::*, skin, state::*};
use bevy::{asset::embedded_asset, camera::{primitives::Aabb, visibility::NoAutoAabb}, mesh::MeshTag, pbr::{ExtendedMaterial, MaterialExtension}, prelude::*, render::{render_resource::AsBindGroup, storage::ShaderBuffer}, shader::ShaderRef, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}};
use evrim_kontrat::*;

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct SkinExt { #[storage(100, read_only)] pub data: Handle<ShaderBuffer> }
const SKIN: &str = "embedded://evrim/golge/deri.wesl";
impl MaterialExtension for SkinExt {
    fn vertex_shader() -> ShaderRef { SKIN.into() }
    fn prepass_vertex_shader() -> ShaderRef { SKIN.into() }
    fn fragment_shader() -> ShaderRef { SKIN.into() }
}
pub type SkinMaterial = ExtendedMaterial<StandardMaterial, SkinExt>;

/// Bir bedenin hazır ağları; üretim arka planda.
enum Slot { Empty, Work(Task<Vec<skin::Raw>>), Ready([Handle<Mesh>; skin::LODS]) }
#[derive(Resource)]
pub struct Skins { slots: Vec<Slot>, pub inv: Vec<Vec<(Vec3, Quat)>>, half: Vec<Vec3> }
#[derive(Resource)]
struct HerdGpu { data: Handle<ShaderBuffer>, mat: Handle<SkinMaterial>, scratch: Vec<[f32; 4]> }
#[derive(Component)]
pub struct Beast { pub i: usize, lod: usize, body: usize, hid: bool }

pub struct HerdPlugin;
impl Plugin for HerdPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "golge/deri.wesl");
        app.add_plugins(MaterialPlugin::<SkinMaterial>::default()).add_systems(Startup, setup).add_systems(Update, (bake, update).chain().in_set(Step::Scene));
    }
}
impl Skins {
    pub fn ready(&self, b: usize) -> bool { matches!(self.slots.get(b), Some(Slot::Ready(_))) }
}

fn setup(mut commands: Commands, sim: Res<Sim>, mut buffers: ResMut<Assets<ShaderBuffer>>, mut mats: ResMut<Assets<SkinMaterial>>) {
    let data = buffers.add(ShaderBuffer::from(vec![[0.0f32; 4]; 4]));
    let mat = mats.add(ExtendedMaterial { base: StandardMaterial { base_color: Color::WHITE, reflectance: 0.35, ..default() }, extension: SkinExt { data: data.clone() } });
    commands.insert_resource(HerdGpu { data, mat, scratch: vec![] });
    let inv = sim.bodies.iter().map(|b| b.parts.iter().map(|p| (Vec3::from(p.rest.pos), Quat::from_xyzw(p.rest.quat[1], p.rest.quat[2], p.rest.quat[3], p.rest.quat[0]).inverse())).collect()).collect();
    let half = sim.bodies.iter().map(|b| {
        let r = Vec3::from(b.parts[0].rest.pos);
        Vec3::splat(b.parts.iter().map(|p| Vec3::from(p.rest.pos).distance(r)).fold(0.0, f32::max) + 0.45)
    }).collect();
    commands.insert_resource(Skins { slots: sim.bodies.iter().map(|_| Slot::Empty).collect(), inv, half });
}

/// Seçili bedenin derisini önce üret; ötekiler sırayla arkadan gelir.
fn bake(mut skins: ResMut<Skins>, sim: Res<Sim>, ui: Res<Ui>, mut meshes: ResMut<Assets<Mesh>>) {
    let mut busy = false;
    for (b, s) in skins.slots.iter_mut().enumerate() {
        if let Slot::Work(t) = s {
            if let Some(raws) = block_on(poll_once(t)) {
                info!("deri hazır: {} ({} / {} / {} üçgen)", sim.bodies[b].key, raws[0].tris(), raws[1].tris(), raws[2].tris());
                let mut it = raws.into_iter().map(|r| meshes.add(r.mesh()));
                *s = Slot::Ready(std::array::from_fn(|_| it.next().unwrap()));
            } else { busy = true; }
        }
    }
    if busy { return; }
    let want = ui.body;
    let n = skins.slots.len();
    if let Some(b) = (0..n).map(|k| (want + k) % n).find(|&b| matches!(skins.slots[b], Slot::Empty)) {
        let info = sim.bodies[b].clone();
        skins.slots[b] = Slot::Work(AsyncComputeTaskPool::get().spawn(async move {
            let parents: Vec<_> = info.parts.iter().map(|p| p.parent).collect();
            let pieces = looks::pieces(&info);
            (0..skin::LODS).map(|l| skin::build(&pieces, &parents, l)).collect()
        }));
    }
}

#[allow(clippy::too_many_arguments)]
fn update(
    mut commands: Commands, sim: Res<Sim>, skins: Res<Skins>, ui: Res<Ui>, mut gpu: ResMut<HerdGpu>, mut buffers: ResMut<Assets<ShaderBuffer>>,
    mut beasts: Query<(Entity, &mut Beast, &mut Transform, &mut Mesh3d, &mut Visibility)>, cam: Query<&GlobalTransform, With<Camera3d>>, quality: Res<Quality>,
) {
    let (body, n) = sim.show;
    let empty = Creature { alive: true, hue: [0.02, 0.5, 0.08, 0.55, 0.05][body % 5], ..default() };
    let have = beasts.iter().count();
    let ready = match &skins.slots[body] { Slot::Ready(h) => Some(h), _ => None };
    if let Some(h) = ready {
        for i in have..n {
            commands.spawn((Beast { i, lod: 2, body, hid: false }, Mesh3d(h[2].clone()), MeshMaterial3d(gpu.mat.clone()), MeshTag::new(i as u32), Transform::default(), Visibility::Hidden, NoAutoAabb,
                Aabb { center: Vec3::ZERO.into(), half_extents: skins.half[body].into() }));
        }
    }
    let np = sim.bodies[body].parts.len();
    if sim.poses.len() < n * np { return; }
    let eye = cam.iter().next().map_or(Vec3::ZERO, |t| t.translation());
    let near = quality.lod_near();
    let star = ui.focus.and_then(|i| sim.root(i)).filter(|_| !ui.menu);
    for (e, mut b, mut t, mut m, mut vis) in &mut beasts {
        if b.i >= n || ready.is_none() {
            if *vis != Visibility::Hidden { *vis = Visibility::Hidden; }
            if b.i >= 96.max(n) { commands.entity(e).despawn(); }
            continue;
        }
        let root = sim_to_bevy(sim.poses[b.i * np].0);
        t.translation = root;
        // Kamera ile izlenen yaratığın arasına giren gizlenir (sayımda durur); eşik iki değerli ki yanıp sönmesin.
        b.hid = star.is_some_and(|s| Some(b.i) != ui.focus && {
            let (to, r) = (s - eye, root - eye);
            let t = r.dot(to) / to.length_squared().max(1e-6);
            let k = if b.hid { 1.25 } else { 1.0 };
            t < 0.92 && (r - to * t.clamp(0.0, 1.0)).length() < k * skins.half[body].x * 0.62 * (0.35 + 0.65 * t.clamp(0.0, 1.0)).max(0.5)
        });
        let d = eye.distance(root) * if Some(b.i) == ui.focus { 0.7 } else { 1.0 };
        // Eşiklerde titremeyi önlemek için histerezis.
        let k = |lim: f32, l: usize| if b.lod > l { d > lim * 0.9 } else { d > lim };
        let lod = if k(near * 3.6, 1) { 2 } else if k(near, 0) { 1 } else { 0 };
        if lod != b.lod || b.body != body {
            if b.body != body { commands.entity(e).insert(Aabb { center: Vec3::ZERO.into(), half_extents: skins.half[body].into() }); }
            b.lod = lod; b.body = body;
            m.0 = ready.unwrap()[lod].clone();
        }
        let want = if b.hid { Visibility::Hidden } else { Visibility::Inherited };
        if *vis != want { *vis = want; }
    }
    // Tampon: [parça sayısı], sonra yaratık başına [renk + durum] ve parça başına (kuaternion, öteleme).
    let g = &mut *gpu;
    g.scratch.clear();
    g.scratch.push([np as f32, n as f32, 0.0, 0.0]);
    let ax = axis_quat();
    let real = sim.cur.as_ref().filter(|_| !ui.menu);
    for i in 0..n {
        let c = real.and_then(|c| c.creatures.get(i)).unwrap_or(&empty);
        let f = family_color(c.hue);
        g.scratch.push([f.red, f.green, f.blue, if c.alive { 0.0 } else { 1.0 }]);
        for (k, &(ip, iq)) in skins.inv[body].iter().enumerate() {
            let (p, q) = sim.poses[i * np + k];
            let d = q * iq;
            let dq = ax * d;
            let t = sim_to_bevy(p - d * ip);
            g.scratch.push([dq.x, dq.y, dq.z, dq.w]);
            g.scratch.push([t.x, t.y, t.z, 0.0]);
        }
    }
    if let Some(mut b) = buffers.get_mut(&g.data) { b.clear(); b.extend_from_slice(&g.scratch); }
}
