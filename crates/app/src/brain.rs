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

pub const COLS: usize = 640;
const HEAD: usize = 80;
// Tampon boyları sabittir: arayüz malzemesi, boyu değişen tamponun eskisine bağlı kalır.
const WORDS: usize = 16;
const CELLS: usize = 32 + WORDS * 32;
const CHART: usize = 420;
/// Öbek renkleri: duyu, halka, ara, motor, sonrası döner.
pub const GROUP_COL: [Color; 5] = [Color::srgb(0.56, 0.80, 0.75), Color::srgb(0.96, 0.74, 0.25), Color::srgb(0.95, 0.91, 0.82), Color::srgb(0.95, 0.45, 0.28), Color::srgb(0.70, 0.72, 0.95)];
fn lin(c: Color) -> Vec3 { let l = c.to_linear(); Vec3::new(l.red, l.green, l.blue) }

/// Şeritteki bir bant: ad, satır sayısı, üst ve alt (0..1).
#[derive(Clone, PartialEq)]
pub struct Band { pub title: String, pub start: usize, pub len: usize, pub y: [f32; 2], pub col: usize, pub bar: bool }
#[derive(Resource, Default)]
pub struct Brain {
    pub strip: Handle<ShaderBuffer>, pub chip: Handle<ShaderBuffer>, pub chart: Handle<ShaderBuffer>,
    pub key: Option<(u64, usize, usize, u64)>, pub bands: Vec<Band>, words: usize, head: usize, bits: Vec<u32>,
    /// Nöron ve giriş başına sönen parlama; eklem başına motor spike'ı.
    glow: Vec<f32>, joint: Vec<f32>, joint_count: Vec<u32>, last_tick: u64,
    /// Kas satırları: başlık, sol/orta eklem, sağ eklem.
    pub muscles: Vec<(String, Option<usize>, Option<usize>)>, pub layout_rev: u32, chart_rev: usize,
}
#[derive(Component)]
struct Spark(usize);
#[derive(Resource)]
struct SparkRes { mesh: Handle<Mesh>, mat: Handle<StandardMaterial> }

pub struct BrainPlugin;
impl Plugin for BrainPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "golge/serit.wesl");
        embedded_asset!(app, "golge/cip.wesl");
        embedded_asset!(app, "golge/grafik.wesl");
        app.add_plugins((UiMaterialPlugin::<StripMat>::default(), UiMaterialPlugin::<ChipMat>::default(), UiMaterialPlugin::<ChartMat>::default()))
            .add_systems(PreStartup, init).add_systems(Update, (feed, chart, sparks).chain().in_set(Step::Hud));
    }
}
fn init(mut commands: Commands, mut buffers: ResMut<Assets<ShaderBuffer>>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    commands.insert_resource(Brain { strip: buffers.add(ShaderBuffer::from(vec![0u32; HEAD + COLS * WORDS])), chip: buffers.add(ShaderBuffer::from(vec![[0f32; 4]; CELLS])), chart: buffers.add(ShaderBuffer::from(vec![[0f32; 4]; CHART])), ..default() });
    commands.insert_resource(SparkRes { mesh: meshes.add(Sphere::new(1.0).mesh().ico(2).unwrap()), mat: mats.add(StandardMaterial { base_color: Color::linear_rgba(3.2, 1.25, 0.25, 0.8), unlit: true, alpha_mode: AlphaMode::Add, depth_bias: 1.0e6, fog_enabled: false, ..default() }) });
}

/// Motor nöronu -> eklem. Sözleşme eşlemeyi yazmaz; motor öbeği eklemlere eşit bölünür.
pub fn motor_joint(b: &BodyInfo, neuron: usize) -> Option<usize> {
    let g = b.groups.iter().find(|g| g.title.to_lowercase().starts_with("motor"))?;
    let base = if g.start >= b.inputs { g.start - b.inputs } else { g.start };
    (neuron >= base && neuron < base + g.len && !b.joints.is_empty()).then(|| ((neuron - base) * b.joints.len() / g.len).min(b.joints.len() - 1))
}

fn layout(br: &mut Brain, b: &BodyInfo) {
    let nc = b.contacts.len();
    br.words = (b.inputs + b.neurons + nc).div_ceil(32);
    if br.words > WORDS { warn!("{}: {} satır şeride sığmıyor, sondakiler çizilmez", b.key, b.inputs + b.neurons + nc); br.words = WORDS; }
    br.bits = vec![0; COLS * br.words];
    br.head = 0;
    br.glow = vec![0.0; b.inputs + b.neurons];
    br.joint = vec![0.0; b.joints.len()];
    br.joint_count = vec![0; b.joints.len()];
    // Bantlar: girişler, öbekler, temaslar. Yükseklik satır sayısının kareköküne yakın dağılır.
    let mut v: Vec<(String, usize, usize, usize, bool)> = vec![];
    let has_in = b.groups.iter().any(|g| g.start == 0 && g.len <= b.inputs);
    if !has_in { v.push(("duyu".into(), 0, b.inputs, 0, false)); }
    for (i, g) in b.groups.iter().enumerate() { let col = if g.start < b.inputs { 0 } else { let k = i + usize::from(!has_in); 1 + (k.max(1) - 1) % 4 }; v.push((g.title.clone(), g.start, g.len, col, false)); }
    if nc > 0 { v.push(("temas".into(), b.inputs + b.neurons, nc, 2, true)); }
    let w: Vec<f32> = v.iter().map(|x| if x.4 { x.2 as f32 * 1.5 + 2.0 } else { (x.2 as f32).powf(0.72).max(3.2) }).collect();
    let sum: f32 = w.iter().sum();
    let gap = 0.022;
    let k = (1.0 - gap * (v.len() - 1) as f32) / sum;
    let mut y = 0.0;
    br.bands = v.into_iter().zip(w).map(|(x, w)| { let y0 = y; y += w * k + gap; Band { title: x.0, start: x.1, len: x.2, col: x.3, bar: x.4, y: [y0, y0 + w * k] } }).collect();
    // Kaslar: sağ ve sol aynı satırda.
    br.muscles.clear();
    let stem = |n: &str| n.trim_end_matches("_sol").trim_end_matches("_sag").to_string();
    let mut seen: Vec<String> = vec![];
    for (i, j) in b.joints.iter().enumerate() {
        let s = stem(&j.name);
        match (j.side, seen.iter().position(|x| *x == s)) {
            (Side::Right, Some(k)) => br.muscles[k].2 = Some(i),
            (_, Some(k)) => br.muscles[k].1 = Some(i),
            (side, None) => { seen.push(s); let t = j.title.trim_start_matches("Sol ").trim_start_matches("Sağ "); let mut c = t.chars(); let t = c.next().map_or(String::new(), |f| lower_tr(f) + c.as_str()); br.muscles.push(if side == Side::Right { (t, None, Some(i)) } else { (t, Some(i), None) }); }
        }
    }
    br.layout_rev += 1;
}
fn lower_tr(c: char) -> String { match c { 'I' => "ı".into(), 'İ' => "i".into(), c => c.to_lowercase().collect() } }

/// Çipin hücre düzeni: solda duyu, ortada öbekler, altta kaslar ayrı panelde.
fn chip_cells(br: &Brain, b: &BodyInfo) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0; 4]; 32];
    let mut g: Vec<([f32; 4], [f32; 4], [f32; 4])> = vec![];
    let col = |i: usize| { let c = lin(GROUP_COL[i]); [c.x, c.y, c.z, 0.0] };
    let aspect = 392.0 / 172.0;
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
    let decay = (-time.delta_secs() * 20.0).exp();
    for g in br.glow.iter_mut().chain(&mut br.joint) { *g *= decay; }
    let n = b.inputs + b.neurons;
    if sim.fresh {
        for (k, t) in fo.ticks.iter().enumerate() {
            let tick = fo.first_tick + k as u64;
            if tick < br.last_tick && br.last_tick - tick < 4000 && k == 0 && tick + (fo.ticks.len() as u64) <= br.last_tick { break; }
            let slot = br.head * br.words;
            br.bits[slot..slot + br.words].fill(0);
            for (i, _) in t.iter().take(n.min(br.words * 32)).enumerate().filter(|x| *x.1 != 0) {
                br.bits[slot + (i >> 5)] |= 1 << (i & 31);
                br.glow[i] = 1.0;
                if i >= b.inputs && let Some(j) = motor_joint(b, i - b.inputs) { br.joint[j] = 1.0; }
            }
            for (c, _) in fo.contacts.iter().enumerate().filter(|x| *x.1) { let i = n + c; if c < b.contacts.len() && i < br.words * 32 { br.bits[slot + (i >> 5)] |= 1 << (i & 31); } }
            br.head = (br.head + 1) % COLS;
            br.last_tick = tick + 1;
        }
    }
    if !ui.panels || ui.menu { return; }
    if let Some(mut buf) = buffers.get_mut(&br.strip) {
        let mut h = vec![0u32; HEAD];
        (h[0], h[1], h[2], h[3]) = (COLS as u32, br.words as u32, br.head as u32, br.bands.len().min(9) as u32);
        for (i, x) in br.bands.iter().take(9).enumerate() {
            let c = lin(GROUP_COL[x.col]);
            h[8 + i * 8..16 + i * 8].copy_from_slice(&[x.start as u32, x.len as u32, x.y[0].to_bits(), x.y[1].to_bits(), c.x.to_bits(), c.y.to_bits(), c.z.to_bits(), x.bar as u32]);
        }
        buf.clear();
        buf.extend_from_slice(&h);
        buf.extend_from_slice(&br.bits);
        buf.extend_from_slice(&vec![0u32; COLS * (WORDS - br.words)]);
    }
    let mut cells = chip_cells(br, b);
    cells.extend((0..n).map(|i| [if i < b.inputs { 0.0 } else { fo.membrane.get(i - b.inputs).copied().unwrap_or(0.0).clamp(0.0, 1.0) }, br.glow[i], 0.0, 0.0]));
    cells.resize(CELLS, [0.0; 4]);
    if let Some(mut buf) = buffers.get_mut(&br.chip) { buf.clear(); buf.extend_from_slice(&cells); }
}

pub const MUSCLES: usize = 32 + 160;
/// Kas paneli için ayrı malzeme verisi.
pub fn muscle_cells(br: &Brain, f: &Focus) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0; 4]; 32];
    let m = br.muscles.len().max(1) as f32;
    out[0][0] = 2.0;
    let c = lin(GROUP_COL[3]);
    for (s, x) in [0.0, 0.70].into_iter().enumerate() { out[1 + s * 3] = [x, 0.0, 0.30, 1.0]; out[2 + s * 3] = [1.0, m, s as f32 * m, m]; out[3 + s * 3] = [c.x, c.y, c.z, 1.0]; }
    for side in 0..2 { for r in &br.muscles { let j = if side == 0 { r.1 } else { r.2 }; out.push(j.map_or([0.0; 4], |j| [f.command.get(j).copied().unwrap_or(0.0), f.effort.get(j).copied().unwrap_or(0.0), 0.0, 1.0])); } }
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
    v.extend(s.chunks(k).map(|c| [c.iter().fold(0.0f32, |a, x| a.max(x.best)), c.iter().map(|x| x.mean).sum::<f32>() / c.len() as f32, 0.0, 0.0]));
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

/// Motor nöronu attığında ait olduğu eklem parlar.
fn sparks(mut commands: Commands, br: Res<Brain>, sim: Res<Sim>, ui: Res<Ui>, res: Res<SparkRes>, mut q: Query<(&Spark, &mut Transform, &mut Visibility)>, cam: Query<&GlobalTransform, With<Camera3d>>) {
    let have = q.iter().count();
    for i in have..br.joint.len() { commands.spawn((Spark(i), Mesh3d(res.mesh.clone()), MeshMaterial3d(res.mat.clone()), Transform::default(), Visibility::Hidden, NotShadowCaster, NotShadowReceiver)); }
    let eye = cam.iter().next().map_or(Vec3::ZERO, |c| c.translation());
    let on = sim.cur.as_ref().filter(|c| !ui.menu && c.focus.is_some() && !c.poses.is_empty());
    for (s, mut t, mut v) in &mut q {
        let g = br.joint.get(s.0).copied().unwrap_or(0.0);
        let Some((c, fo)) = on.and_then(|c| Some((c, c.focus.as_ref()?))).filter(|_| g > 0.04) else { if *v != Visibility::Hidden { *v = Visibility::Hidden; } continue };
        let b = &sim.bodies[c.body];
        let Some(j) = b.joints.get(s.0) else { continue };
        let Some(p) = sim.poses.get(fo.creature * b.parts.len() + j.part) else { continue };
        t.translation = sim_to_bevy(p.0);
        t.scale = Vec3::splat((0.006 + 0.017 * g) * (eye.distance(t.translation) / 5.0).clamp(0.5, 2.2));
        if *v != Visibility::Inherited { *v = Visibility::Inherited; }
    }
}

#[cfg(all(test, feature = "demo"))]
mod tests {
    use super::*;
    #[test]
    fn bantlar_her_satiri_bir_kez_gosterir() {
        for b in crate::demo::Demo::new().bodies().iter() {
            let mut br = Brain::default();
            layout(&mut br, b);
            let n = b.inputs + b.neurons + b.contacts.len();
            let mut seen = vec![0; n];
            for x in &br.bands { for i in x.start..x.start + x.len { seen[i] += 1; } }
            assert!(seen.iter().all(|&k| k == 1), "{}", b.key);
            assert!(br.bands.last().unwrap().y[1] < 1.0001 && br.bands.len() <= 9);
            // Her eklemin en az bir motor nöronu var, eşleme sınır dışına çıkmaz.
            let mut j = vec![0; b.joints.len()];
            for i in 0..b.neurons { if let Some(k) = motor_joint(b, i) { j[k] += 1; } }
            assert!(j.iter().all(|&k| k > 0));
        }
    }
}
