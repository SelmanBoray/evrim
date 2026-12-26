//! Dünya: sabah bozkırı. Gök, dağlar, tarlalı tepeler, kavak sıraları, kireç çizgili pist, ışık.
use crate::{looks::{hex, noise}, sim::*, state::*};
use bevy::{asset::{RenderAssetUsages, embedded_asset}, camera::visibility::NoFrustumCulling, image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor}, light::{CascadeShadowConfigBuilder, DirectionalLightShadowMap, NotShadowCaster}, mesh::{Indices, PrimitiveTopology}, pbr::{ExtendedMaterial, MaterialExtension}, prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor, TextureViewDimension}, shader::ShaderRef};
use evrim_kontrat::Mode;

pub const TRACK_HALF: f32 = LANE * 65.0;
pub fn sun_dir() -> Vec3 { Vec3::new(0.50, 0.46, 0.72).normalize() }

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct SkyMat { #[uniform(0)] sun: Vec4 }
impl Material for SkyMat { fn fragment_shader() -> ShaderRef { "embedded://evrim/golge/gok.wesl".into() } fn enable_prepass() -> bool { false } fn enable_shadows() -> bool { false } }

#[derive(ShaderType, Clone, Copy)]
pub struct Track { record: f32, half: f32, lane: f32, detail: f32 }
#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct GroundExt { #[uniform(100)] track: Track, #[texture(101)] #[sampler(102)] digits: Handle<Image>, #[storage(103, read_only)] herd: Handle<bevy::render::storage::ShaderBuffer> }
impl MaterialExtension for GroundExt { fn fragment_shader() -> ShaderRef { "embedded://evrim/golge/zemin.wesl".into() } }
type GroundMat = ExtendedMaterial<StandardMaterial, GroundExt>;

#[derive(Asset, AsBindGroup, TypePath, Clone)]
pub struct GrassExt { #[uniform(100)] reach: Vec4, #[texture(101, sample_type = "float", filterable = false, visibility(vertex))] land: Handle<Image>, #[uniform(102)] relief: Vec4 }
fn land(w: usize, h: usize, v: &[f32]) -> Image {
    let mut i = Image::new(Extent3d { width: w as u32, height: h as u32, depth_or_array_layers: 1 }, TextureDimension::D2, v.iter().flat_map(|x| x.to_le_bytes()).collect(), TextureFormat::R32Float, RenderAssetUsages::RENDER_WORLD);
    i.sampler = ImageSampler::nearest();
    i
}
impl MaterialExtension for GrassExt {
    fn vertex_shader() -> ShaderRef { "embedded://evrim/golge/ot.wesl".into() }
    fn fragment_shader() -> ShaderRef { "embedded://evrim/golge/ot.wesl".into() }
    fn enable_prepass() -> bool { false }
    fn enable_shadows() -> bool { false }
}
type GrassMat = ExtendedMaterial<StandardMaterial, GrassExt>;

#[derive(Resource)]
struct WorldRes { ground: Handle<GroundMat>, sky: Handle<SkyMat>, grass: Handle<GrassMat>, flat: Handle<Mesh>, block: Handle<StandardMaterial>, rev: u32 }
#[derive(Component)] struct SkyDome;
#[derive(Component)] struct TrackMesh;
#[derive(Component)] struct Block;
#[derive(Component)] struct Tuft(i32, i32);
#[derive(Component)] pub struct Sun;

pub struct WorldPlugin;
impl Plugin for WorldPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "golge/gok.wesl");
        embedded_asset!(app, "golge/zemin.wesl");
        embedded_asset!(app, "golge/ot.wesl");
        app.add_plugins((MaterialPlugin::<SkyMat>::default(), MaterialPlugin::<GroundMat>::default(), MaterialPlugin::<GrassMat>::default()))
            .insert_resource(DirectionalLightShadowMap { size: 2048 })
            .add_systems(Startup, setup).add_systems(Update, (follow, terrain, record, quality).in_set(Step::Scene));
    }
}

/// Köşe renkli ağ kurucusu.
#[derive(Default)]
struct Kit { p: Vec<Vec3>, n: Vec<Vec3>, c: Vec<[f32; 4]>, uv: Vec<Vec2>, i: Vec<u32> }
impl Kit {
    fn v(&mut self, p: Vec3, n: Vec3, c: Vec3, uv: Vec2) -> u32 { self.p.push(p); self.n.push(n); self.c.push([c.x, c.y, c.z, 1.0]); self.uv.push(uv); self.p.len() as u32 - 1 }
    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default()).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.p).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.n)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.c).with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv).with_inserted_indices(Indices::U32(self.i))
    }
    /// Dönel gövde: (yükseklik, yarıçap) profili; `rough` yüzeyi bozar.
    fn lathe(&mut self, o: Vec3, prof: &[(f32, f32)], seg: u32, col: impl Fn(f32) -> Vec3, rough: f32) {
        let b = self.p.len() as u32;
        for (k, &(y, r)) in prof.iter().enumerate() { for s in 0..=seg {
            let a = (s % seg) as f32 / seg as f32 * std::f32::consts::TAU;
            let d = Vec3::new(a.cos(), 0.0, a.sin());
            let rr = r * (1.0 + rough * noise(o * 0.7 + d * 2.3 + Vec3::Y * y * 1.3));
            let t = k as f32 / (prof.len() - 1) as f32;
            self.v(o + d * rr + Vec3::Y * y, (d + Vec3::Y * (t - 0.4) * 0.7).normalize(), col(t) * (0.9 + 0.2 * noise(o + d * 5.0 + Vec3::Y * y * 3.0)), Vec2::ZERO);
        } }
        for k in 0..prof.len() as u32 - 1 { for s in 0..seg { let q = b + k * (seg + 1) + s; self.i.extend([q, q + seg + 1, q + 1, q + 1, q + seg + 1, q + seg + 2]); } }
    }
}

/// Pist dışındaki tepeler.
fn hill(x: f32, z: f32) -> f32 {
    let dx = (x - 100.0).abs() - 190.0;
    let dz = z.abs() - TRACK_HALF - 22.0;
    let d = Vec2::new(dx.max(0.0), dz.max(0.0)).length();
    let k = (d / 260.0).min(1.6);
    k * k * (7.0 + 17.0 * (noise(Vec3::new(x * 0.0042, 0.3, z * 0.0042)) + 0.35 * noise(Vec3::new(x * 0.013, 5.0, z * 0.013)))) + 0.25 * noise(Vec3::new(x * 0.06, 9.0, z * 0.06)) * (d / 20.0).min(1.0)
}
fn grid(xs: &[f32], zs: &[f32], h: impl Fn(f32, f32) -> f32, hole: Option<Rect>, tone: impl Fn(f32, f32) -> f32) -> Mesh {
    let mut k = Kit::default();
    for &z in zs { for &x in xs {
        let e = 0.09;
        let n = Vec3::new(h(x - e, z) - h(x + e, z), 2.0 * e, h(x, z - e) - h(x, z + e)).normalize();
        k.v(Vec3::new(x, h(x, z), z), n, Vec3::splat(tone(x, z)), Vec2::ZERO);
    } }
    let w = xs.len() as u32;
    for j in 0..zs.len() as u32 - 1 { for i in 0..w - 1 {
        let c = Vec2::new((xs[i as usize] + xs[i as usize + 1]) * 0.5, (zs[j as usize] + zs[j as usize + 1]) * 0.5);
        if hole.is_some_and(|r| r.contains(c)) { continue; }
        let q = j * w + i;
        k.i.extend([q, q + w, q + 1, q + 1, q + w, q + w + 1]);
    } }
    k.mesh()
}
const X0: f32 = -30.0;
const X1: f32 = 270.0;
fn lin(a: f32, b: f32, n: usize) -> Vec<f32> { (0..=n).map(|i| a + (b - a) * i as f32 / n as f32).collect() }

/// Gölgelendiricideki göğün yumuşak hâli; ortam ışığı küpleri bundan üretilir.
fn sky(d: Vec3) -> Vec3 {
    let ss = |a: f32, b: f32, x: f32| { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) };
    if d.y < 0.0 { return Vec3::new(0.34, 0.29, 0.19).lerp(Vec3::new(0.52, 0.47, 0.38), ss(-0.25, 0.0, d.y)) * 0.62; }
    let c = Vec3::new(0.86, 0.78, 0.64).lerp(Vec3::new(0.30, 0.54, 0.70), ss(0.0, 0.26, d.y)).lerp(Vec3::new(0.045, 0.17, 0.36), ss(0.12, 0.85, d.y));
    let s = d.dot(sun_dir()).max(0.0);
    c + Vec3::new(1.0, 0.62, 0.30) * (0.34 * s.powi(6) + 0.5 * s.powi(60))
}
/// Küp harita; her mip düzeyi daha geniş bir lobla örneklenir.
fn cube(size: u32, mips: u32, lobe: impl Fn(u32) -> f32) -> Image {
    let mut layers: Vec<u8> = vec![];
    let dir = |f: u32, u: f32, v: f32| match f { 0 => Vec3::new(1.0, -v, -u), 1 => Vec3::new(-1.0, -v, u), 2 => Vec3::new(u, 1.0, v), 3 => Vec3::new(u, -1.0, -v), 4 => Vec3::new(u, -v, 1.0), _ => Vec3::new(-u, -v, -1.0) }.normalize();
    for f in 0..6 { for m in 0..mips {
        let s = (size >> m).max(1);
        let l = lobe(m);
        for y in 0..s { for x in 0..s {
            let d = dir(f, (x as f32 + 0.5) / s as f32 * 2.0 - 1.0, (y as f32 + 0.5) / s as f32 * 2.0 - 1.0);
            let (mut c, mut w) = (Vec3::ZERO, 0.0);
            const N: u32 = 96;
            for i in 0..N { // Fibonacci küresi, kosinüs ağırlıklı lob
                let y = 1.0 - 2.0 * (i as f32 + 0.5) / N as f32;
                let a = i as f32 * 2.399963;
                let r = (1.0 - y * y).sqrt();
                let q = (d + Vec3::new(r * a.cos(), y, r * a.sin()) * l).normalize_or(d);
                let k = q.dot(d).max(0.0);
                c += sky(q) * k; w += k;
            }
            c /= w.max(1e-4);
            for v in [c.x, c.y, c.z, 1.0] { layers.extend(half_bits(v).to_le_bytes()); }
        } }
    } }
    let mut img = Image::new_uninit(Extent3d { width: size, height: size, depth_or_array_layers: 6 }, TextureDimension::D2, TextureFormat::Rgba16Float, RenderAssetUsages::RENDER_WORLD);
    img.texture_descriptor.mip_level_count = mips;
    img.data = Some(layers);
    img.texture_view_descriptor = Some(TextureViewDescriptor { dimension: Some(TextureViewDimension::Cube), ..default() });
    img
}
fn half_bits(v: f32) -> u16 {
    let b = v.max(0.0).to_bits();
    let e = ((b >> 23) as i32) - 112;
    if e <= 0 { 0 } else { ((e as u16) << 10) | ((b >> 13) & 0x3ff) as u16 }
}

/// Rakam şeridi (0-9), oyunun kendi yazı tipinden.
fn digit_strip() -> Image {
    use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
    let font = FontRef::try_from_slice(include_bytes!("../assets/BarlowCondensed-Bold.ttf")).unwrap();
    const W: usize = 96; const H: usize = 160;
    let mut px = vec![0u8; W * 10 * H];
    let sc = font.as_scaled(PxScale::from(208.0));
    for d in 0..10 {
        let g = font.glyph_id((b'0' + d as u8) as char);
        if let Some(o) = font.outline_glyph(g.with_scale(PxScale::from(208.0))) {
            let b = o.px_bounds();
            let ox = (W as f32 - b.width()) * 0.5;
            let oy = (H as f32 - b.height()) * 0.5;
            o.draw(|x, y, c| { let (x, y) = (x as usize + ox as usize, y as usize + oy as usize); if x < W && y < H { px[y * W * 10 + d * W + x] = (c * 255.0) as u8; } });
        }
    }
    let _ = sc.height();
    // Mip zinciri: uzaktan titremesin.
    let (mut w, mut h, mut lvl, mut all, mut mips) = (W * 10, H, px.clone(), px, 1);
    while w > 20 && h > 4 {
        let (nw, nh) = (w / 2, h / 2);
        lvl = (0..nw * nh).map(|k| { let (x, y) = (k % nw * 2, k / nw * 2); ((lvl[y * w + x] as u32 + lvl[y * w + x + 1] as u32 + lvl[(y + 1) * w + x] as u32 + lvl[(y + 1) * w + x + 1] as u32) / 4) as u8 }).collect();
        all.extend(&lvl);
        (w, h) = (nw, nh); mips += 1;
    }
    let mut img = Image::new_uninit(Extent3d { width: (W * 10) as u32, height: H as u32, depth_or_array_layers: 1 }, TextureDimension::D2, TextureFormat::R8Unorm, RenderAssetUsages::RENDER_WORLD);
    img.texture_descriptor.mip_level_count = mips;
    img.data = Some(all);
    img.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor { address_mode_u: ImageAddressMode::ClampToEdge, mag_filter: ImageFilterMode::Linear, min_filter: ImageFilterMode::Linear, mipmap_filter: ImageFilterMode::Linear, ..default() });
    img
}

#[derive(Resource, Clone)]
pub struct EnvMaps { pub diffuse: Handle<Image>, pub specular: Handle<Image> }

const CHUNK: f32 = 9.0;
fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut sky_m: ResMut<Assets<SkyMat>>, mut ground_m: ResMut<Assets<GroundMat>>, mut grass_m: ResMut<Assets<GrassMat>>, mut std_m: ResMut<Assets<StandardMaterial>>, herd: Res<crate::herd::HerdGpu>) {
    commands.insert_resource(EnvMaps { diffuse: images.add(cube(8, 1, |_| 1.0)), specular: images.add(cube(32, 6, |m| [0.02, 0.12, 0.28, 0.5, 0.8, 1.0][m as usize])) });
    commands.spawn((Sun, DirectionalLight { color: Color::srgb(1.0, 0.885, 0.72), illuminance: 12500.0, shadow_maps_enabled: true, ..default() }, Transform::default().looking_to(-sun_dir(), Vec3::Y), cascades(Quality::High)));
    let sky = sky_m.add(SkyMat { sun: sun_dir().extend(1.0) });
    let mut dome = Sphere::new(1.0).mesh().uv(48, 24);
    if let Some(Indices::U32(i)) = dome.indices_mut() { for t in i.chunks_mut(3) { t.swap(0, 1); } }
    commands.spawn((SkyDome, Mesh3d(meshes.add(dome)), MeshMaterial3d(sky.clone()), Transform::from_scale(Vec3::splat(2600.0)), NoFrustumCulling, NotShadowCaster));

    let ground = ground_m.add(GroundMat { base: StandardMaterial { perceptual_roughness: 0.95, reflectance: 0.2, ..default() }, extension: GroundExt { track: Track { record: 0.0, half: TRACK_HALF, lane: LANE, detail: 1.0 }, digits: images.add(digit_strip()), herd: herd.data.clone() } });
    // Tepeler: merkezden uzaklaştıkça seyrelen ızgara; ortası pist için delik.
    let spread = |c: f32, half: f32| -> Vec<f32> { let mut v = vec![]; let mut d = 0.0; let mut s = 6.0; while d < 1700.0 { d += s; s *= 1.075; v.push(d); } let mut a: Vec<f32> = v.iter().rev().map(|d| c - half - d).collect(); a.extend(lin(c - half, c + half, 24)); a.extend(v.iter().map(|d| c + half + d)); a };
    let (xs, zs) = (spread((X0 + X1) * 0.5, (X1 - X0) * 0.5), spread(0.0, TRACK_HALF + 6.0));
    let hole = Rect::new(X0, -TRACK_HALF - 6.0, X1, TRACK_HALF + 6.0);
    commands.spawn((Mesh3d(meshes.add(grid(&xs, &zs, hill, Some(hole), |_, _| 0.5))), MeshMaterial3d(ground.clone()), NotShadowCaster));
    let flat = meshes.add(grid(&lin(X0, X1, 24), &lin(-TRACK_HALF - 6.0, TRACK_HALF + 6.0, 24), |_, _| 0.0, None, |_, _| 0.5));
    commands.spawn((TrackMesh, Mesh3d(flat.clone()), MeshMaterial3d(ground.clone()), NotShadowCaster));

    // Kavaklar: iki yanda sıra, uzakta kümeler. Kayalar.
    let mut k = Kit::default();
    let (leaf0, leaf1, bark) = (hex(0x2F4524), hex(0x6C7A3C), hex(0x8E8069));
    let tree = |k: &mut Kit, x: f32, z: f32, h: f32| {
        let o = Vec3::new(x, hill(x, z) - 0.2, z);
        k.lathe(o, &[(0.0, 0.17), (h * 0.3, 0.12)], 6, |_| bark, 0.0);
        let w = h * 0.085 * (1.0 + 0.25 * noise(o));
        k.lathe(o, &[(h * 0.10, w * 0.25), (h * 0.18, w * 0.85), (h * 0.26, w * 1.0), (h * 0.34, w * 1.1), (h * 0.43, w * 1.02), (h * 0.52, w), (h * 0.61, w * 0.86), (h * 0.70, w * 0.78), (h * 0.79, w * 0.56), (h * 0.88, w * 0.36), (h, 0.02)], 13, |t| leaf0.lerp(leaf1, t * 0.75), 0.55);
    };
    // Yuvarlak taçlı ağaç ve çalı: kavakların arasında, tepelere doğru küçülerek seyrelir.
    let round = |k: &mut Kit, x: f32, z: f32, r: f32, bush: bool| {
        let o = Vec3::new(x, hill(x, z) - 0.15, z);
        let (c0, c1) = (hex(0x34431F), hex(if bush { 0x8A8648 } else { 0x7C8440 }));
        let base = if bush { 0.0 } else { r * 0.9 };
        if !bush { k.lathe(o, &[(0.0, r * 0.13), (base + r * 0.5, r * 0.08)], 5, |_| bark, 0.0); }
        for j in 0..if bush { 2 } else { 4 } {
            let a = j as f32 * 2.4 + x;
            let q = o + Vec3::new(a.cos(), 0.0, a.sin()) * r * 0.42 + Vec3::Y * (base + r * 0.22 * noise(Vec3::new(a, x, z)));
            let s = r * (0.72 + 0.2 * noise(Vec3::new(a * 3.0, z, 1.0)));
            k.lathe(q, &[(0.0, s * 0.35), (s * 0.28, s * 0.86), (s * 0.62, s), (s * 1.0, s * 0.82), (s * 1.32, s * 0.45), (s * 1.48, 0.02)], 8, |t| c0.lerp(c1, t), 0.6);
        }
    };
    let rn = |a: f32, b: f32| noise(Vec3::new(a * 1.73, b * 5.1, a * 0.37 + b));
    // Kavak koruları: tek sıra yerine değişen uzaklıkta kümeler; aralar açık kalır.
    for i in 0..34 {
        let a = i as f32;
        let s = if i % 2 == 0 { -1.0 } else { 1.0 };
        let (cx, cz) = (-70.0 + a * 11.5 + 9.0 * rn(a, 1.0), s * (TRACK_HALF + 30.0 + 95.0 * rn(a, 2.0).abs().powf(1.3)));
        for j in 0..(2 + ((rn(a, 3.0) + 1.0) * 2.6) as i32) {
            let b = a * 7.0 + j as f32;
            tree(&mut k, cx + 7.0 * rn(b, 4.0), cz + s * 6.0 * rn(b, 5.0).abs(), 12.0 + 7.0 * rn(b, 6.0));
        }
    }
    for i in 0..170 {
        let a = i as f32;
        let s = if i % 2 == 0 { -1.0 } else { 1.0 };
        let d = 16.0 + 210.0 * (i as f32 / 170.0).powf(1.5);
        let (x, z) = (100.0 + 210.0 * rn(a, 7.0) * 1.3, s * (TRACK_HALF + d + 10.0 * rn(a, 8.0)));
        let bush = i % 3 != 0;
        round(&mut k, x, z, if bush { 0.7 + 0.8 * rn(a, 9.0).abs() } else { 2.4 + 1.3 * rn(a, 9.0) }, bush);
    }
    for i in 0..26 { let a = i as f32; let (x, z) = (-70.0 - 55.0 * noise(Vec3::new(a * 1.3, 0.0, 0.5)).abs(), 150.0 * noise(Vec3::new(a * 2.1, 3.0, 0.2))); tree(&mut k, x, z, 11.0 + 5.0 * noise(Vec3::splat(a * 0.77))); }
    for i in 0..70 {
        let a = i as f32;
        let z = (TRACK_HALF + 4.0 + 26.0 * noise(Vec3::new(a * 3.1, 1.0, 0.0)).abs()) * if i % 2 == 0 { 1.0 } else { -1.0 };
        let o = Vec3::new(110.0 + 150.0 * noise(Vec3::new(a * 1.9, 7.0, 0.3)), hill(110.0, z) - 0.1, z);
        let r = 0.3 + 0.9 * noise(Vec3::splat(a * 0.61)).abs();
        k.lathe(o, &[(0.0, r * 1.1), (r * 0.45, r), (r * 0.8, r * 0.62), (r * 0.98, 0.01)], 8, |_| hex(0x8F8573), 0.5);
    }
    let prop = std_m.add(StandardMaterial { perceptual_roughness: 0.9, reflectance: 0.2, ..default() });
    commands.spawn((Mesh3d(meshes.add(k.mesh())), MeshMaterial3d(prop.clone())));

    // Ot: tek küme ağı, kamera çevresinde döşenir.
    let grass = grass_m.add(GrassMat { base: StandardMaterial { perceptual_roughness: 0.9, reflectance: 0.15, cull_mode: None, double_sided: true, ..default() }, extension: GrassExt { reach: Vec4::splat(34.0), land: images.add(land(1, 1, &[0.0])), relief: Vec4::ZERO } });
    let mut k = Kit::default();
    let mut rnd = { let mut s = 91u32; move || { s = s.wrapping_mul(1664525).wrapping_add(1013904223); (s >> 8) as f32 / 16777216.0 } };
    let mut nest = Vec2::ZERO;
    for t in 0..620 {
        // Her yedi öbekten altısı bir ocağın çevresinde toplanır.
        if t % 7 == 0 { nest = Vec2::new(rnd() * CHUNK, rnd() * CHUNK); }
        let r = (nest + Vec2::new(rnd() - 0.5, rnd() - 0.5) * 0.9 * rnd()).clamp(Vec2::ZERO, Vec2::splat(CHUNK));
        let tall = 0.028 + 0.13 * rnd() * rnd() * rnd();
        let tone = hex(0x66682F).lerp(hex(0xAE9658), rnd());
        for _ in 0..6 {
            let a = rnd() * 6.283;
            let d = Vec3::new(a.cos(), 0.0, a.sin());
            let s = Vec3::new(-d.z, 0.0, d.x) * 0.0055;
            let b = Vec3::new(r.x, 0.0, r.y) + d * 0.03 * rnd();
            let h = tall * (0.6 + 0.6 * rnd());
            let i0 = [b - s, b + s, b + d * h * 0.25 + Vec3::Y * h * 0.62 + s * 0.7, b + d * h * 0.62 + Vec3::Y * h].map(|p| k.v(p, Vec3::Y, tone * (0.75 + 0.5 * rnd()), r));
            k.i.extend([i0[0], i0[1], i0[2], i0[0], i0[2], i0[3]]);
        }
    }
    let tuft = meshes.add(k.mesh());
    for i in -4..=4 { for j in -4..=4 { commands.spawn((Tuft(i, j), Mesh3d(tuft.clone()), MeshMaterial3d(grass.clone()), Transform::default(), NotShadowCaster)); } }
    let block = std_m.add(StandardMaterial { base_color: Color::srgb_u8(0xA8, 0x8B, 0x63), perceptual_roughness: 0.85, ..default() });
    commands.insert_resource(WorldRes { ground, sky, grass, flat, block, rev: 0 });
}
fn cascades(q: Quality) -> bevy::light::CascadeShadowConfig {
    let (n, far) = match q { Quality::Low => (1, 18.0), Quality::Mid => (2, 42.0), Quality::High => (3, 85.0) };
    CascadeShadowConfigBuilder { num_cascades: n, minimum_distance: 0.2, maximum_distance: far, first_cascade_far_bound: 9.0, overlap_proportion: 0.15 }.build()
}

fn follow(cam: Query<&Transform, With<Camera3d>>, mut dome: Query<&mut Transform, (With<SkyDome>, Without<Camera3d>)>, mut tufts: Query<(&Tuft, &mut Transform), (Without<Camera3d>, Without<SkyDome>)>) {
    let Ok(c) = cam.single() else { return };
    for mut t in &mut dome { t.translation = c.translation; }
    // Öbekler bakılan yöne doğru kaydırılır; döşeme adımı sabit, zıplama olmaz.
    let f = c.translation + c.forward().with_y(0.0).normalize_or(Vec3::X) * 14.0;
    let (ci, cj) = ((f.x / CHUNK).floor() as i32, (f.z / CHUNK).floor() as i32);
    for (u, mut t) in &mut tufts {
        let p = Vec3::new((ci + u.0) as f32 * CHUNK, 0.0, (cj + u.1) as f32 * CHUNK);
        if t.translation != p { t.translation = p; }
    }
}

/// Engebeli zemin: her kulvar, fiziğin y=0 çevresindeki şeridini gösterir (yaratıklar ayrı dünyalarda koşar).
fn terrain(mut commands: Commands, sim: Res<Sim>, mut w: ResMut<WorldRes>, mut meshes: ResMut<Assets<Mesh>>, mut images: ResMut<Assets<Image>>, mut grass: ResMut<Assets<GrassMat>>, mut track: Query<&mut Mesh3d, With<TrackMesh>>, blocks: Query<Entity, With<Block>>) {
    if w.rev == sim.ground_rev { return; }
    w.rev = sim.ground_rev;
    for e in &blocks { commands.entity(e).despawn(); }
    let g = sim.ground.clone();
    let Ok(mut m) = track.single_mut() else { return };
    if g.heights.is_empty() { m.0 = w.flat.clone(); if let Some(mut k) = grass.get_mut(&w.grass) { k.extension.land = images.add(land(1, 1, &[0.0])); } } else {
        let end = g.origin[0] + g.step * (g.nx - 1) as f32;
        let mut xs = lin(X0, g.origin[0] - 1.0, 4);
        xs.extend(lin(g.origin[0], end.min(X1 - 2.0), ((end - g.origin[0]) / g.step.max(0.12)) as usize));
        if end < X1 - 2.0 { xs.extend(lin(end + 1.0, X1, 8)); }
        let half = TRACK_HALF + 6.0;
        let zs = lin(-half, half, (2.0 * half / g.step.clamp(0.15, 0.3)) as usize);
        let stacked = sim.lanes.iter().any(|l| *l != 0.0) || sim.lanes.is_empty();
        let h = |x: f32, z: f32| {
            let y = -z;
            let edge = ((half - 1.0 - z.abs()) / 3.0).clamp(0.0, 1.0) * ((x - g.origin[0]) / 1.0).clamp(0.0, 1.0) * ((end - x) / 1.0).clamp(0.0, 1.0);
            sample(&g, x, if stacked { y - (y / LANE).round() * LANE } else { y }) * edge
        };
        // Çevre ortalamasından farkı: çukur eksi, tümsek artı.
        let tone = |x: f32, z: f32| {
            let c = h(x, z);
            let m = |r: f32| (h(x + r, z) + h(x - r, z) + h(x, z + r) + h(x, z - r)) * 0.25;
            0.5 + (((c - m(0.22)) * 30.0 + (c - m(0.5)) * 16.0).clamp(-1.0, 1.0)) * 0.5
        };
        m.0 = meshes.add(grid(&xs, &zs, h, None, tone));
        if let Some(mut k) = grass.get_mut(&w.grass) { k.extension.land = images.add(land(g.nx, g.ny, &g.heights)); k.extension.relief = Vec4::new(g.origin[0], g.origin[1], 1.0 / g.step, if stacked { LANE } else { 0.0 }); }
    }
    if g.blocks.is_empty() { return; }
    let cube = meshes.add(Cuboid::new(1.0, 1.0, 1.0));
    let lanes = if sim.lanes.is_empty() { vec![0.0] } else { sim.lanes.clone() };
    for (p, half) in &g.blocks { for l in &lanes {
        let q = Quat::from_xyzw(p.quat[1], p.quat[2], p.quat[3], p.quat[0]);
        commands.spawn((Block, Mesh3d(cube.clone()), MeshMaterial3d(w.block.clone()), Transform { translation: sim_to_bevy(Vec3::from(p.pos) + Vec3::Y * *l), rotation: axis_quat() * q, scale: Vec3::from(*half) * 2.0 }));
    } }
}
/// Zeminin çift doğrusal örneği, sim ekseninde.
pub fn sample(g: &evrim_kontrat::Ground, x: f32, y: f32) -> f32 {
    if g.heights.is_empty() { return 0.0; }
    let (u, v) = (((x - g.origin[0]) / g.step).clamp(0.0, g.nx as f32 - 1.001), ((y - g.origin[1]) / g.step).clamp(0.0, g.ny as f32 - 1.001));
    let (i, j, a, b) = (u as usize, v as usize, u.fract(), v.fract());
    let h = |i: usize, j: usize| g.heights[j * g.nx + i];
    (h(i, j) * (1.0 - a) + h(i + 1, j) * a) * (1.0 - b) + (h(i, j + 1) * (1.0 - a) + h(i + 1, j + 1) * a) * b
}

fn record(sim: Res<Sim>, w: Res<WorldRes>, mut mats: ResMut<Assets<GroundMat>>) {
    let meters = sim.cur.as_ref().is_some_and(|c| c.mode != Mode::Idle && sim.bodies[c.body].skills.get(c.skill).is_some_and(|s| s.unit == "m"));
    let r = if meters { sim.progress.champion.as_ref().map_or(0.0, |c| c.value) } else { 0.0 };
    if mats.get(&w.ground).is_some_and(|m| (m.extension.track.record - r).abs() > 1e-3) && let Some(mut m) = mats.get_mut(&w.ground) { m.extension.track.record = r; }
}

fn quality(q: Res<Quality>, w: Res<WorldRes>, mut grounds: ResMut<Assets<GroundMat>>, mut skies: ResMut<Assets<SkyMat>>, mut grass: ResMut<Assets<GrassMat>>, mut tufts: Query<(&Tuft, &mut Visibility)>, mut sun: Query<(&mut DirectionalLight, &mut bevy::light::CascadeShadowConfig), With<Sun>>, mut map: ResMut<DirectionalLightShadowMap>) {
    if !q.is_changed() { return; }
    let low = *q == Quality::Low;
    if let Some(mut m) = grounds.get_mut(&w.ground) { m.extension.track.detail = if low { 0.0 } else { 1.0 }; }
    if let Some(mut m) = skies.get_mut(&w.sky) { m.sun.w = if low { 0.0 } else { 1.0 }; }
    let ring = match *q { Quality::Low => 1, Quality::Mid => 2, Quality::High => 4 };
    if let Some(mut m) = grass.get_mut(&w.grass) { m.extension.reach = Vec4::splat(CHUNK * (ring as f32 + 0.5)); }
    for (t, mut v) in &mut tufts { *v = if t.0.abs().max(t.1.abs()) <= ring { Visibility::Inherited } else { Visibility::Hidden }; }
    for (_, mut c) in &mut sun { *c = cascades(*q); }
    map.size = if low { 1024 } else { 2048 };
}
