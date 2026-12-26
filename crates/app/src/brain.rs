//! Beyin panosu: spike şeridi, çip, kaslar ve eklemlerde yanan spike'lar. Hepsi yalnız `Focus` verisinden çizilir.
use crate::{sim::*, state::*};
use bevy::{asset::embedded_asset, light::{NotShadowCaster, NotShadowReceiver}, prelude::*, render::{render_resource::AsBindGroup, storage::ShaderBuffer}, shader::ShaderRef};
use evrim_kontrat::*;

macro_rules! ui_mat { ($n:ident, $p:literal) => {
    #[derive(Asset, AsBindGroup, TypePath, Clone)]
    pub struct $n { #[storage(0, read_only)] pub data: Handle<ShaderBuffer> }
    impl UiMaterial for $n { fn fragment_shader() -> ShaderRef { concat!("embedded://evrim/golge/", $p).into() } }
} }
ui_mat!(StripMat, "serit.wesl");
ui_mat!(ChipMat, "cip.wesl");
ui_mat!(ChartMat, "grafik.wesl");

/// Şeridin uzunluğu (tik): birkaç adım sığar. Sakin görünümdeki küçük şerit son MINI tiki gösterir.
pub const COLS: usize = 900;
pub const MINI: usize = 400;
const HEAD: usize = 80;
/// Parlamaların sönme hızı (1/s).
const FADE: f32 = 20.0;
// Tampon boyları sabittir: arayüz malzemesi, boyu değişen tamponun eskisine bağlı kalır.
const WORDS: usize = 16;
const CELLS: usize = 32 + WORDS * 32;
/// Çip çiziminin boyu (piksel).
pub const CHIP: [f32; 2] = [330.0, 236.0];
const CHART: usize = 420;
/// Öbek renkleri: duyu, halka, ara, motor, sonrası döner.
pub const GROUP_COL: [Color; 5] = [Color::srgb(0.56, 0.80, 0.75), Color::srgb(0.96, 0.74, 0.25), Color::srgb(0.95, 0.91, 0.82), Color::srgb(0.95, 0.45, 0.28), Color::srgb(0.70, 0.72, 0.95)];
fn lin(c: Color) -> Vec3 { let l = c.to_linear(); Vec3::new(l.red, l.green, l.blue) }

/// Şeritteki bir bant: ad, nöron sayısı, satır başına nöron, üst ve alt (0..1).
#[derive(Clone, PartialEq)]
pub struct Band { pub title: String, pub start: usize, pub len: usize, pub pool: usize, pub y: [f32; 2], pub col: usize, pub bar: bool }
#[derive(Resource, Default)]
pub struct Brain {
    pub strip: Handle<ShaderBuffer>, pub mini: Handle<ShaderBuffer>, pub chip: Handle<ShaderBuffer>, pub chart: Handle<ShaderBuffer>,
    pub key: Option<(u64, usize, usize, u64)>, pub bands: Vec<Band>, words: usize, head: usize, bits: Vec<u32>,
    /// Nöron ve giriş başına sönen parlama; eklem başına motor spike'ı.
    glow: Vec<f32>, joint: Vec<f32>, last_tick: u64,
    /// Motor nöronu -> eklem ve bir spike'ının eklem ışığına katkısı.
    drives: Vec<Option<(usize, f32)>>,
    pub muscles: Vec<Section>, pub layout_rev: u32, chart_rev: usize,
}
#[derive(Component)]
struct Nerve(usize);
#[derive(Component)]
struct Ring;
/// Işıma basamağı: her basamak ortak bir malzeme.
const GLOWS: usize = 8;
#[derive(Resource)]
struct NerveRes { mesh: Handle<Mesh>, mats: Vec<Handle<StandardMaterial>> }

pub struct BrainPlugin;
impl Plugin for BrainPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "golge/serit.wesl");
        embedded_asset!(app, "golge/cip.wesl");
        embedded_asset!(app, "golge/grafik.wesl");
        app.add_plugins((UiMaterialPlugin::<StripMat>::default(), UiMaterialPlugin::<ChipMat>::default(), UiMaterialPlugin::<ChartMat>::default()))
            .add_systems(PreStartup, init).add_systems(Update, (feed, chart, nerves, ring).chain().in_set(Step::Hud));
    }
}
fn init(mut commands: Commands, mut buffers: ResMut<Assets<ShaderBuffer>>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    commands.insert_resource(Brain { strip: buffers.add(ShaderBuffer::from(vec![0u32; HEAD + COLS * WORDS])), mini: buffers.add(ShaderBuffer::from(vec![0u32; HEAD + COLS * WORDS])), chip: buffers.add(ShaderBuffer::from(vec![[0f32; 4]; CELLS])), chart: buffers.add(ShaderBuffer::from(vec![[0f32; 4]; CHART])), ..default() });
    let mats_ = &mut *mats;
    let mats = (0..GLOWS).map(|i| { let g = 0.05 + 1.5 * (i as f32 / (GLOWS - 1) as f32).powf(1.6); mats_.add(StandardMaterial { base_color: Color::linear_rgba(1.0 * g, 0.62 * g, 0.20 * g, 0.75), unlit: true, cull_mode: None, alpha_mode: AlphaMode::Add, depth_bias: 1.0e6, fog_enabled: false, ..default() }) }).collect();
    commands.insert_resource(NerveRes { mesh: meshes.add(filament()), mats });
    let gold = mats_.add(StandardMaterial { base_color: Color::srgba(0.98, 0.80, 0.36, 0.42), unlit: true, alpha_mode: AlphaMode::Blend, ..default() });
    commands.spawn((Ring, Mesh3d(meshes.add(Annulus::new(0.96, 1.0).mesh().resolution(64).build().rotated_by(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)))), MeshMaterial3d(gold), Transform::default(), Visibility::Hidden, NotShadowCaster, NotShadowReceiver));
}

fn layout(br: &mut Brain, b: &BodyInfo) {
    let nc = b.contacts.len();
    br.words = (b.inputs + b.neurons + nc).div_ceil(32);
    if br.words > WORDS { warn!("{}: {} satır şeride sığmıyor, sondakiler çizilmez", b.key, b.inputs + b.neurons + nc); br.words = WORDS; }
    br.bits = vec![0; COLS * br.words];
    br.head = 0;
    br.glow = vec![0.0; b.inputs + b.neurons];
    br.joint = vec![0.0; b.joints.len()];
    br.drives = vec![None; b.neurons];
    for (j, x) in b.joints.iter().enumerate() { 
        // Işık sürekli sönerken (FADE) bütün öbek tepe sıklığında (4 tikte bir) atınca 1'de durur: parlaklık kasın sıklığıdır.
        let gain = if b.pool > 1 { FADE * b.tick_ms * 4e-3 / (b.pool * (1 + x.neurons.1.is_some() as usize)) as f32 } else { 1.0 };
        for n in [Some(x.neurons.0), x.neurons.1].into_iter().flatten().flat_map(|n| n..n + b.pool) { if let Some(d) = br.drives.get_mut(n) { *d = Some((j, gain)); } }
    }
    // Bantlar: nöron öbekleri ve temaslar; duyu kanalları çipte görünür. Her satır aynı yükseklikte ki spike'lar seçilsin.
    let mut v: Vec<(String, usize, usize, usize, usize)> = vec![];      // son: satır başına nöron, 0: temas
    for g in b.groups.iter().filter(|g| g.start >= b.inputs) { v.push((g.title.clone(), g.start, g.len, 1 + v.len() % 4, if g.title == "Motor" { b.pool } else { 1 })); }
    if nc > 0 { v.push(("Temas".into(), b.inputs + b.neurons, nc, 0, 0)); }
    let w: Vec<f32> = v.iter().map(|x| ((x.2 / x.4.max(1)) as f32).max(4.0)).collect();
    let sum: f32 = w.iter().sum();
    let gap = 0.022;
    let k = (1.0 - gap * (v.len() - 1) as f32) / sum;
    let mut y = 0.0;
    br.bands = v.into_iter().zip(w).map(|(x, w)| { let y0 = y; y += w * k + gap; Band { title: x.0, start: x.1, len: x.2, col: x.3, bar: x.4 == 0, pool: x.4, y: [y0, y0 + w * k] } }).collect();
    br.muscles = sections(b);
    br.layout_rev += 1;
}
/// Kas panelinin bir bölümü. Çiftli bölümde satır = (ad, sol, sağ); orta hat kaslarında yalnız ilki doludur.
#[derive(Clone, PartialEq, Debug)]
pub struct Section { pub title: &'static str, pub paired: bool, pub rows: Vec<(String, Option<usize>, Option<usize>)> }
fn sections(b: &BodyInfo) -> Vec<Section> {
    const ORDER: [&str; 8] = ["Yukarı-aşağı", "Sağa-sola", "Gövde", "Kuyruk", "Kollar", "Ön bacaklar", "Bacaklar", "Arka bacaklar"];
    let quad = b.parts.iter().any(|p| p.name.starts_with("on_pati"));
    let mut v: Vec<Section> = vec![];
    let mut stems: Vec<((usize, String), usize)> = vec![];
    for (i, j) in b.joints.iter().enumerate() {
        let stem = j.name.trim_end_matches("_sol").trim_end_matches("_sag").to_string();
        let part = b.parts[j.part].name.as_str();
        let has = |l: &[&str]| l.iter().any(|k| stem.starts_with(k) || part.starts_with(k));
        let title = if stem.starts_with("dikey") { ORDER[0] } else if j.side == Side::Middle && has(&["yana"]) { ORDER[1] } else if has(&["kuyruk"]) { ORDER[3] } else if j.side == Side::Middle { ORDER[2] }
            else if has(&["omuz", "dirsek", "ustkol", "onkol", "kol", "el_", "on_"]) { if quad { ORDER[5] } else { ORDER[4] } } else if quad { ORDER[7] } else { ORDER[6] };
        let paired = j.side != Side::Middle;
        let k = v.iter().position(|s| s.title == title && s.paired == paired).unwrap_or_else(|| { v.push(Section { title, paired, rows: vec![] }); v.len() - 1 });
        if let Some((_, r)) = stems.iter().find(|x| x.0 == (k, stem.clone())) {
            let row = &mut v[k].rows[*r];
            if j.side == Side::Right { row.2 = Some(i) } else { row.1 = Some(i) }
            continue;
        }
        stems.push(((k, stem), v[k].rows.len()));
        let t = j.title.trim_start_matches("Sol ").trim_start_matches("Sağ ").trim_end_matches(" yukarı-aşağı").trim_end_matches(" sağa-sola");
        let t = if title == ORDER[0] || title == ORDER[1] { t.to_string() } else { j.title.trim_start_matches("Sol ").trim_start_matches("Sağ ").to_string() };
        let mut c = t.chars();
        let t = c.next().map_or(String::new(), |f| lower_tr(f) + c.as_str());
        v[k].rows.push(if j.side == Side::Right { (t, None, Some(i)) } else { (t, Some(i), None) });
    }
    v.sort_by_key(|s| ORDER.iter().position(|o| *o == s.title));
    v
}
/// Kas panelinin satır yüksekliği ve bölüm başlığı payı (piksel), panel boyuna sığacak biçimde.
pub const MUSCLE_H: f32 = 306.0;
pub const HEAD_H: f32 = 23.0;
pub fn row_h(m: &[Section]) -> f32 { ((MUSCLE_H - HEAD_H * m.len() as f32) / m.iter().map(|s| s.rows.len()).sum::<usize>().max(1) as f32).clamp(9.0, 22.0) }

fn lower_tr(c: char) -> String { match c { 'I' => "ı".into(), 'İ' => "i".into(), c => c.to_lowercase().collect() } }

/// Çipin hücre düzeni: solda duyu, ortada öbekler, altta kaslar ayrı panelde.
fn chip_cells(br: &Brain, b: &BodyInfo) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0; 4]; 32];
    let mut g: Vec<([f32; 4], [f32; 4], [f32; 4])> = vec![];
    let col = |i: usize| { let c = lin(GROUP_COL[i]); [c.x, c.y, c.z, 0.0] };
    let aspect = CHIP[0] / CHIP[1];
    let mut put = |x: f32, y: f32, w: f32, h: f32, start: usize, len: usize, c: usize| {
        if len == 0 { return; }
        let cols = ((len as f32 * w * aspect / h).sqrt().ceil()).clamp(1.0, len as f32);
        let rows = (len as f32 / cols).ceil();
        let cell = (w * aspect / cols).min(h / rows);
        g.push(([x, y, cell * cols / aspect, cell * rows], [cols, rows, start as f32, len as f32], col(c)));
    };
    let nb: Vec<&Band> = br.bands.iter().filter(|x| !x.bar && x.start >= b.inputs).collect();
    put(0.0, 0.0, 0.27, 1.0, 0, b.inputs, 0);
    let tot: f32 = nb.iter().map(|x| (x.len as f32).powf(0.8)).sum::<f32>().max(1.0);
    let gap = 0.05;
    let free = 1.0 - gap * (nb.len().max(1) - 1) as f32;
    let mut y = 0.0;
    for x in nb.iter().take(8) { let h = (x.len as f32).powf(0.8) / tot * free; put(0.33, y, 0.67, h, x.start, x.len, x.col); y += h + gap; }
    out[0][0] = g.len() as f32;
    for (i, x) in g.iter().enumerate() { out[1 + i * 3] = x.0; out[2 + i * 3] = x.1; out[3 + i * 3] = x.2; }
    out
}

fn feed(mut br: ResMut<Brain>, sim: Res<Sim>, time: Res<Time>, mut buffers: ResMut<Assets<ShaderBuffer>>, ui: Res<Ui>) {
    let Some(cur) = sim.cur.as_ref() else { return };
    let Some(fo) = cur.focus.as_ref() else { return };
    let b = &sim.bodies[cur.body];
    let br = &mut *br;
    let id = cur.creatures.get(fo.creature).map_or(0, |c| c.id);
    let key = (cur.run, cur.body, fo.creature, id);
    if br.key != Some(key) {
        if br.key.is_none_or(|k| k.1 != cur.body || k.0 != cur.run) || br.bands.is_empty() { layout(br, b); } else { br.bits.fill(0); br.glow.fill(0.0); br.joint.fill(0.0); }
        br.key = Some(key);
    }
    let decay = (-time.delta_secs() * FADE).exp();
    for g in br.glow.iter_mut().chain(&mut br.joint) { *g *= decay; }
    let n = b.inputs + b.neurons;
    {
        for (tick, t) in &sim.due {
            let tick = *tick;
            let slot = br.head * br.words;
            br.bits[slot..slot + br.words].fill(0);
            for (i, _) in t.iter().take(n.min(br.words * 32)).enumerate().filter(|x| *x.1 != 0) {
                br.bits[slot + (i >> 5)] |= 1 << (i & 31);
                br.glow[i] = 1.0;
                if i >= b.inputs && let Some((j, g)) = br.drives[i - b.inputs] { br.joint[j] = (br.joint[j] + g).min(1.0); }
            }
            for (c, _) in fo.contacts.iter().enumerate().filter(|x| *x.1) { let i = n + c; if c < b.contacts.len() && i < br.words * 32 { br.bits[slot + (i >> 5)] |= 1 << (i & 31); } }
            br.head = (br.head + 1) % COLS;
            br.last_tick = tick + 1;
        }
    }
    if !ui.panels || ui.menu { return; }
    let motor: Vec<Band> = br.bands.iter().filter(|x| x.title == "Motor" || x.title == "motor").map(|x| Band { y: [0.0, 1.0], ..x.clone() }).collect();
    let (to, bands, window) = if ui.brain { (&br.strip, &br.bands, COLS) } else { (&br.mini, &motor, MINI) };
    if let Some(mut buf) = buffers.get_mut(to) {
        let mut h = vec![0u32; HEAD];
        (h[0], h[1], h[2], h[3]) = (COLS as u32, br.words as u32, br.head as u32, bands.len().min(9) as u32);
        (h[4], h[5]) = (window as u32, (br.last_tick % 250) as u32);
        for (i, x) in bands.iter().take(9).enumerate() {
            let c = lin(GROUP_COL[x.col]);
            h[8 + i * 8..16 + i * 8].copy_from_slice(&[x.start as u32, x.len as u32, x.y[0].to_bits(), x.y[1].to_bits(), c.x.to_bits(), c.y.to_bits(), c.z.to_bits(), x.pool as u32]);
        }
        buf.clear();
        buf.extend_from_slice(&h);
        buf.extend_from_slice(&br.bits);
        buf.extend_from_slice(&vec![0u32; COLS * (WORDS - br.words)]);
    }
    if !ui.brain { return; }
    let mut cells = chip_cells(br, b);
    cells.extend((0..n).map(|i| [if i < b.inputs { 0.0 } else { fo.membrane.get(i - b.inputs).copied().unwrap_or(0.0).clamp(0.0, 1.0) }, br.glow[i], 0.0, 0.0]));
    cells.resize(CELLS, [0.0; 4]);
    if let Some(mut buf) = buffers.get_mut(&br.chip) { buf.clear(); buf.extend_from_slice(&cells); }
}

pub const MUSCLES: usize = 32 + 160;
/// Kas paneli için ayrı malzeme verisi: çiftli bölüm iki sütun, orta hat bölümü tek geniş sütun.
pub fn muscle_cells(br: &Brain, f: &Focus) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0; 4]; 32];
    let c = lin(GROUP_COL[4]);
    let (h, mut y, mut g) = (row_h(&br.muscles), 0.0, 0);
    for s in &br.muscles {
        y += HEAD_H;
        let n = s.rows.len();
        for (k, (x, w)) in (if s.paired { vec![(0.0, 0.27), (0.73, 0.27)] } else { vec![(0.46, 0.54)] }).into_iter().enumerate() {
            if g >= 10 { break; }
            let start = out.len() - 32;
            (out[1 + g * 3], out[2 + g * 3], out[3 + g * 3]) = ([x, y / MUSCLE_H, w, h * n as f32 / MUSCLE_H], [1.0, n as f32, start as f32, n as f32], [c.x, c.y, c.z, 1.0]);
            g += 1;
            for r in &s.rows { let j = if k == 0 { r.1 } else { r.2 }; out.push(j.map_or([0.0; 4], |j| [f.command.get(j).copied().unwrap_or(0.0), f.effort.get(j).copied().unwrap_or(0.0), 0.0, 1.0])); }
        }
        y += h * n as f32;
    }
    out[0][0] = g as f32;
    out.resize(MUSCLES, [0.0; 4]);
    out
}

fn chart(mut br: ResMut<Brain>, sim: Res<Sim>, mut buffers: ResMut<Assets<ShaderBuffer>>) {
    let s = &sim.progress.stats;
    let rev = s.len() * 7 + sim.cur.as_ref().map_or(0, |c| c.run as usize) * 100_003 + 1;
    if br.chart_rev == rev { return; }
    br.chart_rev = rev;
    let top = chart_top(s);
    let k = s.len().div_ceil(400).max(1);
    let mut v = vec![[0.0, top.0, top.1, 0.0]];
    // aile sayısı yalnız soy tükenip yenileri gelince artar
    let anew = |i: usize| i > 0 && s[i].families > s[i - 1].families;
    v.extend(s.chunks(k).enumerate().map(|(n, c)| [c.iter().fold(0.0f32, |a, x| a.max(x.best)), c.iter().map(|x| x.mean).sum::<f32>() / c.len() as f32, (n * k..n * k + c.len()).any(anew) as u8 as f32, 0.0]));
    v[0][0] = (v.len() - 1) as f32;
    v.resize(CHART, [0.0; 4]);
    if let Some(mut b) = buffers.get_mut(&br.chart) { b.clear(); b.extend_from_slice(&v); }
}
/// Dikey eksen üst sınırı ve çizgi aralığı.
pub fn chart_top(s: &[GenStats]) -> (f32, f32) {
    let m = s.iter().fold(0.0f32, |a, x| a.max(x.best)).max(0.5) * 1.08;
    let g = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0].into_iter().find(|g| m / g <= 4.5).unwrap_or(200.0);
    (m, g)
}

/// Kas atınca, oynattığı uzvun içindeki sinir ışır: eklemden uzvun ucuna ince bir çizgi. Parlaklık yalnız
/// o kasın gerçek motor spike'larından gelir; beyin görünümünde sönük sinirler de hafifçe seçilir.
fn nerves(mut commands: Commands, br: Res<Brain>, sim: Res<Sim>, ui: Res<Ui>, res: Res<NerveRes>, mut q: Query<(&Nerve, &mut Transform, &mut Visibility, &mut MeshMaterial3d<StandardMaterial>)>, cam: Query<&GlobalTransform, With<Camera3d>>) {
    let have = q.iter().count();
    let on = sim.cur.as_ref().filter(|c| !ui.menu && c.focus.is_some() && !c.poses.is_empty() && c.mode != Mode::Turbo);
    if let Some(c) = on { for i in have..sim.bodies[c.body].parts.len() { commands.spawn((Nerve(i), Mesh3d(res.mesh.clone()), MeshMaterial3d(res.mats[0].clone()), Transform::default(), Visibility::Hidden, NotShadowCaster, NotShadowReceiver)); } }
    let eye = cam.iter().next().map_or(Vec3::ZERO, |c| c.translation());
    for (n, mut t, mut v, mut m) in &mut q {
        let line = (|| {
            let c = on?;
            let b = &sim.bodies[c.body];
            let mut g = -1.0f32;
            for (j, x) in b.joints.iter().enumerate().filter(|x| x.1.part == n.0) { g = g.max(br.joint.get(j).copied().unwrap_or(0.0)); let _ = x; }
            if g < 0.0 || (g < 0.06 && !ui.brain) { return None; }
            let end = tip(b, n.0)?;
            let p = sim.poses.get(c.focus.as_ref()?.creature * b.parts.len() + n.0)?;
            Some((sim_to_bevy(p.0), sim_to_bevy(p.0 + p.1 * end), g))
        })();
        let Some((a, z, g)) = line else { if *v != Visibility::Hidden { *v = Visibility::Hidden; } continue };
        // Şerit kameraya döner; genişliği uzaklıkla büyür ki ekranda aynı incelikte kalsın.
        let y = (z - a).normalize_or(Vec3::Y);
        let x = y.cross(eye - (a + z) * 0.5).normalize_or(Vec3::X);
        let r = (0.018 + 0.022 * g) * (eye.distance(a) / 5.0).clamp(0.4, 2.6);
        *t = Transform { translation: (a + z) * 0.5, rotation: Quat::from_mat3(&Mat3::from_cols(x, y, x.cross(y))), scale: Vec3::new(r, a.distance(z) + 0.05, 1.0) };
        let mat = &res.mats[((g * GLOWS as f32) as usize).min(GLOWS - 1)];
        if m.0 != *mat { m.0 = mat.clone(); }
        if *v != Visibility::Inherited { *v = Visibility::Inherited; }
    }
}
/// Yumuşak ışık çizgisi: ortası parlak, kenarları ve uçları saydama inen düz ağ (x -1..1, y -0,5..0,5).
fn filament() -> Mesh {
    use bevy::{asset::RenderAssetUsages, mesh::{Indices, PrimitiveTopology}};
    let (xs, ys) = ([(-1.0f32, 0.0f32), (-0.42, 0.07), (-0.13, 0.55), (0.0, 1.0), (0.13, 0.55), (0.42, 0.07), (1.0, 0.0)], [(-0.5f32, 0.0f32), (-0.32, 0.8), (0.0, 1.0), (0.32, 0.8), (0.5, 0.0)]);
    let (mut p, mut c, mut idx) = (vec![], vec![], vec![]);
    for (y, b) in ys { for (x, a) in xs { p.push([x, y, 0.0]); c.push([1.0, 1.0, 1.0, a * b]); } }
    for j in 0..ys.len() as u32 - 1 { for i in 0..xs.len() as u32 - 1 { let k = j * xs.len() as u32 + i; let w = xs.len() as u32; idx.extend([k, k + 1, k + w, k + 1, k + w + 1, k + w]); } }
    let n = p.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, p).with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, c).with_inserted_indices(Indices::U32(idx))
}
/// Uzvun ucu, parçanın kendi ekseninde: bir sonraki eklem, yoksa en uzak şekil.
fn tip(b: &BodyInfo, i: usize) -> Option<Vec3> {
    let p = &b.parts[i];
    let q = Quat::from_xyzw(p.rest.quat[1], p.rest.quat[2], p.rest.quat[3], p.rest.quat[0]).inverse();
    let far = |a: &Vec3, b: &Vec3| a.length().total_cmp(&b.length());
    let kid = b.parts.iter().filter(|k| k.parent == Some(i) && k.side == p.side).map(|k| q * (Vec3::from(k.rest.pos) - Vec3::from(p.rest.pos))).max_by(far);
    kid.or_else(|| p.shapes.iter().map(|s| Vec3::from(s.1.pos)).max_by(far)).filter(|v| v.length() > 0.02)
}
/// İzlenen yaratığın ayağının altında ince bir halka: kalabalıkta gözden kaybolmasın.
fn ring(sim: Res<Sim>, ui: Res<Ui>, mut q: Query<(&mut Transform, &mut Visibility), With<Ring>>) {
    let on = sim.cur.as_ref().filter(|c| !ui.menu && c.mode == Mode::Watch && c.creatures.len() > 1);
    let at = on.and_then(|c| Some((sim.root(sim.shown(&ui)?)?, sim.bodies[c.body].parts[0].rest.pos[2])));
    for (mut t, mut v) in &mut q {
        match at {
            Some((r, h)) => { *t = Transform::from_translation(Vec3::new(r.x, 0.012, r.z)).with_scale(Vec3::splat(0.32 + 0.30 * h)); if *v != Visibility::Inherited { *v = Visibility::Inherited; } }
            None => if *v != Visibility::Hidden { *v = Visibility::Hidden },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bantlar_her_satiri_bir_kez_gosterir() {
        for b in evrim_core::body::all(false).iter().map(|b| &b.info) {
            let mut br = Brain::default();
            layout(&mut br, b);
            let n = b.inputs + b.neurons + b.contacts.len();
            let mut seen = vec![0; n];
            for x in &br.bands { for i in x.start..x.start + x.len { seen[i] += 1; } }
            assert!(seen.iter().enumerate().all(|(i, &k)| k == usize::from(i >= b.inputs)), "{}", b.key);
            assert!(br.bands.last().unwrap().y[1] < 1.0001 && br.bands.len() <= 9);
            // Motor öbeğinin her nöronu tam bir kası sürer; her kasın her yönünü bir öbek nöron çeker.
            let g = b.groups.iter().find(|g| g.title == "Motor").unwrap();
            assert_eq!(br.drives.iter().flatten().count(), g.len, "{}", b.key);
            assert!(br.drives.iter().enumerate().all(|(i, d)| d.is_some() == (i + b.inputs >= g.start && i + b.inputs < g.start + g.len)));
            for (j, x) in b.joints.iter().enumerate() { assert_eq!(br.drives.iter().flatten().filter(|d| d.0 == j).count(), b.pool * (1 + x.neurons.1.is_some() as usize), "{}", x.name); }
            // Her kas panelde bir kez görünür, orta hat kası sol sütuna düşmez.
            let mut j = vec![0; b.joints.len()];
            for s in &br.muscles { for r in &s.rows { for (k, side) in [(r.1, Side::Left), (r.2, Side::Right)] { if let Some(k) = k { j[k] += 1; assert_eq!(b.joints[k].side, if s.paired { side } else { Side::Middle }); } } } }
            assert!(j.iter().all(|&k| k == 1), "{}: {j:?}", b.key);
            assert!(br.muscles.len() <= 4 && HEAD_H * br.muscles.len() as f32 + row_h(&br.muscles) * br.muscles.iter().map(|s| s.rows.len()).sum::<usize>() as f32 <= MUSCLE_H + 0.1, "{}", b.key);
        }
    }
}
