//! SAHTE MOTOR (yalnız `demo` özelliğiyle derlenir). Fizik ve beyin YOKTUR: hareket sinüs,
//! spike'lar rastgeledir. Ekranı geliştirmek ve kare süresi ölçmek içindir; hiçbir sayı sonuç değildir.
use bevy::math::{Quat, Vec3};
use evrim_kontrat::*;
use std::{f32::consts::{PI, TAU}, sync::Arc, time::Instant};

const N: usize = 96;
const TICK: f32 = 0.002;

/// Parçanın sahte hareketi: açı = sabit + genlik * sin(faz + kayma); `bend` ise yalnız tek yöne bükülür.
#[derive(Clone, Copy)]
struct Swing { axis: Vec3, bias: f32, amp: f32, phase: f32, bend: bool }

struct Plan { info: BodyInfo, off: Vec<Vec3>, rel: Vec<Quat>, swing: Vec<Vec<Swing>>, freq: f32, speed: f32, points: Vec<(usize, Vec3, f32)> }

struct Builder { parts: Vec<Part>, off: Vec<Vec3>, rel: Vec<Quat>, swing: Vec<Vec<Swing>>, joints: Vec<Joint> }

fn pose(p: Vec3, q: Quat) -> Pose { Pose { pos: p.into(), quat: [q.w, q.x, q.y, q.z] } }
/// a'dan b'ye kapsül.
fn cap(a: [f32; 3], b: [f32; 3], r: f32) -> (Shape, Pose) {
    let (a, b) = (Vec3::from(a), Vec3::from(b));
    let d = b - a;
    (Shape::Capsule { r, half: d.length() * 0.5 }, pose((a + b) * 0.5, Quat::from_rotation_arc(Vec3::Z, d.normalize_or(Vec3::Z))))
}
fn boxy(c: [f32; 3], half: [f32; 3]) -> (Shape, Pose) { (Shape::Box { half }, pose(c.into(), Quat::IDENTITY)) }
fn ball(c: [f32; 3], r: f32) -> (Shape, Pose) { (Shape::Sphere { r }, pose(c.into(), Quat::IDENTITY)) }

impl Builder {
    fn new() -> Self { Self { parts: vec![], off: vec![], rel: vec![], swing: vec![], joints: vec![] } }
    fn world(&self, i: usize) -> Vec3 { Vec3::from(self.parts[i].rest.pos) }
    #[allow(clippy::too_many_arguments)]
    fn part(&mut self, name: &str, title: &str, parent: Option<usize>, side: Side, off: [f32; 3], shapes: Vec<(Shape, Pose)>, sw: (f32, f32, f32, bool)) -> usize {
        let w = parent.map_or(Vec3::ZERO, |p| self.world(p)) + Vec3::from(off);
        let i = self.parts.len();
        self.parts.push(Part { name: name.into(), parent, side, rest: pose(w, Quat::IDENTITY), mass: 1.0, shapes });
        self.off.push(off.into());
        self.rel.push(Quat::IDENTITY);
        self.swing.push(vec![Swing { axis: Vec3::Y, bias: sw.0, amp: sw.1, phase: sw.2, bend: sw.3 }]);
        if parent.is_some() && !title.is_empty() {
            self.joints.push(Joint { name: name.into(), title: title.into(), side, part: i, range: [-1.5, 1.5], torque: 60.0, neurons: (0, None) });
        }
        i
    }
    /// Sağ ve sol çift; y işareti ve faz ters.
    #[allow(clippy::too_many_arguments)]
    fn pair(&mut self, name: &str, title: &str, parent: [usize; 2], off: [f32; 3], shapes: Vec<(Shape, Pose)>, sw: (f32, f32, f32, bool)) -> [usize; 2] {
        let l = self.part(&format!("{name}_sol"), title, Some(parent[0]), Side::Left, off, shapes.clone(), sw);
        let mir = shapes.into_iter().map(|(s, mut p)| { p.pos[1] = -p.pos[1]; p.quat[1] = -p.quat[1]; p.quat[3] = -p.quat[3]; (s, p) }).collect();
        let r = self.part(&format!("{name}_sag"), title, Some(parent[1]), Side::Right, [off[0], -off[1], off[2]], mir, (sw.0, sw.1, sw.2 + PI, sw.3));
        [l, r]
    }
    fn finish(mut self, key: &str, title: &str, blurb: &str, contacts: &[&str], freq: f32, speed: f32) -> Plan {
        let j = self.joints.len();
        for (i, x) in self.joints.iter_mut().enumerate() { x.neurons = (48 + i * 2, Some(49 + i * 2)); }
        let inputs = j * 4 + 6 + contacts.len();
        let groups = [("halka", 16), ("ara", 32), ("motor", j * 2)];
        let mut start = inputs;
        let groups: Vec<Group> = groups.iter().map(|&(t, len)| { let g = Group { title: t.into(), start, len }; start += len; g }).collect();
        let mut points = vec![];
        for (i, p) in self.parts.iter().enumerate() {
            for (s, q) in &p.shapes {
                let (c, rot) = (Vec3::from(q.pos), Quat::from_xyzw(q.quat[1], q.quat[2], q.quat[3], q.quat[0]));
                match *s {
                    Shape::Capsule { r, half } | Shape::Cylinder { r, half } => for k in [-1.0, 1.0] { points.push((i, c + rot * Vec3::Z * half * k, r)) },
                    Shape::Sphere { r } => points.push((i, c, r)),
                    Shape::Ellipsoid { radii } => points.push((i, c, radii[2])),
                    Shape::Box { half } => for x in [-1.0, 1.0] { for z in [-1.0, 1.0] { points.push((i, c + rot * Vec3::new(half[0] * x, 0.0, half[2] * z), 0.0)) } },
                }
            }
        }
        let skill = |k: &str, t: &str, b: &str, u: &str| Skill { key: k.into(), title: t.into(), blurb: b.into(), unit: u.into() };
        let info = BodyInfo {
            key: key.into(), title: title.into(), blurb: blurb.into(), parts: self.parts, joints: self.joints,
            contacts: contacts.iter().map(|s| s.to_string()).collect(),
            skills: vec![skill("yuru", "Yürüme", "Belirlenen sürede en uzağa git.", "m")],
            inputs, neurons: start - inputs, groups, tick_ms: TICK * 1000.0, pool: 1,
        };
        Plan { info, off: self.off, rel: self.rel, swing: self.swing, freq, speed, points }
    }
}

fn human() -> Plan {
    let mut b = Builder::new();
    let pel = b.part("legen", "", None, Side::Middle, [0.0, 0.0, 0.94], vec![cap([0.0, -0.07, 0.0], [0.0, 0.07, 0.0], 0.095)], (0.0, 0.0, 0.0, false));
    let tor = b.part("govde", "bel", Some(pel), Side::Middle, [0.0, 0.0, 0.11], vec![cap([0.0, 0.0, 0.05], [0.0, 0.0, 0.16], 0.115), cap([0.0, -0.09, 0.28], [0.0, 0.09, 0.28], 0.1)], (0.06, 0.04, 0.0, false));
    b.part("bas", "boyun", Some(tor), Side::Middle, [0.0, 0.0, 0.43], vec![cap([0.0, 0.0, 0.0], [0.0, 0.0, 0.06], 0.05), ball([0.015, 0.0, 0.17], 0.105)], (-0.04, 0.03, 1.0, false));
    let ua = b.pair("kol", "omuz", [tor, tor], [0.0, 0.2, 0.32], vec![cap([0.0, 0.0, 0.0], [0.0, 0.02, -0.26], 0.043)], (0.0, 0.5, PI, false));
    let fa = b.pair("on_kol", "dirsek", ua, [0.0, 0.02, -0.28], vec![cap([0.0, 0.0, 0.0], [0.0, 0.0, -0.22], 0.035)], (-0.7, 0.25, PI, false));
    b.pair("el", "", fa, [0.0, 0.0, -0.25], vec![ball([0.0, 0.0, -0.06], 0.042)], (0.0, 0.0, 0.0, false));
    let th = b.pair("uyluk", "kalça", [pel, pel], [0.0, 0.09, -0.03], vec![cap([0.0, 0.0, 0.0], [0.0, 0.0, -0.38], 0.066)], (-0.1, 0.5, 0.0, false));
    let sh = b.pair("baldir", "diz", th, [0.0, 0.0, -0.42], vec![cap([0.0, 0.0, 0.0], [0.0, 0.0, -0.36], 0.048)], (0.12, 0.9, -1.3, true));
    b.pair("ayak", "bilek", sh, [0.0, 0.0, -0.41], vec![boxy([0.055, 0.0, -0.035], [0.125, 0.045, 0.03])], (0.0, 0.2, -0.5, false));
    b.finish("insansi", "İnsan", "İki bacak, yüksek ağırlık merkezi: en zor denge.", &["sol ayak", "sağ ayak"], 0.9, 1.25)
}
fn raptor() -> Plan {
    let mut b = Builder::new();
    let pel = b.part("legen", "", None, Side::Middle, [0.0, 0.0, 0.92], vec![cap([-0.12, 0.0, 0.0], [0.16, 0.0, 0.03], 0.13)], (0.0, 0.0, 0.0, false));
    let ch = b.part("govde", "bel", Some(pel), Side::Middle, [0.2, 0.0, 0.03], vec![cap([0.02, 0.0, 0.0], [0.24, 0.0, 0.06], 0.12)], (0.0, 0.05, 0.0, false));
    let nk = b.part("boyun", "boyun", Some(ch), Side::Middle, [0.3, 0.0, 0.1], vec![cap([0.0, 0.0, 0.0], [0.13, 0.0, 0.24], 0.06)], (0.0, 0.08, 0.5, false));
    b.part("bas", "baş", Some(nk), Side::Middle, [0.15, 0.0, 0.28], vec![cap([0.0, 0.0, 0.02], [0.22, 0.0, -0.01], 0.062)], (0.0, 0.08, 3.6, false));
    let t1 = b.part("kuyruk1", "kuyruk", Some(pel), Side::Middle, [-0.2, 0.0, 0.02], vec![cap([0.0, 0.0, 0.0], [-0.34, 0.0, 0.02], 0.075)], (0.05, 0.08, 1.0, false));
    b.part("kuyruk2", "kuyruk ucu", Some(t1), Side::Middle, [-0.38, 0.0, 0.02], vec![cap([0.0, 0.0, 0.0], [-0.42, 0.0, 0.03], 0.04)], (0.05, 0.12, 0.2, false));
    b.pair("kol", "", [ch, ch], [0.22, 0.09, -0.03], vec![cap([0.0, 0.0, 0.0], [0.08, 0.0, -0.13], 0.024)], (0.2, 0.1, 0.0, false));
    let th = b.pair("uyluk", "kalça", [pel, pel], [0.02, 0.11, -0.02], vec![cap([0.0, 0.0, 0.0], [0.14, 0.0, -0.3], 0.08)], (0.0, 0.5, 0.0, false));
    let sh = b.pair("baldir", "diz", th, [0.15, 0.0, -0.32], vec![cap([0.0, 0.0, 0.0], [-0.26, 0.0, -0.26], 0.05)], (0.0, 0.5, -1.4, true));
    let me = b.pair("tarak", "bilek", sh, [-0.27, 0.0, -0.27], vec![cap([0.0, 0.0, 0.0], [0.11, 0.0, -0.2], 0.034)], (0.0, 0.35, 1.0, false));
    b.pair("ayak", "parmak", me, [0.12, 0.0, -0.22], vec![boxy([0.06, 0.0, -0.015], [0.1, 0.055, 0.025])], (0.0, 0.25, -0.5, false));
    b.finish("raptor", "Raptor", "Uzun kuyruk karşı ağırlık; kuş gibi bükülen bacak.", &["sol pençe", "sağ pençe"], 1.3, 2.4)
}
fn quad() -> Plan {
    let mut b = Builder::new();
    let hip = b.part("legen", "", None, Side::Middle, [0.0, 0.0, 0.62], vec![cap([-0.08, 0.0, 0.0], [0.14, 0.0, 0.0], 0.115)], (0.0, 0.0, 0.0, false));
    let ch = b.part("gogus", "bel", Some(hip), Side::Middle, [0.22, 0.0, 0.0], vec![cap([0.02, 0.0, 0.0], [0.34, 0.0, 0.01], 0.13)], (0.0, 0.08, 0.0, false));
    let nk = b.part("boyun", "boyun", Some(ch), Side::Middle, [0.42, 0.0, 0.07], vec![cap([0.0, 0.0, 0.0], [0.13, 0.0, 0.14], 0.07)], (0.0, 0.08, 1.0, false));
    b.part("bas", "", Some(nk), Side::Middle, [0.16, 0.0, 0.18], vec![ball([0.02, 0.0, 0.02], 0.085), cap([0.05, 0.0, 0.0], [0.17, 0.0, -0.03], 0.045)], (0.0, 0.05, 4.0, false));
    b.part("kuyruk", "kuyruk", Some(hip), Side::Middle, [-0.17, 0.0, 0.05], vec![cap([0.0, 0.0, 0.0], [-0.28, 0.0, 0.08], 0.03)], (0.0, 0.25, 0.0, false));
    for (n, t, p, x, ph) in [("on", "ön", ch, 0.28, 0.0), ("arka", "arka", hip, -0.06, 2.6)] {
        let up = b.pair(&format!("{n}_ust"), &format!("{t} kalça"), [p, p], [x, 0.1, -0.04], vec![cap([0.0, 0.0, 0.0], [if x > 0.0 { -0.04 } else { 0.05 }, 0.0, -0.24], 0.055)], (0.0, 0.5, ph, false));
        let lo = b.pair(&format!("{n}_alt"), &format!("{t} diz"), up, [if x > 0.0 { -0.04 } else { 0.05 }, 0.0, -0.26], vec![cap([0.0, 0.0, 0.0], [if x > 0.0 { 0.03 } else { -0.07 }, 0.0, -0.23], 0.036)], (0.0, 0.6, ph - 1.4, true));
        b.pair(&format!("{n}_pati"), "", lo, [if x > 0.0 { 0.03 } else { -0.07 }, 0.0, -0.25], vec![cap([0.0, 0.0, -0.01], [0.05, 0.0, -0.015], 0.036)], (0.0, 0.2, ph, false));
    }
    b.finish("dortayakli", "Dört Ayaklı", "Alçak gövde, dört destek: hızın bedeni.", &["ön sol", "ön sağ", "arka sol", "arka sağ"], 1.6, 2.9)
}
fn kangaroo() -> Plan {
    let mut b = Builder::new();
    let pel = b.part("legen", "", None, Side::Middle, [0.0, 0.0, 0.72], vec![cap([-0.05, 0.0, 0.0], [0.08, 0.0, 0.1], 0.15)], (0.0, 0.0, 0.0, false));
    let ch = b.part("govde", "bel", Some(pel), Side::Middle, [0.12, 0.0, 0.17], vec![cap([0.0, 0.0, 0.0], [0.14, 0.0, 0.22], 0.115)], (0.0, 0.12, 0.0, false));
    let nk = b.part("boyun", "", Some(ch), Side::Middle, [0.17, 0.0, 0.3], vec![cap([0.0, 0.0, 0.0], [0.05, 0.0, 0.13], 0.055)], (0.0, 0.0, 0.0, false));
    b.part("bas", "boyun", Some(nk), Side::Middle, [0.06, 0.0, 0.17], vec![ball([0.02, 0.0, 0.02], 0.075), cap([0.05, 0.0, 0.0], [0.15, 0.0, -0.03], 0.042)], (0.0, 0.1, 2.0, false));
    let t1 = b.part("kuyruk1", "kuyruk", Some(pel), Side::Middle, [-0.14, 0.0, -0.06], vec![cap([0.0, 0.0, 0.0], [-0.32, 0.0, -0.18], 0.08)], (0.0, 0.25, 0.5, false));
    b.part("kuyruk2", "kuyruk ucu", Some(t1), Side::Middle, [-0.35, 0.0, -0.2], vec![cap([0.0, 0.0, 0.0], [-0.42, 0.0, -0.12], 0.05)], (-0.1, 0.3, 0.0, false));
    b.pair("kol", "", [ch, ch], [0.14, 0.11, 0.2], vec![cap([0.0, 0.0, 0.0], [0.1, 0.01, -0.17], 0.028)], (0.0, 0.1, 0.0, false));
    let n = b.parts.len();
    let th = b.pair("uyluk", "kalça", [pel, pel], [0.0, 0.12, 0.0], vec![cap([0.0, 0.0, 0.0], [0.22, 0.0, -0.22], 0.095)], (0.0, 0.5, 0.0, false));
    let sh = b.pair("baldir", "diz", th, [0.24, 0.0, -0.24], vec![cap([0.0, 0.0, 0.0], [-0.32, 0.0, -0.22], 0.048)], (0.0, 0.6, -1.0, true));
    b.pair("ayak", "bilek", sh, [-0.34, 0.0, -0.24], vec![boxy([0.13, 0.0, 0.0], [0.19, 0.04, 0.026])], (0.0, 0.5, 1.0, false));
    // İki bacak aynı anda iter.
    for i in n..b.swing.len() { if b.parts[i].side == Side::Right { b.swing[i][0].phase -= PI; } }
    b.finish("kanguru", "Kanguru", "Yaylı arka bacaklar ve destek kuyruğu: sıçrayan yük.", &["sol ayak", "sağ ayak", "kuyruk"], 1.5, 3.1)
}
fn caterpillar() -> Plan {
    let mut b = Builder::new();
    let mut prev = b.part("halka0", "", None, Side::Middle, [0.0, 0.0, 0.12], vec![ball([0.0, 0.0, 0.0], 0.115)], (0.0, 0.0, 0.0, false));
    for i in 1..7 {
        prev = b.part(&format!("halka{i}"), &format!("{i}. halka"), Some(prev), Side::Middle, [0.19, 0.0, 0.0], vec![ball([0.0, 0.0, 0.0], 0.115 + 0.012 * (i as f32 * 0.52).sin())], (0.0, 0.42, i as f32 * 1.6, false));
    }
    b.part("bas", "baş", Some(prev), Side::Middle, [0.19, 0.0, 0.015], vec![ball([0.0, 0.0, 0.0], 0.115)], (0.0, 0.2, 9.0, false));
    b.finish("tirtil", "Tırtıl", "Bacak yok: dalga dalga bükülen halkalar.", &["kuyruk", "orta", "baş"], 0.8, 0.55)
}

/// MJCF'den biçim okuyucu: yalnız cisim, geom ve menteşe; fizik yok.
fn mjcf(dir: &str, key: &str, freq: f32, speed: f32) -> Option<Plan> {
    let text = std::fs::read_to_string(format!("{dir}/{key}.xml")).ok()?;
    let doc = roxmltree::Document::parse(&text).map_err(|e| bevy::log::error!("{key}: {e}")).ok()?;
    let nums = |n: roxmltree::Node, a: &str| -> Option<Vec<f32>> { n.attribute(a).map(|s| s.split_whitespace().filter_map(|x| x.parse().ok()).collect()) };
    let v3 = |v: Option<Vec<f32>>| v.filter(|v| v.len() == 3).map_or(Vec3::ZERO, |v| Vec3::new(v[0], v[1], v[2]));
    let rot = |n: roxmltree::Node| nums(n, "quat").map(|q| Quat::from_xyzw(q[1], q[2], q[3], q[0]).normalize()).or_else(|| nums(n, "euler").map(|e| Quat::from_euler(bevy::math::EulerRot::XYZ, e[0], e[1], e[2]))).unwrap_or(Quat::IDENTITY);
    let title = |k: &str| doc.descendants().find(|n| n.has_tag_name("text") && n.attribute("name") == Some(k)).and_then(|n| n.attribute("data")).unwrap_or(k).to_string();
    let mut b = Builder::new();
    let mut world: Vec<(Vec3, Quat)> = vec![];
    let mut stack: Vec<(roxmltree::Node, Option<usize>)> = doc.descendants().find(|n| n.has_tag_name("worldbody"))?.children().filter(|n| n.has_tag_name("body")).map(|n| (n, None)).collect();
    while let Some((n, parent)) = stack.pop() {
        let i = b.parts.len();
        let name = n.attribute("name").unwrap_or("parca").to_string();
        let side = if name.ends_with("_sol") { Side::Left } else if name.ends_with("_sag") { Side::Right } else { Side::Middle };
        let (off, rel) = (v3(nums(n, "pos")), rot(n));
        let w = parent.map_or((off, rel), |p: usize| (world[p].0 + world[p].1 * off, world[p].1 * rel));
        world.push(w);
        let shapes = n.children().filter(|c| c.has_tag_name("geom")).filter_map(|g| {
            let size = nums(g, "size")?;
            if let Some(f) = nums(g, "fromto").filter(|f| f.len() == 6) { return Some(cap([f[0], f[1], f[2]], [f[3], f[4], f[5]], size[0])); }
            let p = pose(v3(nums(g, "pos")), rot(g));
            Some((match g.attribute("type").unwrap_or("sphere") {
                "capsule" => Shape::Capsule { r: size[0], half: size[1] }, "cylinder" => Shape::Cylinder { r: size[0], half: size[1] },
                "ellipsoid" => Shape::Ellipsoid { radii: [size[0], size[1], size[2]] }, "box" => Shape::Box { half: [size[0], size[1], size[2]] }, _ => Shape::Sphere { r: size[0] },
            }, p))
        }).collect();
        let flip = if side == Side::Right { PI } else { 0.0 };
        let swing = n.children().filter(|c| c.has_tag_name("joint")).map(|j| {
            let jn = j.attribute("name").unwrap_or("");
            let r = nums(j, "range").unwrap_or(vec![-0.5, 0.5]);
            let stem = jn.trim_end_matches("_sol").trim_end_matches("_sag");
            let (bias, amp, phase, bend) = match stem {
                "kalca_one" => (0.12, 0.48, PI, false), "diz" => (0.12, 0.95, 1.6, true), "bilek_one" => (0.0, 0.22, 2.4, false), "omuz_one" => (0.0, 0.45, 0.0, false), "dirsek" => (0.75, 0.25, 0.0, false),
                "omuz_yana" => (0.10, 0.0, 0.0, false), "bel_donme" => (0.0, 0.10, 0.0, false), "bel_one" => (0.05, 0.02, 0.0, false), "parmak" => (0.0, 0.2, 1.2, true),
                _ => (0.0, 0.10 * (r[1] - r[0]), i as f32 * 1.3, false),
            };
            if doc.descendants().any(|a| a.attribute("joint") == Some(jn) && a.attribute("kp").or(a.attribute("ctrlrange")).or(a.attribute("class")).is_some() && !a.has_tag_name("joint")) { b.joints.push(Joint { name: jn.into(), title: title(&format!("eklem:{jn}")), side, part: i, range: [r[0], r[1]], torque: 80.0, neurons: (0, None) }); }
            Swing { axis: v3(nums(j, "axis")).normalize_or(Vec3::Y), bias, amp, phase: phase + if side == Side::Middle { 0.0 } else { flip }, bend }
        }).collect();
        b.parts.push(Part { name, parent, side, rest: pose(w.0, w.1), mass: 1.0, shapes });
        b.off.push(off); b.rel.push(rel); b.swing.push(swing);
        let mut kids: Vec<_> = n.children().filter(|c| c.has_tag_name("body")).map(|c| (c, Some(i))).collect();
        kids.reverse();
        stack.extend(kids);
    }
    let contacts: Vec<String> = doc.descendants().filter(|n| n.has_tag_name("touch")).filter_map(|n| n.attribute("name")).map(|n| title(&format!("temas:{n}"))).collect();
    let refs: Vec<&str> = contacts.iter().map(|s| s.as_str()).collect();
    Some(b.finish(key, &title("govde:baslik"), &title("govde:tanitim"), &refs, freq, speed))
}

struct Rng(u64);
impl Rng {
    fn f(&mut self) -> f32 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 40) as f32 / (1u64 << 24) as f32 }
}
/// Yaratık başına sahte yetenek: hız, faz, devrilme anı.
#[derive(Clone, Copy)]
struct Fake { speed: f32, phase: f32, falls: f32, drift: f32, c: Creature }

pub struct Demo {
    plans: Vec<Plan>, bodies: Arc<Vec<BodyInfo>>, rng: Rng, last: Instant, emit: Instant,
    mode: Mode, body: usize, run: u64, gen_: f32, time: f32, paused: bool, speed: f32, focus: usize, poke: f32,
    herd: Vec<Fake>, tick: u64, spikes: u64, synops: u64, pend: Vec<Vec<u8>>, membrane: Vec<f32>,
    progress: Arc<Progress>, ground: Arc<Ground>,
}

const DUR: f32 = 15.0;

impl Demo {
    pub fn new() -> Self {
        let mut plans = vec![human(), raptor(), quad(), kangaroo(), caterpillar()];
        // Gerçek gövde dosyaları verilirse aynı anahtarlı taslağın yerine geçer (yalnız biçim; hareket yine sahte).
        if let Ok(d) = std::env::var("EVRIM_GOVDE") { for p in &mut plans { if let Some(q) = mjcf(&d, &p.info.key, p.freq, p.speed) { *p = q; } } }
        let bodies = Arc::new(plans.iter().map(|p| p.info.clone()).collect());
        let mut d = Self {
            plans, bodies, rng: Rng(0x9E3779B97F4A7C15), last: Instant::now(), emit: Instant::now(), mode: Mode::Idle, body: 0, run: 0, gen_: 0.0, time: 0.0,
            paused: false, speed: 1.0, focus: 0, poke: 0.0, herd: vec![], tick: 0, spikes: 0, synops: 0, pend: vec![], membrane: vec![],
            progress: Arc::default(), ground: Arc::default(),
        };
        d.new_gen();
        d
    }
    fn fake_progress(g: u32) -> Progress {
        let stats: Vec<_> = (1..=g).map(|i| {
            let x = i as f32;
            let best = 21.0 * (1.0 - (-x / 28.0).exp()) + 1.6 * ((x / 7.0).floor() * 1.7).sin().abs();
            GenStats { generation: i, best, mean: best * (0.32 + 0.12 * (x * 0.21).sin().abs()), alive: (18.0 + 60.0 * (1.0 - (-x / 20.0).exp())) as u32, rate_hz: 24.0 - 8.0 * (1.0 - (-x / 15.0).exp()), families: (96.0 * (-x / 9.0).exp()).max(2.0) as u32 }
        }).collect();
        let best = stats.iter().fold(0.0f32, |a, s| a.max(s.best));
        let notes = [(6, "İlk kez 5 metre aşıldı."), (14, "İlk kez 10 metre aşıldı."), (27, "Popülasyonun yarısı artık ayakta kalıyor."), (38, "İlk kez 15 metre aşıldı.")]
            .iter().filter(|n| n.0 <= g).map(|n| (n.0, n.1.to_string())).collect();
        Progress { champion: (g > 0).then_some(Champion { id: 3513, generation: g.saturating_sub(2).max(1), value: best, unsupported: true }), stats, notes }
    }
    fn new_gen(&mut self) {
        let base = self.plans[self.body].speed;
        let skill = (1.0 - (-self.gen_ / 25.0).exp()).max(0.12);
        self.herd = (0..N).map(|i| {
            let fam = [0u32, 0, 0, 1, 1, 2, 3, 0][(self.rng.f() * 8.0) as usize % 8];
            let q = if i == 0 { 1.0 } else { self.rng.f().powf(0.6) };
            Fake {
                speed: base * skill * (0.25 + 0.75 * q), phase: self.rng.f() * 0.8, falls: if i > 2 && self.rng.f() > 0.45 + 0.4 * skill { 1.0 + self.rng.f() * 11.0 } else { 1e9 },
                drift: (self.rng.f() - 0.5) * 0.05,
                c: Creature { id: 100 * self.gen_ as u64 + i as u64, family: fam, hue: [0.04, 0.56, 0.13, 0.36][fam as usize], alive: true, value: 0.0, score: 0.0 },
            }
        }).collect();
        self.time = 0.0;
    }
    /// İleri kinematik; kök, en alçak nokta zemine değecek yüksekliğe konur.
    fn poses(&self, f: &Fake, out: &mut Vec<Pose>) {
        let p = &self.plans[self.body];
        let t = self.time.min(f.falls);
        let fall = ((self.time - f.falls) / 0.55).clamp(0.0, 1.0);
        let fall = fall * fall;
        let live = 1.0 - fall;
        let amp = (f.speed / p.speed).clamp(0.2, 1.0).sqrt() * (t * 3.0).min(1.0);
        let ph = TAU * p.freq * t + f.phase;
        let k = p.info.key.as_str();
        let base = out.len();
        let mut wp: Vec<(Vec3, Quat)> = Vec::with_capacity(p.off.len());
        for (i, s) in p.swing.iter().enumerate() {
            let mut q = p.rel[i];
            for s in s {
                let sn = (ph + s.phase).sin();
                let a = s.bias + amp * s.amp * live * if s.bend { sn.max(0.0) } else { sn } + if s.bend { 0.5 * fall } else { 0.0 };
                q *= Quat::from_axis_angle(s.axis, a);
            }
            let v = match p.info.parts[i].parent {
                None => (Vec3::ZERO, Quat::from_rotation_z(f.drift * t) * Quat::from_rotation_y(if k == "tirtil" { 0.0 } else { 1.45 * fall }) * Quat::from_rotation_x(fall * f.drift * 12.0)),
                Some(pa) => (wp[pa].0 + wp[pa].1 * p.off[i], wp[pa].1 * q),
            };
            wp.push(v);
        }
        let x = f.speed * t + fall * 0.5;
        let y = x * f.drift + self.poke;
        let low = p.points.iter().map(|&(i, c, r)| { let w = wp[i].0 + wp[i].1 * c; w.z - r - self.height(x + w.x, y + w.y) }).fold(1e9, f32::min);
        let hop = if k == "kanguru" { (ph * 1.0).sin().max(0.0) * 0.32 * amp * live } else { 0.0 };
        for (v, q) in wp { out.push(pose(v + Vec3::new(x, y, hop - low), q)); }
        debug_assert_eq!(out.len() - base, p.off.len());
    }
    fn height(&self, x: f32, y: f32) -> f32 { sample(&self.ground, x, y) }
    fn ticks(&mut self, n: usize) {
        let b = &self.plans[self.body].info;
        let (inp, tot) = (b.inputs, b.inputs + b.neurons);
        self.membrane.resize(b.neurons, 0.0);
        for _ in 0..n.min(2000) {
            self.tick += 1;
            let ph = self.tick as f32 * TICK * TAU * self.plans[self.body].freq;
            let mut row = vec![0u8; tot];
            for (i, r) in row.iter_mut().enumerate().take(inp) {
                let rate = 0.10 * (0.5 + 0.5 * (ph + i as f32 * 0.9).sin()).powi(3);
                *r = (self.rng.f() < rate) as u8;
            }
            for i in 0..b.neurons {
                let ring = i < 16;
                let drive = if ring { let d = (ph / TAU * 16.0 - i as f32).rem_euclid(16.0); if d < 1.6 { 0.12 } else { 0.0 } } else { 0.055 * (0.5 + 0.5 * (ph + i as f32 * 2.4).sin()).powi(2) + 0.012 };
                self.membrane[i] = self.membrane[i] * 0.97 + drive * (0.4 + 1.2 * self.rng.f());
                if self.membrane[i] >= 1.0 { self.membrane[i] = 0.0; row[inp + i] = 1; }
            }
            let s = row.iter().map(|&x| x as u64).sum::<u64>();
            self.spikes += s;
            self.synops += s * 21;
            self.pend.push(row);
        }
    }
}

/// Zeminin çift doğrusal örneği (ekranla aynı).
pub fn sample(g: &Ground, x: f32, y: f32) -> f32 {
    if g.heights.is_empty() { return 0.0; }
    let (u, v) = (((x - g.origin[0]) / g.step).clamp(0.0, g.nx as f32 - 1.001), ((y - g.origin[1]) / g.step).clamp(0.0, g.ny as f32 - 1.001));
    let (i, j) = (u as usize, v as usize);
    let (a, b) = (u.fract(), v.fract());
    let h = |i: usize, j: usize| g.heights[j * g.nx + i];
    (h(i, j) * (1.0 - a) + h(i + 1, j) * a) * (1.0 - b) + (h(i, j + 1) * (1.0 - a) + h(i + 1, j + 1) * a) * b
}

impl Engine for Demo {
    fn bodies(&self) -> Arc<Vec<BodyInfo>> { self.bodies.clone() }
    fn saved(&self, body: usize, _: usize) -> Option<Progress> { [Some(41), None, Some(88), Some(12), None][body % 5].map(Self::fake_progress) }
    fn send(&mut self, c: Command) {
        match c {
            Command::Start { body, fresh, .. } => {
                self.run += 1; self.body = body; self.mode = Mode::Watch; self.focus = 0; self.spikes = 0; self.synops = 0; self.speed = 1.0; self.paused = false;
                let g = if fresh { 0 } else { self.saved(body, 0).map_or(0, |p| p.stats.len() as u32) };
                self.gen_ = g as f32;
                self.progress = Arc::new(Self::fake_progress(g));
                self.pend.clear(); self.membrane.clear();
                self.new_gen();
            }
            Command::Stop => self.mode = Mode::Idle,
            Command::Pause(p) => self.paused = p,
            Command::Speed(s) => self.speed = s,
            Command::Turbo(t) => { self.mode = if t { Mode::Turbo } else { Mode::Watch }; self.new_gen(); }
            Command::PlayChampion(p) => { self.mode = if p { Mode::Champion } else { Mode::Watch }; self.new_gen(); if p { self.herd.truncate(1); self.focus = 0; self.herd[0].c.id = 3513; } }
            Command::Focus(i) => self.focus = i.min(self.herd.len() - 1),
            Command::Rough(r) => {
                let (nx, ny, step) = (400, 64, 0.15);
                let mut rng = Rng(77);
                let heights = (0..nx * ny).map(|k| { let (x, y) = ((k % nx) as f32 * step - 4.0, (k / nx) as f32 * step); (x * 1.3).sin() * (y * 1.7 + x * 0.4).cos() * 0.035 + rng.f() * 0.03 }).collect();
                self.ground = Arc::new(if r { Ground { origin: [-4.0, -4.8], step, nx, ny, heights, blocks: vec![] } } else { Ground::default() });
            }
            Command::Poke { dv, .. } => self.poke += dv[1] * 0.08,
        }
    }
    fn poll(&mut self) -> Option<Arc<Snapshot>> {
        // Gerçek motor gibi: saniyede ~60 kare.
        if self.emit.elapsed().as_secs_f32() < 1.0 / 62.0 { return None; }
        self.emit = Instant::now();
        let dt = self.last.elapsed().as_secs_f32().min(0.1);
        self.last = Instant::now();
        if self.mode != Mode::Idle && !self.paused {
            if self.mode == Mode::Turbo {
                self.gen_ += dt * 1.4;
                if self.gen_ as usize != self.progress.stats.len() { self.progress = Arc::new(Self::fake_progress(self.gen_ as u32)); }
            } else {
                self.time += dt * self.speed;
                let n = ((self.time / TICK) as u64).saturating_sub(((self.time - dt * self.speed) / TICK) as u64) as usize;
                self.ticks(n);
                if self.time > DUR {
                    if self.mode == Mode::Watch { self.gen_ += 1.0; self.progress = Arc::new(Self::fake_progress(self.gen_ as u32)); }
                    let champ = self.mode == Mode::Champion;
                    self.new_gen();
                    if champ { self.herd.truncate(1); self.herd[0].c.id = 3513; }
                }
            }
        }
        let time = self.time;
        for f in &mut self.herd { f.c.alive = time < f.falls; f.c.value = f.speed * time.min(f.falls); f.c.score = f.c.value - 0.1; }
        let mut poses = vec![];
        if self.mode != Mode::Idle { for f in &self.herd { self.poses(f, &mut poses); } }
        let b = &self.plans[self.body].info;
        let j = b.joints.len();
        let ph = time * TAU * self.plans[self.body].freq;
        let focus = matches!(self.mode, Mode::Watch | Mode::Champion).then(|| Focus {
            creature: self.focus, first_tick: self.tick - self.pend.len() as u64, ticks: std::mem::take(&mut self.pend), membrane: self.membrane.clone(),
            command: (0..j).map(|i| (ph + i as f32).sin() * 0.8).collect(), effort: (0..j).map(|i| (ph + i as f32).sin().abs() * 0.7).collect(),
            contacts: (0..b.contacts.len()).map(|i| (ph + i as f32 * PI).sin() > 0.0).collect(),
            spikes: self.spikes, synops: self.synops, energy_uj: self.synops as f32 * 23.6e-6 + self.spikes as f32 * 81e-6, rate_hz: 16.0,
        });
        Some(Arc::new(Snapshot { clock: self.tick as f64 * TICK as f64,
            run: self.run, mode: self.mode, body: self.body, skill: 0, generation: self.gen_ as u32 + 1, time, duration: DUR, paused: self.paused,
            creatures: if self.mode == Mode::Idle { vec![] } else { self.herd.iter().map(|f| f.c).collect() }, poses, focus,
            gens_per_s: if self.mode == Mode::Turbo { 1.4 } else { 0.0 }, support: 0.0,
        }))
    }
    fn progress(&self) -> Arc<Progress> { self.progress.clone() }
    fn ground(&self) -> Arc<Ground> { self.ground.clone() }
}
