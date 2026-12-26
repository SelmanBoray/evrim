//! Gövde: MJCF dosyasından model, kas/algı tablosu, beyin düzeni ve ekranın istediği tanım.
//! Gövdeye özel kod yoktur; adlandırma ve ayna kuralları bodies/ dosyalarının ortak sözleşmesidir
//! (`_sol`/`_sag` çiftleri, kas adı = eklem adı, orta eklemde x/z ekseni aynada işaret değiştirir).
use crate::brain::{Layout, Plan, RING, TICK_MS};
use crate::mj::{self, Data, Model};
use crate::rng::Rng;
use evrim_kontrat::{BodyInfo, Ground, Group, Joint, Part, Pose, Shape, Side, Skill};
use std::sync::Arc;

/// Denge algılarının kazancı.
const SENSE: f64 = 1.5;
/// Sıfır yakınındaki komutun payı: küçük komut ince, tam komut eklemin bütün açıklığı. Açıklığın kısa olduğu
/// yönde kazanç da küçüktür; iki yöne eşit radyan veren eşleme denendi, evrim yürüyüşü bulamadı.
const SOFT: f64 = 0.4;
pub const CTRL_DT: f64 = 1.0 / 60.0;
include!(concat!(env!("OUT_DIR"), "/bodies.rs"));
const STAND_IN: &str = include_str!("../tests/dort.xml");

/// (anahtar, başlık, ara nöron, sıçrayan mı, iki yanı aynı anda mı çalışır, boyu 1 m olsa adım devri Hz):
/// gövdeye özgü her şey bu tablodadır. Devir, sarkaç gibi 1/√boy ile ölçeklenir.
const TABLE: [(&str, &str, usize, bool, bool, f64); 5] = [
    ("insansi", "İnsansı", 12, false, false, 0.95), ("raptor", "Raptor", 12, false, false, 0.95), ("dortayakli", "Dört Ayaklı", 12, false, false, 0.95),
    ("kanguru", "Kanguru", 12, true, true, 1.4), ("tirtil", "Tırtıl", 12, false, true, 0.6),
];

pub struct Motor { pub name: String, pub qadr: usize, pub rest: f64, pub lo: f64, pub hi: f64, pub peak: [f64; 2], /** nöron(lar): ikincisi varsa karşı yöne çeker */ pub out: (usize, Option<usize>) }

pub struct Body {
    pub key: String, pub xml: String, pub model: Arc<Model>, pub info: BodyInfo, pub layout: Layout, pub ground: Ground,
    pub motors: Vec<Motor>, pub root: usize, pub hops: bool, /** iki yan aynı anda mı çalışır */ pub together: bool, /** doğal adım devri (Hz) */ pub pace_hz: f64,
    pub rest: Vec<f64>, pub height: f64, pub mass: f64, pub substeps: usize,
    /// Dokunma algıları: (sensör adresi, site, yan).
    pub touch: Vec<(usize, usize, Side)>,
    /// Dinlenirken yere basan uzuvlar.
    pub limbs: Vec<Limb>,
    /// Hiçbir ayağa kuvvet taşımayan kaslar (kollar, boyun): duruşları yürüyüşe yük olmasın diye izlenir.
    pub idle: Vec<usize>,
    /// Sarkan kolun ve aynı yandaki bacağın öne-arkaya kasları: (kol sol, kol sağ, bacak sol, bacak sağ).
    pub arms: Option<[usize; 4]>,
}
/// Bir ayak: dokunma algılarının dizinleri, eş ayak (orta hatta kendisi) ve yan.
pub struct Limb { pub touch: Vec<usize>, pub twin: usize, pub side: Side, /** uzvun gövdeye bağlandığı parça; ayağın kendisiyse None: uzuv katlanamaz */ pub hip: Option<usize> }
/// Gövdenin durum algıları; true: ayna yansımasında işaret değiştirir. Her biri + ve - iki kanaldır.
const TRUNK: [(&str, bool); 10] = [("öne eğim", false), ("yana eğim", true), ("yön", true), ("ileri hız", false), ("yan hız", true),
    ("dikey hız", false), ("yalpa hızı", true), ("yunus hızı", false), ("dönüş hızı", true), ("yükseklik", false)];

fn side(name: &str) -> Side { if name.ends_with("_sol") { Side::Left } else if name.ends_with("_sag") { Side::Right } else { Side::Middle } }
fn twin_name(n: &str) -> String {
    n.strip_suffix("_sol").map(|s| format!("{s}_sag")).or(n.strip_suffix("_sag").map(|s| format!("{s}_sol"))).unwrap_or(n.into())
}
fn v3(a: &[f64]) -> [f32; 3] { [a[0] as f32, a[1] as f32, a[2] as f32] }
fn v4(a: &[f64]) -> [f32; 4] { [a[0] as f32, a[1] as f32, a[2] as f32, a[3] as f32] }

/// Ebeveynin dünya pozu ve ona göre konum, dönüş -> dünya pozu.
fn chain(a: &Pose, p: [f32; 3], q: [f32; 4]) -> Pose {
    let ([w, x, y, z], [i, j, k]) = (a.quat, p);
    let t = [2.0 * (y * k - z * j), 2.0 * (z * i - x * k), 2.0 * (x * j - y * i)];
    let r = [i + w * t[0] + y * t[2] - z * t[1], j + w * t[1] + z * t[0] - x * t[2], k + w * t[2] + x * t[1] - y * t[0]];
    let [a0, a1, a2, a3] = q;
    Pose { pos: std::array::from_fn(|n| a.pos[n] + r[n]), quat: [w * a0 - x * a1 - y * a2 - z * a3, w * a1 + x * a0 + y * a3 - z * a2, w * a2 - x * a3 + y * a0 + z * a1, w * a3 + x * a2 - y * a1 + z * a0] }
}

/// Bozuk zemin: düz zeminin üstüne alçak kutular. Tohum aynıysa zemin aynıdır.
fn blocks(seed: u64) -> Vec<(Pose, [f32; 3])> {
    let mut r = Rng::of(seed, 77, 0);
    (0..90).map(|i| {
        let (h, a) = (r.range(0.004, 0.03), r.range(-0.5, 0.5));
        let pos = [1.0 + i as f32 * 0.2 + r.range(-0.1, 0.1) as f32, r.range(-1.6, 1.6) as f32, 0.0];
        (Pose { pos, quat: [(a / 2.0).cos() as f32, 0.0, 0.0, (a / 2.0).sin() as f32] }, [r.range(0.1, 0.35) as f32, r.range(0.2, 0.6) as f32, h as f32])
    }).collect()
}

/// Kullanılabilir gövdeler, tablo sırasıyla. Hiç dosya yoksa yer tutucu.
pub fn all(rough: bool) -> Vec<Body> {
    let mut v: Vec<Body> = TABLE.iter().filter_map(|t| {
        let xml = FILES.iter().find(|f| f.0 == t.0)?.1;
        Body::load(t.0, xml, rough).map_err(|e| eprintln!("{} gövdesi açılamadı: {e}", t.0)).ok()
    }).collect();
    if v.is_empty() { v.push(stand_in(rough)); }
    v
}
pub fn stand_in(rough: bool) -> Body { Body::load("dort", STAND_IN, rough).expect("yer tutucu gövde") }

/// Dokunma sitelerinin parçaları, dosyanın iç içe yapısından: (site, parça).
fn site_bodies(xml: &str) -> Vec<(String, String)> {
    let (mut stack, mut r) = (vec![], vec![]);
    let name = |t: &str| t.split_once(" name=\"").and_then(|x| x.1.split_once('"')).map(|x| x.0.to_string());
    for t in xml.split('<') {
        if t.starts_with("body ") { stack.push(name(t).unwrap_or_default()); }
        else if t.starts_with("/body>") { stack.pop(); }
        else if t.starts_with("site ") && let (Some(s), Some(b)) = (name(t), stack.last()) { r.push((s, String::clone(b))); }
    }
    r
}

impl Body {
    pub fn load(key: &str, xml: &str, rough: bool) -> Result<Body, String> {
        let ground = Ground { blocks: if rough { blocks(1) } else { vec![] }, ..Ground::default() };
        let extra: String = ground.blocks.iter().map(|(p, h)| format!(
            "<geom type=\"box\" pos=\"{} {} {}\" quat=\"{} {} {} {}\" size=\"{} {} {}\" contype=\"1\" conaffinity=\"0\"/>",
            p.pos[0], p.pos[1], p.pos[2], p.quat[0], p.quat[1], p.quat[2], p.quat[3], h[0], h[1], h[2])).collect();
        let full = xml.replacen("</worldbody>", &format!("{extra}</worldbody>"), 1);
        let mut m = Model::load(&[("govde.xml", &full)])?;
        // Adım, dosyanın istediğinden uzun olmaz: 5 ms'lik gövde 5,56 ms ile koşunca fizik patlayabiliyor.
        let substeps = ((CTRL_DT / m.timestep() - 1e-3).ceil() as usize).max(1);
        m.set_timestep(CTRL_DT / substeps as f64);
        let m = Arc::new(m);
        let (_, title, inter, hops, together, pace) = TABLE.into_iter().find(|t| t.0 == key).unwrap_or(("", key, 12, false, false, 0.95));
        let root_joint = (0..m.njnt).find(|j| m.jnt_type()[*j] == 0).ok_or("serbest eklem yok")?;
        let root = m.jnt_body()[root_joint] as usize;
        if m.jnt_qadr()[root_joint] != 0 || m.nkey == 0 { return Err("serbest eklem ilk değil ya da anahtar poz yok".into()); }
        let (rest, hold) = m.key(0);

        // kaslar ve motor nöronları
        let (mut motors, mut joints, mut twin_out) = (vec![], vec![], vec![]);
        let names: Vec<String> = (0..m.nu).map(|a| m.name(mj::OBJ_ACTUATOR, a).to_string()).collect();
        let mut signs = vec![];                                   // orta eklem aynada işaret değiştirir mi
        for a in 0..m.nu {
            let j = m.act_trnid()[a * 2] as usize;
            let flips = side(&names[a]) == Side::Middle && m.jnt_axis()[j * 3 + 1].abs() <= 0.5;
            let n = twin_out.len();
            twin_out.push(names.iter().position(|x| *x == twin_name(&names[a])).ok_or(format!("{} eşsiz", names[a]))?);   // önce kas dizini
            if flips { twin_out.push(usize::MAX); }
            signs.push(flips);
            let (lo, hi) = (m.act_ctrlrange()[a * 2], m.act_ctrlrange()[a * 2 + 1]);
            let peak = [m.act_forcerange()[a * 2], m.act_forcerange()[a * 2 + 1]];
            motors.push(Motor { name: names[a].clone(), qadr: m.jnt_qadr()[j] as usize, rest: hold[a].clamp(lo, hi), lo, hi, peak, out: (n, flips.then_some(n + 1)) });
            joints.push(Joint { title: m.text(&format!("eklem:{}", names[a])).unwrap_or(names[a].clone()), name: names[a].clone(), side: side(&names[a]),
                part: m.jnt_body()[j] as usize - 1, range: [lo as f32, hi as f32], torque: peak[0].abs().max(peak[1].abs()) as f32, neurons: (n, flips.then_some(n + 1)) });
        }
        for mo in &motors {                                       // kas dizininden nöron dizinine
            match mo.out { (n, None) => twin_out[n] = motors[twin_out[n]].out.0, (n, Some(k)) => { twin_out[n] = k; twin_out[k] = n; } }
        }

        // algılar: gövde, eklemler (ikişer kanal), dokunma
        let mut twin_in: Vec<usize> = vec![];
        for (_, flips) in TRUNK { let n = twin_in.len(); twin_in.extend(if flips { [n + 1, n] } else { [n, n + 1] }); }
        let base = twin_in.len();
        for (a, name) in names.iter().enumerate() {
            let t = base + 2 * names.iter().position(|x| *x == twin_name(name)).unwrap();
            twin_in.extend(if signs[a] { [t + 1, t] } else { [t, t + 1] });
        }
        let sensors: Vec<usize> = (0..m.nsensor).filter(|s| m.sensor_type()[*s] == 0).collect();
        let sname: Vec<String> = sensors.iter().map(|s| m.name(mj::OBJ_SENSOR, *s).to_string()).collect();
        let base = twin_in.len();
        for n in &sname { twin_in.push(base + sname.iter().position(|x| *x == twin_name(n)).ok_or(format!("{n} eşsiz"))?); }
        let touch = sensors.iter().zip(&sname).map(|(s, n)| (m.sensor_adr()[*s] as usize, m.sensor_obj()[*s] as usize, side(n))).collect();
        let paired = signs.len() * 2 + 2 * TRUNK.len();
        let plan = Plan { pool: 6, spread: 0.25, trace: 0.4, half_turn: !together, hz: Some(pace / rest[2].sqrt()), pairs: paired / 2 };
        let layout = Layout::with(&twin_in, &twin_out, inter, plan);

        for j in &mut joints { let first = |k| layout.n_hid() + k * plan.pool; j.neurons = (first(j.neurons.0), j.neurons.1.map(first)); }
        // sıfır açıda dünya pozları (ebeveyn dizini hep küçüktür)
        let mut rests: Vec<Pose> = vec![Pose { pos: [0.0; 3], quat: [1.0, 0.0, 0.0, 0.0] }];
        for b in 1..m.nbody { let p = chain(&rests[m.body_parent()[b] as usize], v3(&m.body_pos()[b * 3..]), v4(&m.body_quat()[b * 4..])); rests.push(p); }
        let parts = (1..m.nbody).map(|b| Part {
            name: m.name(mj::OBJ_BODY, b).into(), parent: (m.body_parent()[b] > 0).then(|| m.body_parent()[b] as usize - 1), side: side(m.name(mj::OBJ_BODY, b)),
            rest: rests[b], mass: m.body_mass()[b] as f32,
            shapes: (0..m.ngeom).filter(|g| m.geom_body()[*g] as usize == b).filter_map(|g| {
                let s = v3(&m.geom_size()[g * 3..]);
                let shape = match m.geom_type()[g] {
                    2 => Shape::Sphere { r: s[0] }, 3 => Shape::Capsule { r: s[0], half: s[1] }, 4 => Shape::Ellipsoid { radii: s },
                    5 => Shape::Cylinder { r: s[0], half: s[1] }, 6 => Shape::Box { half: s }, _ => return None,
                };
                Some((shape, Pose { pos: v3(&m.geom_pos()[g * 3..]), quat: v4(&m.geom_quat()[g * 4..]) }))
            }).collect(),
        }).collect();
        let (ni, group) = (layout.n_in, |t: &str, start, len| Group { title: t.into(), start, len });
        let info = BodyInfo {
            key: key.into(), title: m.text("govde:baslik").unwrap_or(title.into()), blurb: m.text("govde:tanitim").unwrap_or_default(), parts, joints,
            contacts: sname.iter().map(|n| m.text(&format!("temas:{n}")).unwrap_or(n.clone())).collect(),
            skills: vec![Skill { key: "yuru".into(), title: "Yürüme".into(), blurb: "İki yandaki ayaklarıyla adım adım ilerler; düşerek ya da uçarak alınan yol sayılmaz.".into(), unit: "m".into() }],
            inputs: ni, neurons: layout.neurons(), tick_ms: TICK_MS as f32, pool: plan.pool,
            groups: vec![group("Denge", 0, 20), group("Eklem", 20, 2 * m.nu), group("Dokunma", 20 + 2 * m.nu, sname.len()),
                group("Tempo", ni, 1), group("Halka", ni + 1, RING), group("Ara", ni + 1 + RING, layout.inter), group("Motor", ni + layout.n_hid(), layout.n_out * layout.plan.pool)],
        };
        let (rest, height, mass) = (rest.to_vec(), rest[2], m.body_mass().iter().sum::<f64>());
        // uzuvlar: dinlenirken yük taşıyan algılar, gövdeden ayrılan yanlı parçaya göre öbeklenir
        let mut d = Data::new(&m);
        d.qpos_mut().copy_from_slice(&rest);
        d.ctrl_mut().copy_from_slice(hold);
        for _ in 0..100 { d.step(); }
        let place = site_bodies(xml);
        let (parent, bname) = (|b: usize| m.body_parent()[b] as usize, |b: usize| m.name(mj::OBJ_BODY, b));
        let mut found: Vec<((usize, bool), Limb)> = vec![];
        let mut carries = vec![false; m.nbody];
        for (i, n) in sname.iter().enumerate() {
            let own = (1..m.nbody).find(|b| place.iter().any(|(s, p)| s == n && p == bname(*b))).ok_or(format!("{n} hangi parçada?"))?;
            let mut b = own;
            while side(bname(b)) != Side::Middle && side(bname(parent(b))) != Side::Middle { b = parent(b); }
            // parmak gibi, dinlenirken az basan parça da ayağın parçasıdır
            let near = d.site_xpos()[m.sensor_obj()[sensors[i]] as usize * 3 + 2] < 0.12 * height;
            if d.sensors()[m.sensor_adr()[sensors[i]] as usize] <= 0.0 && !near { continue; }
            let key = (b, side(n) == Side::Right);
            match found.iter_mut().find(|f| f.0 == key) { Some(f) => f.1.touch.push(i), None => found.push((key, Limb { touch: vec![i], twin: 0, side: side(n), hip: (b != own).then_some(b) })) }
            let mut b = own;
            while b > 0 { carries[b] = true; b = parent(b); }
        }
        let mut limbs: Vec<Limb> = found.into_iter().map(|f| f.1).collect();
        let twins: Vec<usize> = limbs.iter().map(|l| { let t = twin_name(&sname[l.touch[0]]); limbs.iter().position(|x| x.touch.iter().any(|i| sname[*i] == t)).unwrap() }).collect();
        for (l, t) in limbs.iter_mut().zip(twins) { l.twin = t; }
        let part = |a: usize| m.jnt_body()[m.act_trnid()[a * 2] as usize] as usize;
        let idle: Vec<usize> = (0..m.nu).filter(|a| !carries[part(*a)]).collect();
        let fore = |a: usize, s: Side| side(&names[a]) == s && m.jnt_axis()[m.act_trnid()[a * 2] as usize * 3 + 1].abs() > 0.5;
        let first = |s: Side, free: bool| (0..m.nu).find(|a| fore(*a, s) && idle.contains(a) == free);
        let arms = (|| if together { None } else { Some([first(Side::Left, true)?, first(Side::Right, true)?, first(Side::Left, false)?, first(Side::Right, false)?]) })();
        Ok(Body { together, pace_hz: pace / height.sqrt(), limbs, idle, arms, key: key.into(), xml: full, info, layout, ground, motors, root, hops, rest, height, mass, substeps, touch, model: m })
    }

    /// Algı şiddetleri, 0..1. Yalnız yaratığın kendi bedeninden ölçülebilenler; yön pusuladır.
    pub fn sense(&self, d: &Data, x: &mut Vec<f64>) {
        x.clear();
        let mut both = |v: f64| { x.push(v.max(0.0)); x.push((-v).max(0.0)); };
        let (q, v) = (d.qpos(), d.qvel());
        let f = frame(&q[3..7]);
        let (c, s) = (f.yaw.cos(), f.yaw.sin());
        let scale = (9.81 * self.height).sqrt();                  // hız ölçeği: sarkaç hızı
        for v in [f.pitch / 0.5, f.roll / 0.5, f.yaw / 0.6, (c * v[0] + s * v[1]) / scale, (c * v[1] - s * v[0]) / (0.4 * scale), v[2] / (0.5 * scale),
            v[3] / 4.0, v[4] / 4.0, v[5] / 4.0, (q[2] / self.height - 1.0) / 0.25] { both(SENSE * v); }
        for m in &self.motors { let a = q[m.qadr] - m.rest; both(a / if a > 0.0 { (m.hi - m.rest).max(0.2) } else { (m.rest - m.lo).max(0.2) }); }
        let weight = self.mass * 9.81;
        for t in &self.touch { x.push((d.sensors()[t.0] / weight).max(0.0).sqrt()); }
    }
    /// Beyin çıkışı -> kas hedefi. command: -1..1, 0 dinlenme duruşu.
    pub fn drive(&self, out: &[f64], ctrl: &mut [f64], command: &mut [f32]) {
        for (i, m) in self.motors.iter().enumerate() {
            let u = match m.out { (a, None) => out[a], (a, Some(b)) => 0.5 * (out[a] - out[b]) };
            command[i] = u as f32;
            let span = if u > 0.0 { m.hi - m.rest } else { m.rest - m.lo };
            ctrl[i] = m.rest + u * (SOFT + (1.0 - SOFT) * u.abs()) * span;
        }
    }
}

pub struct Frame { pub yaw: f64, /** + öne */ pub pitch: f64, /** + sağa (x ekseni çevresinde) */ pub roll: f64, /** gövdenin yukarı ekseni, dünyada */ pub up: [f64; 3] }
pub fn frame(q: &[f64]) -> Frame {
    let (w, x, y, z) = (q[0], q[1], q[2], q[3]);
    let up = [2.0 * (x * z + w * y), 2.0 * (y * z - w * x), 1.0 - 2.0 * (x * x + y * y)];
    let yaw = (2.0 * (x * y + w * z)).atan2(1.0 - 2.0 * (y * y + z * z));
    let (c, s) = (yaw.cos(), yaw.sin());
    Frame { yaw, pitch: (c * up[0] + s * up[1]).atan2(up[2]), roll: (s * up[0] - c * up[1]).atan2(up[2]), up }
}
