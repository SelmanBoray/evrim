//! Sürü: bütün yaratıklar tek ağ + tek malzeme; pozlar kare başına tek tampona yazılır (128 yaratıkta ~90 KB).
//! Deri giydirme köşe gölgelendiricisinde olur; uzaktakiler kaba ağ kullanır.
use crate::{looks, sim::*, skin, state::*};
use bevy::{asset::embedded_asset, camera::{primitives::Aabb, visibility::NoAutoAabb}, mesh::MeshTag, pbr::{ExtendedMaterial, MaterialExtension}, prelude::*, render::{render_resource::AsBindGroup, storage::ShaderBuffer}, shader::ShaderRef, tasks::{AsyncComputeTaskPool, Task, block_on, poll_once}};
use evrim_kontrat::*;

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct SkinExt { #[storage(100, read_only)] pub data: Handle<ShaderBuffer>, #[texture(101, dimension = "2d_array")] #[sampler(102)] pub maps: Handle<Image> }
const SKIN: &str = "embedded://evrim/golge/deri.wesl";
impl MaterialExtension for SkinExt {
    fn vertex_shader() -> ShaderRef { SKIN.into() }
    fn prepass_vertex_shader() -> ShaderRef { SKIN.into() }
    fn fragment_shader() -> ShaderRef { SKIN.into() }
}
pub type SkinMaterial = ExtendedMaterial<StandardMaterial, SkinExt>;

/// Bir bedenin hazır ağları; üretim arka planda.
/// İnsanda birden çok kişi vardır; ötekilerde tek deri.
enum Slot { Empty, Work(Task<(Vec<Vec<skin::Raw>>, Option<Image>)>), Ready(Vec<[Handle<Mesh>; skin::LODS]>) }
#[derive(Resource)]
pub struct Skins { slots: Vec<Slot>, pub inv: Vec<Vec<(Vec3, Quat)>>, half: Vec<Vec3>, heads: Vec<(usize, Vec3, f32)>, balls: Vec<Vec<[f32; 4]>> }
#[derive(Resource)]
pub struct HerdGpu { pub data: Handle<ShaderBuffer>, mat: Handle<SkinMaterial>, scratch: Vec<[f32; 4]> }
#[derive(Component)]
pub struct Beast { pub i: usize, lod: usize, body: usize, who: usize, hid: bool }
/// Yaratık numarasından değişmez karışık sayı: kişi, saç ve ten seçimi.
fn mix(id: u64) -> u64 { let x = (id ^ 0x9E37_79B9).wrapping_mul(0xBF58_476D_1CE4_E5B9); x ^ (x >> 29) }

pub struct HerdPlugin;
impl Plugin for HerdPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "golge/deri.wesl");
        app.add_plugins(MaterialPlugin::<SkinMaterial>::default()).add_systems(PreStartup, setup).add_systems(Update, (bake, update).chain().in_set(Step::Scene));
    }
}
impl Skins {
    /// Bedenin başı: (parça, merkezi parçanın kendi ekseninde, yarıçapı).
    pub fn head(&self, b: usize) -> (usize, Vec3, f32) { self.heads[b] }
    pub fn ready(&self, b: usize) -> bool { matches!(self.slots.get(b), Some(Slot::Ready(_))) }
}

fn setup(mut commands: Commands, sim: Res<Sim>, mut buffers: ResMut<Assets<ShaderBuffer>>, mut mats: ResMut<Assets<SkinMaterial>>, mut images: ResMut<Assets<Image>>) {
    let data = buffers.add(ShaderBuffer::from(vec![[0.0f32; 4]; 4]));
    let mat = mats.add(ExtendedMaterial { base: StandardMaterial { base_color: Color::WHITE, reflectance: 0.35, cull_mode: None, ..default() }, extension: SkinExt { data: data.clone(), maps: images.add(blank()) } });
    commands.insert_resource(HerdGpu { data, mat, scratch: vec![] });
    let inv = sim.bodies.iter().map(|b| b.parts.iter().map(|p| (Vec3::from(p.rest.pos), Quat::from_xyzw(p.rest.quat[1], p.rest.quat[2], p.rest.quat[3], p.rest.quat[0]).inverse())).collect()).collect();
    let half = sim.bodies.iter().map(|b| {
        let r = Vec3::from(b.parts[0].rest.pos);
        Vec3::splat(b.parts.iter().map(|p| Vec3::from(p.rest.pos).distance(r)).fold(0.0, f32::max) + 0.45)
    }).collect();
    // Adı "bas" olan parça; yoksa dinlenirken en yüksekteki. Merkez, eklemden uzaktaki en iri
    // elipsoitin ortası: boyun ve burun aynı parçadadır, onlara kaymasın.
    let heads = sim.bodies.iter().map(|b| {
        let i = b.parts.iter().position(|p| p.name == "bas").or_else(|| (0..b.parts.len()).max_by(|&x, &y| b.parts[x].rest.pos[2].total_cmp(&b.parts[y].rest.pos[2]))).unwrap_or(0);
        b.parts[i].shapes.iter().filter_map(|(s, q)| { let Shape::Ellipsoid { radii: [x, y, z] } = *s else { return None }; let c = Vec3::from(q.pos); Some((x * y * z * c.length().min(0.05), (i, c, x.max(y).max(z)))) })
            .max_by(|a, b| a.0.total_cmp(&b.0)).map_or((i, Vec3::ZERO, 0.12), |e| e.1)
    }).collect();
    // Zemine düşen temas gölgesi için parça başına küre: dinlenme duruşunda merkez ve yarıçap.
    let balls = sim.bodies.iter().map(|b| b.parts.iter().map(|p| {
        let (mut c, mut r, mut k) = (Vec3::ZERO, 0.0f32, 0.0);
        for (s, q) in &p.shapes { let v = match *s { Shape::Sphere { r } => r, Shape::Capsule { r, half } | Shape::Cylinder { r, half } => r + half * 0.45, Shape::Ellipsoid { radii: [a, b, c] } => (a * b * c).cbrt(), Shape::Box { half: [a, b, c] } => (a * b * c).cbrt() }; c += Vec3::from(q.pos) * v; k += v; r = r.max(v); }
        let q = Quat::from_xyzw(p.rest.quat[1], p.rest.quat[2], p.rest.quat[3], p.rest.quat[0]);
        let c = Vec3::from(p.rest.pos) + q * (c / k.max(1e-6));
        [c.x, c.y, c.z, r]
    }).collect()).collect();
    commands.insert_resource(Skins { balls, heads, slots: sim.bodies.iter().map(|_| Slot::Empty).collect(), inv, half });
}

/// Doku pişene kadar tek pikselli yer tutucu.
fn blank() -> Image {
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension};
    let mut i = Image::new_fill(Extent3d { width: 1, height: 1, depth_or_array_layers: 2 }, TextureDimension::D2, &[255; 4], TextureFormat::Rgba8UnormSrgb, bevy::asset::RenderAssetUsages::RENDER_WORLD);
    i.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::D2Array), ..default() });
    i
}
fn maps() -> Option<Image> {
    use bevy::image::*;
    let s = ImageSampler::Descriptor(ImageSamplerDescriptor { mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, mipmap_filter: ImageFilterMode::Linear, anisotropy_clamp: 4, ..default() });
    Image::from_buffer(skin::PEOPLE_MAPS, ImageType::Extension("ktx2"), CompressedImageFormats::BC, true, s, bevy::asset::RenderAssetUsages::RENDER_WORLD).map_err(|e| error!("insan dokusu: {e}")).ok()
}

/// Seçili bedenin derisini önce üret; ötekiler sırayla arkadan gelir.
fn bake(mut skins: ResMut<Skins>, sim: Res<Sim>, ui: Res<Ui>, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut mats: ResMut<Assets<SkinMaterial>>, gpu: Res<HerdGpu>) {
    let mut busy = false;
    for (b, s) in skins.slots.iter_mut().enumerate() {
        if let Slot::Work(t) = s {
            if let Some((raws, tex)) = block_on(poll_once(t)) {
                if let Some(t) = tex && let Some(mut m) = mats.get_mut(&gpu.mat) { m.extension.maps = images.add(t); }
                info!("deri hazır: {} x{} ({} / {} / {} üçgen)", sim.bodies[b].key, raws.len(), raws[0][0].tris(), raws[0][1].tris(), raws[0][2].tris());
                *s = Slot::Ready(raws.into_iter().map(|k| { let mut it = k.into_iter().map(|r| meshes.add(r.mesh())); std::array::from_fn(|_| it.next().unwrap()) }).collect());
            } else { busy = true; }
        }
    }
    if busy { return; }
    let want = ui.body;
    let n = skins.slots.len();
    if let Some(b) = (0..n).map(|k| (want + k) % n).find(|&b| matches!(skins.slots[b], Slot::Empty)) {
        let info = sim.bodies[b].clone();
        skins.slots[b] = Slot::Work(AsyncComputeTaskPool::get().spawn(async move {
            let names: Vec<String> = info.parts.iter().map(|p| p.name.clone()).collect();
            if info.key.starts_with("insan") && let Some(p) = skin::people(&names) { return (p, maps()); }
            let parents: Vec<_> = info.parts.iter().map(|p| p.parent).collect();
            let pieces = looks::pieces(&info);
            (vec![(0..skin::LODS).map(|l| skin::build(&pieces, &parents, l)).collect()], None)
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
            commands.spawn((Beast { i, lod: 2, body, who: 0, hid: false }, Mesh3d(h[0][2].clone()), MeshMaterial3d(gpu.mat.clone()), MeshTag::new(i as u32), Transform::default(), Visibility::Hidden, NoAutoAabb,
                Aabb { center: Vec3::ZERO.into(), half_extents: skins.half[body].into() }));
        }
    }
    let np = sim.bodies[body].parts.len();
    if sim.poses.len() < n * np { return; }
    let eye = cam.iter().next().map_or(Vec3::ZERO, |t| t.translation());
    let near = quality.lod_near();
    let star = ui.focus.and_then(|i| sim.root(i)).filter(|_| !ui.menu);
    let real = sim.cur.as_ref().filter(|_| !ui.menu);
    let who = |i: usize, n: usize| real.and_then(|c| c.creatures.get(i)).map_or(0, |c| (mix(c.id) >> 7) as usize % n);
    for (e, mut b, mut t, mut m, mut vis) in &mut beasts {
        if b.i >= n || ready.is_none() {
            if *vis != Visibility::Hidden { *vis = Visibility::Hidden; }
            if b.i >= 128.max(n) { commands.entity(e).despawn(); }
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
        let w = who(b.i, ready.unwrap().len());
        if lod != b.lod || b.body != body || w != b.who {
            if b.body != body { commands.entity(e).insert(Aabb { center: Vec3::ZERO.into(), half_extents: skins.half[body].into() }); }
            b.lod = lod; b.body = body; b.who = w;
            m.0 = ready.unwrap()[w][lod].clone();
        }
        let want = if b.hid { Visibility::Hidden } else { Visibility::Inherited };
        if *vis != want { *vis = want; }
    }
    // Tampon: [parça sayısı], sonra yaratık başına [renk + durum] ve parça başına (kuaternion, öteleme).
    let g = &mut *gpu;
    g.scratch.clear();
    let mut hid = vec![false; n];
    for (_, b, ..) in &beasts { if b.i < n { hid[b.i] = b.hid; } }
    let laned = sim.lanes.iter().any(|l| *l != 0.0) || ui.menu;
    g.scratch.push([np as f32, n as f32, if laned { 1.0 } else { 0.0 }, if *quality == Quality::Low { 0.0 } else { 1.0 }]);
    g.scratch.extend_from_slice(&skins.balls[body]);
    let ax = axis_quat();
    for i in 0..n {
        let c = real.and_then(|c| c.creatures.get(i)).unwrap_or(&empty);
        let f = family_color(c.hue);
        // Durum: 0 ayakta, 1 düşmüş, 2 gizli (yere gölge de düşürmez).
        g.scratch.push([f.red, f.green, f.blue, if hid[i] { 2.0 } else if c.alive { 0.0 } else { 1.0 }]);
        // Saç rengi ve ten/kürk tonu.
        let h = mix(c.id);
        let k = ((h >> 20) & 0xff) as f32 / 255.0;
        let dark = matches!(who(i, 8), 2 | 3 | 4 | 5);
        let hair: [f32; 3] = if dark { [[0.010, 0.008, 0.007], [0.018, 0.012, 0.009]][(h >> 12) as usize % 2] } else { [[0.022, 0.013, 0.008], [0.060, 0.030, 0.014], [0.120, 0.062, 0.025], [0.25, 0.155, 0.070], [0.130, 0.040, 0.014]][(h >> 12) as usize % 5] };
        g.scratch.push([hair[0], hair[1], hair[2], k]);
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
