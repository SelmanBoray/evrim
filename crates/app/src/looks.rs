//! Beş bedenin görünüşü. Ölçüler fizik şekillerinden okunur; beden değişse de deri ona uyar.
//! Bütün renkler ve biçimler burada üretilir, dışarıdan varlık yoktur.
use crate::skin::{Geo, Paint, Piece, Prim};
use bevy::prelude::*;
use evrim_kontrat::{BodyInfo, Shape, Side};

const X: Vec3 = Vec3::X;
const Y: Vec3 = Vec3::Y;
const Z: Vec3 = Vec3::Z;

pub fn hex(h: u32) -> Vec3 {
    let l = Color::srgb_u8((h >> 16) as u8, (h >> 8) as u8, h as u8).to_linear();
    Vec3::new(l.red, l.green, l.blue)
}
fn plain(h: u32, rough: f32, tint: f32) -> impl Fn(Vec3, Vec3) -> Paint + Send + Sync + 'static { let rgb = hex(h); move |_, _| Paint { rgb, rough, tint } }
fn sst(a: f32, b: f32, x: f32) -> f32 { let t = ((x - a) / (b - a)).clamp(0.0, 1.0); t * t * (3.0 - 2.0 * t) }
/// Değer gürültüsü, -1..1.
pub fn noise(p: Vec3) -> f32 {
    let (i, f) = (p.floor(), p - p.floor());
    let f = f * f * (3.0 - 2.0 * f);
    let h = |o: Vec3| { let q = i + o; let n = (q.x as i32).wrapping_mul(374761393) ^ (q.y as i32).wrapping_mul(668265263) ^ (q.z as i32).wrapping_mul(1274126177); let n = (n ^ (n >> 13)).wrapping_mul(1103515245); ((n ^ (n >> 16)) & 0xffff) as f32 / 32767.5 - 1.0 };
    let l = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let r = |y: f32, z: f32| l(h(Vec3::new(0.0, y, z)), h(Vec3::new(1.0, y, z)), f.x);
    l(l(r(0.0, 0.0), r(1.0, 0.0), f.y), l(r(0.0, 1.0), r(1.0, 1.0), f.y), f.z)
}

#[derive(Clone, Copy, Debug)]
struct Seg { part: usize, a: Vec3, b: Vec3, r: f32 }
impl Seg {
    fn at(&self, t: f32) -> Vec3 { self.a.lerp(self.b, t) }
    fn dir(&self) -> Vec3 { (self.b - self.a).normalize_or(X) }
    fn cone(&self, t0: f32, t1: f32, r0: f32, r1: f32) -> Prim { Prim { part: self.part, geo: Geo::Cone { a: self.at(t0), b: self.at(t1), ra: r0, rb: r1 } } }
}
fn cone(part: usize, a: Vec3, b: Vec3, ra: f32, rb: f32) -> Prim { Prim { part, geo: Geo::Cone { a, b, ra, rb } } }
fn ell(part: usize, c: Vec3, r: [f32; 3]) -> Prim { Prim { part, geo: Geo::Ell { c, q: Quat::IDENTITY, r: r.into() } } }
/// Yerel x ekseni `d` yönünde elipsoit.
fn ell_to(part: usize, c: Vec3, d: Vec3, r: [f32; 3]) -> Prim { Prim { part, geo: Geo::Ell { c, q: Quat::from_rotation_arc(X, d.normalize_or(X)), r: r.into() } } }
fn v(x: f32, y: f32, z: f32) -> Vec3 { Vec3::new(x, y, z) }

struct Ctx<'a> { b: &'a BodyInfo }
impl Ctx<'_> {
    fn stem(n: &str) -> &str { n.trim_end_matches("_sol").trim_end_matches("_sag") }
    fn find(&self, names: &[&str], side: Side) -> Option<usize> {
        let ok = |i: &usize| self.b.parts[*i].side == side;
        let all = 0..self.b.parts.len();
        names.iter().find_map(|n| all.clone().filter(ok).find(|&i| Self::stem(&self.b.parts[i].name) == *n))
            .or_else(|| names.iter().find_map(|n| all.clone().filter(ok).find(|&i| self.b.parts[i].name.starts_with(n))))
    }
    /// Gövde dosyası kendi görünüş şekillerini taşıyor mu (yoksa taslağa hacim eklenir).
    fn rich(&self) -> bool { self.b.parts.iter().map(|p| p.shapes.len()).sum::<usize>() > self.b.parts.len() * 2 }
    /// Boyun ekseni: boyun parçası ya da başın köke en yakın kapsülü.
    fn neck(&self, neck: usize, head: usize) -> Seg {
        if neck != head && Self::stem(&self.b.parts[neck].name) == "boyun" { return self.seg(neck); }
        let j = self.joint(head);
        self.shapes(head).iter().filter_map(|p| if let Geo::Cone { a, b, ra, .. } = p.geo { Some(if a.z < b.z { Seg { part: head, a, b, r: ra } } else { Seg { part: head, a: b, b: a, r: ra } }) } else { None }).min_by(|a, b| a.a.distance(j).total_cmp(&b.a.distance(j))).unwrap_or_else(|| self.seg(neck))
    }
    fn joint(&self, i: usize) -> Vec3 { Vec3::from(self.b.parts[i].rest.pos) }
    /// Parçanın şekilleri dünya (dinlenme) ekseninde: uçlar ve yarıçap; kutular ayrı.
    fn shapes(&self, i: usize) -> Vec<Prim> {
        let p = &self.b.parts[i];
        let (pw, qw) = (Vec3::from(p.rest.pos), quat(p.rest.quat));
        p.shapes.iter().map(|(s, q)| {
            let (c, r) = (pw + qw * Vec3::from(q.pos), qw * quat(q.quat));
            Prim { part: i, geo: match *s {
                Shape::Sphere { r } => Geo::Ell { c, q: Quat::IDENTITY, r: Vec3::splat(r) },
                Shape::Capsule { r: k, half } | Shape::Cylinder { r: k, half } => Geo::Cone { a: c - r * Z * half, b: c + r * Z * half, ra: k, rb: k },
                Shape::Ellipsoid { radii } => Geo::Ell { c, q: r, r: radii.into() },
                Shape::Box { half } => { let h = Vec3::from(half); Geo::RBox { c, q: r, h, r: h.min_element() * 0.8 } }
            } }
        }).collect()
    }
    /// Ana eksen: ekleme yakın uçtan en uzak uca.
    fn seg(&self, i: usize) -> Seg {
        let j = self.joint(i);
        let mut e: Vec<(Vec3, f32)> = vec![];
        for p in self.shapes(i) {
            match p.geo {
                Geo::Cone { a, b, ra, .. } => { e.push((a, ra)); e.push((b, ra)); }
                Geo::Ell { c, r, q } => { let k = r.max_element() - r.min_element(); let ax = q * if r.x >= r.z { X } else { Z }; e.push((c - ax * k, r.min_element())); e.push((c + ax * k, r.min_element())); }
                Geo::RBox { c, h, q, .. } => { let m = h.min_element(); e.push((c - q * X * (h.x - m), m)); e.push((c + q * X * (h.x - m), m)); }
                Geo::Ring { .. } => {}
            }
        }
        if e.is_empty() { return Seg { part: i, a: j, b: j + Z * 0.01, r: 0.03 }; }
        let a = e.iter().copied().min_by(|a, b| a.0.distance(j).total_cmp(&b.0.distance(j))).unwrap();
        let b = e.iter().copied().max_by(|x, y| x.0.distance(a.0).total_cmp(&y.0.distance(a.0))).unwrap();
        Seg { part: i, a: a.0, b: b.0, r: a.1.max(b.1) }
    }
    /// Yan uzuvlar: gövdeye bağlı ilk parçadan uca zincirler.
    fn limbs(&self) -> Vec<Vec<usize>> {
        let p = &self.b.parts;
        (0..p.len()).filter(|&i| p[i].side != Side::Middle && !p.iter().any(|q| q.parent == Some(i))).map(|leaf| {
            let mut c = vec![leaf];
            while let Some(k) = p[*c.last().unwrap()].parent { if p[k].side == Side::Middle { break; } c.push(k); }
            c.reverse();
            c
        }).collect()
    }
    /// Fizik şekillerinin kendisi, uzuvlarda uca doğru incelen.
    fn base(&self, skip: &[usize]) -> Vec<Prim> {
        let limbs = self.limbs();
        (0..self.b.parts.len()).filter(|i| !skip.contains(i)).flat_map(|i| {
            let j = self.joint(i);
            let first = limbs.iter().any(|l| l[0] == i);
            let side = self.b.parts[i].side != Side::Middle;
            self.shapes(i).into_iter().map(move |mut p| {
                if let Geo::Cone { a, b, ra, rb } = &mut p.geo && side && !self.rich() {
                    if a.distance(j) > b.distance(j) { std::mem::swap(a, b); }
                    *ra *= if first { 1.35 } else { 1.12 };
                    *rb *= 0.88;
                }
                p
            })
        }).collect()
    }
}
fn quat(q: [f32; 4]) -> Quat { Quat::from_xyzw(q[1], q[2], q[3], q[0]).normalize() }

/// Göz: küre; iris bakış yönündedir.
fn eyes(part: usize, c: [Vec3; 2], look: [Vec3; 2], r: f32, white: u32, iris: u32, iw: f32) -> Piece {
    let (w, i) = (hex(white), hex(iris));
    let mut p = Piece::new(r * 0.085, move |q, _| {
        let k = if (q - c[0]).length_squared() < (q - c[1]).length_squared() { 0 } else { 1 };
        let d = (q - c[k]).normalize_or(X).dot(look[k].normalize());
        let rgb = if d > 1.0 - iw * 0.32 { Vec3::splat(0.004) } else if d > 1.0 - iw { i } else { w };
        Paint { rgb, rough: 0.08, tint: 0.0 }
    });
    p.prims = c.iter().map(|&c| ell(part, c, [r; 3])).collect();
    p.last_lod = 1;
    p
}

pub fn pieces(b: &BodyInfo) -> Vec<Piece> {
    let c = Ctx { b };
    match b.key.as_str() {
        k if k.starts_with("insan") => human(&c).unwrap_or_else(|| generic(&c, 0xC98F6B)),
        "raptor" => raptor(&c).unwrap_or_else(|| generic(&c, 0x8A5A3A)),
        "dortayakli" => dog(&c).unwrap_or_else(|| generic(&c, 0xC9A36B)),
        "kanguru" => kangaroo(&c).unwrap_or_else(|| generic(&c, 0x9A5E3C)),
        "tirtil" => caterpillar(&c),
        _ => generic(&c, 0xB59A78),
    }
}

/// Tanınmayan beden: şekillerin kendisinden tek parça deri ve göz.
fn generic(c: &Ctx, col: u32) -> Vec<Piece> {
    let mut p = Piece::new(0.013, plain(col, 0.75, 0.5));
    p.prims = c.base(&[]);
    vec![p]
}

fn human(c: &Ctx) -> Option<Vec<Piece>> {
    let mid = |n: &[&str]| c.find(n, Side::Middle);
    let pel = mid(&["legen", "pelvis", "kalca"])?;
    let tor = mid(&["gogus", "govde", "torso", "bel"])?;
    let head = mid(&["bas", "kafa", "head"])?;
    let hc = { // baş küresinin merkezi: en yüksek şekil
        let s = c.shapes(head);
        s.iter().map(|p| match p.geo { Geo::Ell { c, r, .. } => (c, r.max_element()), Geo::Cone { a, b, ra, .. } => ((a + b) * 0.5, ra + a.distance(b) * 0.5), Geo::RBox { c, h, .. } => (c, h.max_element()), Geo::Ring { c, big, .. } => (c, big) })
            .max_by(|a, b| a.0.z.total_cmp(&b.0.z))?
    };
    let (h, s) = (hc.0 - Z * 0.014, (hc.1 / 0.105).clamp(0.85, 1.2) * 1.13);
    let hp = |x: f32, y: f32, z: f32| h + v(x, y, z) * s;
    let e = |x: f32, y: f32, z: f32, r: [f32; 3]| ell(head, hp(x, y, z), r.map(|k| k * s));
    let mut out = vec![];

    let limbs = c.limbs();
    let (mut arms, mut legs) = (vec![], vec![]);
    let pz = c.joint(pel).z;
    for l in &limbs { if c.joint(l[0]).z > pz + 0.15 { arms.push(l.clone()) } else { legs.push(l.clone()) } }
    let shoulder = c.joint(arms.first()?[0]);
    let neck = v(h.x - 0.012, 0.0, shoulder.z + 0.05);

    // Yüz ve boyun.
    let (skin, lip, blush) = (hex(0xB38A75), hex(0x9C5A4C), hex(0xC06A50));
    let f = h;
    let mut p = Piece::new(0.0038, move |q, _| {
        let l = (q - f) / s;
        let seam = sst(0.0030, 0.0012, (l.z + 0.0628 - l.y * l.y * 2.5).abs()) * sst(0.025, 0.020, l.y.abs()) * sst(0.06, 0.07, l.x);
        let m = sst(1.15, 0.75, (l.y / 0.0245).powi(2) + ((l.z + 0.0630) / 0.0098).powi(2)) * sst(0.06, 0.07, l.x) * 0.7;
        let ch = (1.0 - ((v(0.07, 0.042, -0.035) - v(l.x, l.y.abs(), l.z)).length() / 0.034)).max(0.0) * 0.25;
        let beard = sst(-0.045, -0.075, l.z) * sst(-0.02, 0.02, l.x) * sst(-0.135, -0.11, l.z) * 0.22;
        Paint { rgb: skin.lerp(blush, ch).lerp(hex(0x5A4438), beard).lerp(lip, m).lerp(hex(0x4A2420), seam * 0.85), rough: 0.52, tint: 0.0 }
    });
    p.ao = 0.3; p.inner = 0.016 * s; p.joint = 0.03; p.cut_k = 0.009;
    p.prims = vec![
        e(-0.008, 0.0, 0.026, [0.097, 0.076, 0.088]), e(0.022, 0.0, -0.028, [0.066, 0.060, 0.074]), e(0.034, 0.0, -0.076, [0.046, 0.049, 0.030]), e(0.056, 0.0, -0.094, [0.024, 0.026, 0.017]),
        cone(head, hp(0.086, 0.0, 0.006), hp(0.101, 0.0, -0.028), 0.0062 * s, 0.0085 * s), e(0.092, 0.0085, -0.032, [0.009, 0.006, 0.006]), e(0.092, -0.0085, -0.032, [0.009, 0.006, 0.006]),
        e(0.0740, 0.0, -0.0580, [0.0115, 0.0175, 0.0060]), e(0.0725, 0.0, -0.0685, [0.0115, 0.0155, 0.0065]),
        cone(head, hp(0.082, 0.014, 0.019), hp(0.072, 0.048, 0.017), 0.008 * s, 0.007 * s), cone(head, hp(0.082, -0.014, 0.019), hp(0.072, -0.048, 0.017), 0.008 * s, 0.007 * s),
        cone(head, hp(0.050, 0.041, -0.028), hp(0.026, 0.052, -0.02), 0.014 * s, 0.013 * s), cone(head, hp(0.050, -0.041, -0.028), hp(0.026, -0.052, -0.02), 0.014 * s, 0.013 * s),
        cone(head, hp(-0.022, 0.0, -0.05), neck + v(-0.012, 0.0, 0.03), 0.045 * s, 0.046), cone(tor, neck + v(-0.012, 0.0, 0.03), neck - Z * 0.05, 0.047, 0.068),
    ];
    for k in [1.0f32, -1.0] {
        p.prims.push(Prim { part: head, geo: Geo::Ell { c: hp(-0.004, 0.0785 * k, -0.010), q: Quat::from_rotation_z(-0.35 * k) * Quat::from_rotation_y(-0.15), r: v(0.017, 0.006, 0.029) * s } });
        p.cuts.push(Geo::Ell { c: hp(0.097, 0.031 * k, -0.0035), q: Quat::from_rotation_x(-0.10 * k), r: v(0.022, 0.0158, 0.0070) * s });
        p.cuts.push(Geo::Ell { c: hp(-0.001, 0.0865 * k, -0.009), q: Quat::IDENTITY, r: v(0.009, 0.005, 0.017) * s });
    }
    out.push(p);
    out.push(eyes(head, [hp(0.0665, 0.031, -0.002), hp(0.0665, -0.031, -0.002)], [v(1.0, 0.05, -0.03), v(1.0, -0.05, -0.03)], 0.0165 * s, 0xCBC2B7, 0x4A2E1C, 0.15));
    // Saç ve kaş.
    let hair = hex(0x2B1D15);
    let hair_paint = move |q: Vec3, _: Vec3| { let l = q - f; let n = noise(v(l.x * 60.0, l.y * 260.0, l.z * 90.0)); Paint { rgb: hair * (1.0 + 0.55 * n), rough: 0.48, tint: 0.0 } };
    let mut p = Piece::new(0.0065, hair_paint);
    p.disp = Some(|q| 0.0022 * noise(q * v(45.0, 150.0, 60.0)) + 0.002 * (q.y * 210.0 + (q.x * 30.0).sin() * 2.0).sin());
    p.inner = 0.03;
    p.prims = vec![e(-0.016, 0.0, 0.034, [0.101, 0.083, 0.094]), e(0.038, 0.012, 0.094, [0.052, 0.054, 0.021]), e(-0.055, 0.0, -0.02, [0.055, 0.066, 0.055])];
    p.cuts = vec![
        Geo::RBox { c: hp(0.115, 0.0, -0.03), q: Quat::from_rotation_y(-0.22), h: v(0.065, 0.12, 0.098) * s, r: 0.02 },
        Geo::RBox { c: hp(0.03, 0.0, -0.11), q: Quat::from_rotation_y(0.5), h: v(0.13, 0.12, 0.062) * s, r: 0.02 },
        Geo::Ell { c: hp(0.012, 0.09, -0.028), q: Quat::IDENTITY, r: v(0.03, 0.02, 0.035) * s }, Geo::Ell { c: hp(0.012, -0.09, -0.028), q: Quat::IDENTITY, r: v(0.03, 0.02, 0.035) * s },
    ];
    out.push(p);
    let mut p = Piece::new(0.0030, hair_paint);
    p.last_lod = 0; p.inner = 0.003;
    for k in [1.0f32, -1.0] {
        p.prims.push(cone(head, hp(0.0935, 0.015 * k, 0.0205), hp(0.0905, 0.032 * k, 0.0255), 0.0036 * s, 0.0036 * s));
        p.prims.push(cone(head, hp(0.0905, 0.032 * k, 0.0255), hp(0.0780, 0.049 * k, 0.0205), 0.0036 * s, 0.0022 * s));
    }
    out.push(p);

    // Kollar ve eller.
    let mut arm = Piece::new(0.0082, move |q, _| Paint { rgb: skin * (1.0 + 0.05 * noise(q * 60.0)), rough: 0.55, tint: 0.0 });
    arm.inner = 0.014; arm.joint = 0.05;
    let cloth = |q: Vec3, n: Vec3| 1.0 + 0.05 * noise(q * v(16.0, 16.0, 7.0)) - 0.06 * (1.0 - n.z.abs()) * noise(q * v(9.0, 9.0, 24.0)).abs();
    let zsh = shoulder.z;
    let mut shirt = Piece::new(0.0105, move |q, n| {
        Paint { rgb: Vec3::splat(0.80) * cloth(q, n), rough: 0.88, tint: 1.0 }
    });
    shirt.inner = 0.05; shirt.joint = 0.06;
    shirt.disp = Some(|q| 0.0022 * noise(q * v(14.0, 11.0, 22.0)) + 0.0015 * noise(q * v(30.0, 24.0, 40.0)));
    // Kollar ayrı parçadır: gömleğe omuzda dikilir, dururken değdiği gövdeye kaynamaz.
    let mut sleeve = Piece::new(0.0090, move |q, n| Paint { rgb: Vec3::splat(0.80) * cloth(q, n), rough: 0.88, tint: 1.0 });
    sleeve.disp = shirt.disp; sleeve.inner = 0.02;
    let w = shoulder.y.abs();
    let sx = shoulder.x;
    shirt.prims = vec![
        ell(tor, v(sx + 0.005, 0.0, zsh - 0.085), [0.102, w * 0.80, 0.145]), ell(tor, v(sx, 0.0, zsh - 0.22), [0.092, w * 0.68, 0.14]),
        ell(tor, v(sx + 0.045, 0.062, zsh - 0.085), [0.058, 0.07, 0.055]), ell(tor, v(sx + 0.045, -0.062, zsh - 0.085), [0.058, 0.07, 0.055]),
        ell(tor, v(sx - 0.035, 0.0, zsh - 0.06), [0.075, w * 0.75, 0.10]),
        Prim { part: pel, geo: Geo::Cone { a: v(c.joint(pel).x - 0.012, -0.066, pz + 0.05), b: v(c.joint(pel).x - 0.012, 0.066, pz + 0.05), ra: 0.128, rb: 0.128 } },
    ];
    // Leğen ile göğüs arasındaki parçalar (karın) gömleğin içinde kalır.
    let mut up = c.b.parts[tor].parent;
    while let Some(i) = up.filter(|&i| i != pel) {
        shirt.prims.extend(c.shapes(i).into_iter().map(|mut p| { match &mut p.geo { Geo::Cone { ra, rb, .. } => { *ra += 0.006; *rb += 0.006; } Geo::Ell { r, .. } => *r += 0.006, _ => {} } p }));
        up = c.b.parts[i].parent;
    }
    shirt.cuts = vec![Geo::Ell { c: v(neck.x + 0.010, 0.0, zsh + 0.104), q: Quat::from_rotation_y(0.42), r: v(0.078, 0.066, 0.046) }, Geo::RBox { c: v(0.0, 0.0, pz - 0.19), q: Quat::IDENTITY, h: v(0.4, 0.4, 0.19), r: 0.005 }];
    for l in &arms {
        let u = c.seg(l[0]);
        let k = u.a.y.signum();
        shirt.prims.push(cone(tor, v(neck.x - 0.022, 0.030 * k, zsh + 0.074), u.a + v(-0.004, -0.012 * k, 0.010), 0.036, 0.043));
        // Koltuk altı ve göğüs yanı: kol gövdeye yumuşak bağlansın.
        shirt.prims.push(cone(tor, u.a + v(0.004, -0.10 * k, -0.05), u.a + v(0.0, -0.040 * k, -0.030), 0.075, 0.050));
        sleeve.prims.push(u.cone(0.02, 0.52, u.r + 0.003, u.r + 0.014));
        arm.trims.push(Prim { part: u.part, geo: Geo::RBox { c: u.at(0.44) - u.dir() * 0.15, q: Quat::from_rotation_arc(Z, -u.dir()), h: v(0.12, 0.12, 0.15), r: 0.004 } });
        sleeve.trims.push(Prim { part: u.part, geo: Geo::RBox { c: u.at(0.52) + u.dir() * 0.115, q: Quat::from_rotation_arc(Z, -u.dir()), h: v(0.12, 0.12, 0.10), r: 0.004 } });
        arm.prims.push(u.cone(0.3, 1.0, u.r * 1.02, u.r * 0.86));
        arm.prims.push(ell_to(u.part, u.at(0.55) + X * 0.01, u.dir(), [0.09, u.r * 0.98, u.r * 0.9]));
        let Some(&lo) = l.get(1) else { continue };
        let lo = c.seg(lo);
        arm.prims.push(lo.cone(0.0, 1.0, lo.r * 1.14, lo.r * 0.66));
        arm.prims.push(ell_to(lo.part, lo.at(0.25), lo.dir(), [0.075, lo.r * 1.12, lo.r * 1.18]));
        let d = lo.dir();
        let hand = l.get(2).copied();
        let part = hand.unwrap_or(lo.part);
        let wr = hand.map_or(lo.b + d * 0.02, |i| c.joint(i));
        let inw = v(0.0, -k, 0.0); // avuç gövdeye bakar
        let fw = (X - d * X.dot(d)).normalize_or(X);
        arm.prims.push(cone(part, wr - d * 0.012, wr + d * 0.02, lo.r * 0.64, lo.r * 0.66));
        for i in 0..4 {
            let t = i as f32 - 1.5;
            let len = [0.056, 0.068, 0.072, 0.064][i];
            let kn = wr + d * (0.084 - 0.003 * t * t) + fw * t * 0.0185;
            let m = kn + d * len * 0.52 + inw * 0.010;
            arm.prims.push(cone(part, wr + d * 0.025 + fw * t * 0.013, kn, 0.0135, 0.0105));
            arm.prims.push(cone(part, kn, m, 0.0098, 0.0088));
            arm.prims.push(cone(part, m, m + d * len * 0.34 + inw * 0.022, 0.0086, 0.0072));
        }
        let t0 = wr + d * 0.026 + fw * 0.022;
        let t1 = t0 + d * 0.036 + fw * 0.022 + inw * 0.012;
        arm.prims.push(cone(part, t0, t1, 0.0135, 0.0108));
        arm.prims.push(cone(part, t1, t1 + d * 0.032 + fw * 0.006 + inw * 0.008, 0.0105, 0.0082));
    }
    out.push(arm);
    out.push(shirt); out.push(sleeve);

    // Şort, bacaklar, çorap, ayakkabı.
    let navy = hex(0x232B3A);
    let mut shorts = Piece::new(0.0105, move |q, n| {
        Paint { rgb: navy * cloth(q, n), rough: 0.85, tint: 0.0 }
    });
    shorts.inner = 0.05; shorts.joint = 0.075; shorts.disp = shirt_disp();
    let px = c.joint(pel).x;
    shorts.prims = vec![ell(pel, v(px, 0.0, pz + 0.005), [0.100, 0.145, 0.095]), ell(pel, v(px - 0.052, 0.058, pz - 0.035), [0.078, 0.080, 0.085]), ell(pel, v(px - 0.052, -0.058, pz - 0.035), [0.078, 0.080, 0.085])];
    let mut leg = Piece::new(0.0105, move |q, _| Paint { rgb: skin * (0.97 + 0.05 * noise(q * 50.0)), rough: 0.56, tint: 0.0 });
    leg.inner = 0.03; leg.joint = 0.06;
    let mut sock = Piece::new(0.0085, move |q, _| Paint { rgb: hex(0xDDD8CC) * (1.0 + 0.10 * (q.z * 900.0).sin()), rough: 0.92, tint: 0.0 });
    sock.joint = 0.05;
    let sole_z = legs.first().map_or(0.0, |l| c.shapes(l[l.len().min(3) - 1]).iter().map(|p| match p.geo { Geo::RBox { c, h, .. } => c.z - h.z, Geo::Cone { a, b, ra, rb } => a.z.min(b.z) - ra.max(rb), Geo::Ell { c, r, .. } => c.z - r.z, _ => 0.0 }).fold(1e9, f32::min));
    let mut shoe = Piece::new(0.0072, move |q, n| {
        let sole = sst(sole_z + 0.027, sole_z + 0.024, q.z);
        let lace = if n.z > 0.45 && (q.x * 420.0).sin() > 0.35 && q.z > sole_z + 0.055 { 1.0 } else { 0.0 };
        Paint { rgb: Vec3::splat(0.62).lerp(hex(0xEDE8DC), sole.max(lace)), rough: 0.62, tint: 1.0 - sole.max(lace) }
    });
    shoe.inner = 0.035; shoe.joint = 0.04;
    for l in &legs {
        let u = c.seg(l[0]);
        shorts.prims.push(u.cone(0.0, 0.50, u.r + 0.024, u.r + 0.020));
        shorts.trims.push(Prim { part: u.part, geo: Geo::RBox { c: u.at(0.50) + u.dir() * 0.135, q: Quat::from_rotation_arc(Z, -u.dir()), h: v(0.16, 0.16, 0.12), r: 0.004 } });
        leg.prims.push(u.cone(0.35, 1.0, u.r * 1.06, u.r * 0.78));
        leg.prims.push(ell_to(u.part, u.at(0.62) + X * 0.014, u.dir(), [0.13, u.r * 0.95, u.r * 0.92]));
        let Some(&lo) = l.get(1) else { continue };
        let lo = c.seg(lo);
        leg.prims.push(lo.cone(0.0, 1.0, lo.r * 1.0, lo.r * 0.68));
        leg.prims.push(ell(lo.part, lo.a + X * 0.016, [0.038, 0.038, 0.046]));
        leg.prims.push(ell_to(lo.part, lo.at(0.27) - X * 0.017, lo.dir(), [0.105, lo.r * 0.98, lo.r * 1.02]));
        sock.prims.push(lo.cone(0.66, 1.0, lo.r * 0.86, lo.r * 0.80));
        leg.trims.push(Prim { part: lo.part, geo: Geo::RBox { c: lo.at(0.72) + lo.dir() * 0.2, q: Quat::from_rotation_arc(Z, -lo.dir()), h: v(0.09, 0.09, 0.2), r: 0.004 } });
        let Some(&ft) = l.get(2) else { continue };
        let toe = l.get(3).copied();
        // Ayak tabanı kutusu: ayak ve parmak şekillerinin dışı.
        let (mut a, mut b) = (Vec3::splat(1e9), Vec3::splat(-1e9));
        for p in c.shapes(ft).iter().chain(toe.map(|t| c.shapes(t)).unwrap_or_default().iter()) {
            let (lo, hi) = match p.geo { Geo::Cone { a, b, ra, rb } => (a.min(b) - ra.max(rb), a.max(b) + ra.max(rb)), Geo::Ell { c, r, .. } => (c - r, c + r), Geo::RBox { c, h, .. } => (c - h, c + h), Geo::Ring { c, .. } => (c, c) };
            a = a.min(lo); b = b.max(hi);
        }
        let (z0, cy, len) = (a.z, (a.y + b.y) * 0.5, b.x - a.x);
        let hw = ((b.y - a.y) * 0.5).clamp(0.036, 0.05);
        let at = |t: f32, y: f32, z: f32| v(a.x + len * t, cy + y * u.a.y.signum(), z0 + z);
        let front = toe.unwrap_or(ft);
        sock.prims.push(cone(ft, lo.b, at(0.3, 0.0, 0.07), lo.r * 0.80, 0.036));
        shoe.prims.extend([
            Prim { part: ft, geo: Geo::RBox { c: at(0.33, 0.0, 0.014), q: Quat::IDENTITY, h: v(len * 0.33, hw * 0.92, 0.014), r: 0.012 } },
            Prim { part: front, geo: Geo::RBox { c: at(0.80, 0.0, 0.016), q: Quat::from_rotation_y(-0.09), h: v(len * 0.21, hw, 0.013), r: 0.012 } },
            cone(ft, at(0.17, 0.0, 0.045), at(0.50, 0.0, 0.042), 0.037, 0.038), cone(front, at(0.62, 0.0, 0.034), at(0.86, -0.004, 0.028), hw * 0.80, hw * 0.66),
            cone(ft, at(0.22, 0.0, 0.05), at(0.24, 0.0, 0.085), 0.041, 0.040), cone(ft, at(0.35, 0.0, 0.066), at(0.62, 0.0, 0.044), 0.030, 0.026),
        ]);
        shoe.cuts.push(Geo::Cone { a: at(0.25, 0.0, 0.10), b: at(0.24, 0.0, 0.17), ra: 0.030, rb: 0.05 });
    }
    out.extend([shorts, leg, sock, shoe]);
    Some(out)
}
fn shirt_disp() -> Option<fn(Vec3) -> f32> { Some(|q| 0.002 * noise(q * v(18.0, 14.0, 26.0))) }

/// Hayvanlarda baş: kafatası merkezi, burun ucu, yarıçap. Gerçek gövdede iri elipsoitlerin en yükseği kafatasıdır.
fn snout(c: &Ctx, head: usize) -> (Vec3, Vec3, f32) {
    let sh = c.shapes(head);
    let vol = |r: Vec3| r.x * r.y * r.z;
    let ells: Vec<_> = sh.iter().filter_map(|p| if let Geo::Ell { c, r, .. } = p.geo { Some((c, r)) } else { None }).filter(|(o, _)| o.z > c.joint(head).z).collect();
    let big = ells.iter().map(|e| vol(e.1)).fold(0.0, f32::max);
    // Boğaz kafatasından iri olabilir (kanguru): iri elipsoitlerin en yükseği kafatasıdır.
    let skull = ells.into_iter().filter(|e| vol(e.1) > big * 0.5).max_by(|a, b| a.0.z.total_cmp(&b.0.z));
    let tip = sh.iter().filter_map(|p| if let Geo::Cone { a, b, .. } = p.geo { Some(if a.x > b.x { a } else { b }) } else { None }).max_by(|a, b| a.x.total_cmp(&b.x));
    if c.rich() && let (Some((o, r)), Some(t)) = (skull, tip) && t.x > o.x + 0.05 { return (o, t, r.min_element()); }
    let s = c.seg(head);
    let j = c.joint(head);
    if s.a.distance(s.b) < 0.02 { return (s.a, s.a + X * s.r * 1.9, s.r); }
    let (a, b) = if s.a.x < s.b.x { (s.a, s.b) } else { (s.b, s.a) };
    let _ = j;
    (a, b, s.r)
}
/// Gözler kafatası yüzeyinde, verilen yönde, küçük bir payla gömülü.
fn eye_spots(c: &Ctx, head: usize, h: Vec3, r: f32, dir: Vec3) -> [Vec3; 2] {
    let er = c.shapes(head).iter().filter_map(|p| if let Geo::Ell { c, r, .. } = p.geo && c.distance(h) < 1e-4 { Some(r) } else { None }).next().unwrap_or(Vec3::splat(r));
    [1.0f32, -1.0].map(|k| { let d = v(dir.x, dir.y * k, dir.z); h + d / (d / er).length() * 0.93 })
}
/// Boynun etrafına halka (tasma, fular): eksen boyun yönünde.
fn collar(part: usize, at: Vec3, axis: Vec3, big: f32, r: f32, flat: f32) -> Prim { Prim { part, geo: Geo::Ring { c: at, q: Quat::from_rotation_arc(Z, axis.normalize_or(Z)), big, r, flat } } }

fn dog(c: &Ctx) -> Option<Vec<Piece>> {
    let mid = |n: &[&str]| c.find(n, Side::Middle);
    let head = mid(&["bas", "kafa", "head"])?;
    let neck = mid(&["boyun", "neck"]).or(c.b.parts[head].parent)?;
    let (h, tip, hr) = snout(c, head);
    let len = (tip - h).length().max(0.05);
    let d = (tip - h).normalize_or(X);
    let r0 = hr;
    let (buff, cream, mask) = (hex(0xBF945C), hex(0xE2CDA4), hex(0x231B17));
    let root = c.joint(0).z;
    let limbs = c.limbs();
    let mut p = Piece::new(0.0095, move |q, n| {
        let l = q - h;
        let fwd = l.dot(d);
        // Kangal: boz sırt, açık karın ve ayak, siyah maske.
        let belly = sst(0.1, -0.75, n.z) * sst(root + 0.03, root - 0.1, q.z);
        let paw = sst(0.16, 0.05, q.z);
        // Maske namluda ve göz çevresinde; kulak koyu, alın açık kalır.
        let snoot = sst(0.050, 0.092, fwd - 0.5 * l.z.max(0.0)) * sst(0.30, 0.24, l.length());
        let ring = sst(0.030, 0.016, (v(0.050, 0.036, 0.022) - v(l.x, l.y.abs(), l.z)).length()) * 0.75;
        let ear = sst(0.050, 0.060, l.y.abs()) * sst(0.2, 0.16, l.length()) * sst(-0.075, -0.05, l.z) * sst(0.05, 0.02, l.x) * 0.9;
        let m = snoot.max(ring).max(ear);
        let n1 = noise(q * v(30.0, 70.0, 70.0)) * 0.10 + noise(q * 9.0) * 0.08;
        let saddle = 0.22 * sst(0.4, 1.0, n.z);
        Paint { rgb: (buff * (1.0 + n1 - saddle)).lerp(cream, (belly * 0.8 + paw * 0.45).min(1.0)).lerp(mask, m), rough: 0.86, tint: 0.0 }
    });
    p.inner = 0.045; p.joint = 0.085;
    p.disp = Some(|q| 0.0024 * noise(q * v(28.0, 60.0, 60.0)));
    let rich = c.rich();
    p.prims = c.base(if rich { std::slice::from_ref(&head) } else { &[] });
    let r = hr.max(0.045);
    let mut nails = Piece::new(0.0042, plain(0x1A1512, 0.35, 0.0));
    nails.last_lod = 0; nails.inner = 0.001;
    if rich {
        p.inner = 0.018; p.joint = 0.05; p.cell = 0.0068;
        let o = |x: f32, y: f32, z: f32| h + v(x, y, z);
        p.prims.extend([
            ell(head, o(0.000, 0.0, 0.010), [0.082, 0.066, 0.062]), ell(head, o(-0.045, 0.0, -0.010), [0.060, 0.060, 0.062]),
            ell(head, o(0.062, 0.0, -0.022), [0.062, 0.041, 0.036]), cone(head, o(0.070, 0.0, -0.016), o(0.134, 0.0, -0.022), 0.034, 0.0275),
            cone(head, o(0.052, 0.0, -0.046), o(0.118, 0.0, -0.048), 0.023, 0.0175),
        ]);
        for k in [1.0f32, -1.0] {
            // Dudak sarkması, yanak, kaş kemiği, düşük kulak.
            p.prims.push(cone(head, o(0.070, 0.022 * k, -0.036), o(0.122, 0.0135 * k, -0.038), 0.0170, 0.0150));
            p.prims.push(ell(head, o(0.016, 0.040 * k, -0.018), [0.040, 0.026, 0.036]));
            p.prims.push(ell(head, o(0.044, 0.028 * k, 0.034), [0.022, 0.018, 0.012]));
            p.prims.push(ell_to(head, o(-0.024, 0.066 * k, 0.026), v(0.10, 0.75 * k, -0.35), [0.024, 0.010, 0.026]));
            p.prims.push(ell_to(head, o(-0.012, 0.082 * k, -0.010), v(0.30, 0.16 * k, -1.0), [0.042, 0.0085, 0.026]));
        }
        // Ağız çizgisi.
        p.cuts.push(Geo::RBox { c: o(0.112, 0.0, -0.0445), q: Quat::from_rotation_y(0.04), h: v(0.045, 0.06, 0.0016), r: 0.0008 });
        p.cut_k = 0.006;
        for l in &limbs {
            let ft = *l.last()?;
            let Some((o, e)) = c.shapes(ft).into_iter().filter_map(|p| if let Geo::Ell { c, r, .. } = p.geo { Some((c, r)) } else { None }).min_by(|a, b| a.0.z.total_cmp(&b.0.z)) else { continue };
            let z = o.z - e.z;
            for t in [-1.5f32, -0.5, 0.5, 1.5] {
                let f = v(o.x + 0.030 - 0.0065 * t.abs(), o.y + t * 0.0165, z);
                p.prims.push(ell(ft, f + Z * 0.0145, [0.0215, 0.0098, 0.0140]));
                nails.prims.push(cone(ft, f + v(0.017, t * 0.0008, 0.0125), f + v(0.030, t * 0.0012, 0.0040), 0.0042, 0.0016));
            }
        }
    }
    if !rich { p.prims.extend([
        ell(head, h + Z * 0.012, [r * 1.05, r * 0.98, r * 0.92]),
        cone(head, h + d * len * 0.35 - Z * 0.008, tip, r * 0.62, r * 0.46),
        cone(head, h + d * len * 0.2 - Z * r * 0.55, tip - Z * r * 0.32 - d * 0.01, r * 0.42, r * 0.30),
    ]); }
    if !rich { for k in [1.0f32, -1.0] {
        let o = h + v(-r * 0.28, r * 0.80 * k, r * 0.62);
        p.prims.push(ell_to(head, o + v(0.012, 0.018 * k, -r * 0.42), v(0.25, 0.35 * k, -1.0), [r * 0.62, 0.011, r * 0.36]));
        p.prims.push(ell(head, h + v(r * 0.45, r * 0.55 * k, -r * 0.2), [r * 0.5, r * 0.42, r * 0.5]));
    } }
    let ns = c.neck(neck, head);
    p.prims.push(ell_to(neck, ns.at(0.35) - Z * 0.01, ns.dir(), [ns.r * 1.7, ns.r * 1.18, ns.r * 1.22]));
    if !rich { for l in &limbs {
        let u = c.seg(l[0]);
        let back = u.a.x < c.joint(0).x + 0.12;
        p.prims.push(ell_to(u.part, u.at(0.12), u.dir(), [u.r * 2.1, u.r * 1.25, u.r * if back { 1.95 } else { 1.6 }]));
        let ft = c.seg(*l.last()?);
        let z = c.shapes(ft.part).iter().map(|p| match p.geo { Geo::Cone { a, b, ra, .. } => a.z.min(b.z) - ra, Geo::Ell { c, r, .. } => c.z - r.z, Geo::RBox { c, h, .. } => c.z - h.z, _ => 0.0 }).fold(1e9, f32::min);
        let o = v(ft.a.x.max(ft.b.x), (ft.a.y + ft.b.y) * 0.5, z);
        for t in [-1.5, -0.5, 0.5, 1.5f32] { p.prims.push(ell(ft.part, o + v(0.012 - 0.006 * t.abs(), t * 0.0165, 0.017), [0.024, 0.0105, 0.017])); }
    } }
    if let Some(t) = mid(&["kuyruk_ucu", "kuyruk2", "kuyruk", "tail"]) { let t = c.seg(t); p.prims.push(ell_to(t.part, t.at(0.62), t.dir(), [t.a.distance(t.b) * 0.62, t.r * 1.22, t.r * 1.22])); }
    let par0: Vec<_> = c.b.parts.iter().map(|p| p.parent).collect();
    let ec = if rich { [1.0f32, -1.0].map(|k| { let e = v(0.78, 0.52 * k, 0.24).normalize(); crate::skin::surface(&p, &par0, h, e) - e * 0.0068 }) } else { eye_spots(c, head, h, r, v(0.80, 0.50, 0.42)) };
    let eye = eyes(head, ec, [v(1.0, 0.55, 0.05), v(1.0, -0.55, 0.05)], if rich { 0.0105 } else { r * 0.20 }, 0x24160D, 0x6A3E18, 0.42);
    let mut nose = Piece::new(0.004, plain(0x0E0B0A, 0.25, 0.0));
    nose.prims = { let par: Vec<_> = c.b.parts.iter().map(|p| p.parent).collect(); let (tip, e) = if rich { (h + v(0.10, 0.0, -0.016), v(1.0, 0.0, 0.14).normalize()) } else { (tip, (d + Z * 0.3).normalize()) }; vec![ell(head, crate::skin::surface(&p, &par, tip, e) - e * r * 0.04, [r * 0.18, r * 0.26, r * 0.18])] };
    nose.last_lod = 1;
    // Çoban tasması: aile renginde kayış, demir dikenler.
    let (cc, ax) = (ns.at(0.55), ns.dir());
    let mut strap = Piece::new(0.007, plain(0xC8C8C8, 0.55, 1.0));
    strap.prims = vec![collar(neck, cc, ax, ns.r * 1.30, 0.011, 0.016)];
    let mut iron = Piece::new(0.005, plain(0x9A9A98, 0.3, 0.0));
    iron.last_lod = 1; iron.inner = 0.002;
    let q = Quat::from_rotation_arc(Z, ax);
    for i in 0..10 { let a = i as f32 * 0.6283; let o = q * v(a.cos(), a.sin(), 0.0); iron.prims.push(cone(neck, cc + o * ns.r * 1.32, cc + o * (ns.r * 1.32 + 0.034), 0.0075, 0.002)); }
    Some(vec![p, eye, nose, strap, iron, nails])
}

fn raptor(c: &Ctx) -> Option<Vec<Piece>> {
    let mid = |n: &[&str]| c.find(n, Side::Middle);
    let head = mid(&["bas", "kafa", "head"])?;
    let neck = mid(&["boyun", "neck"]).or(c.b.parts[head].parent)?;
    let (h, tip, r) = snout(c, head);
    let d = (tip - h).normalize_or(X);
    let len = (tip - h).length().max(0.08);
    let limbs = c.limbs();
    let root = c.joint(0);
    let (rust, dark, cream, scale) = (hex(0x8A5632), hex(0x241D1B), hex(0xDCCBA8), hex(0x7C6A42));
    let feet: f32 = root.z * 0.42;
    let mut p = Piece::new(0.0095, move |q, n| {
        let st = (q.x * 34.0 + 1.6 * noise(q * 7.0) - q.z * 9.0).sin();
        let stripe = sst(0.35, 0.75, st) * sst(-0.35, 0.25, n.z);
        let belly = sst(0.0, -0.8, n.z);
        let leg = sst(feet, feet - 0.10, q.z);
        let face = sst(0.02, 0.09, (q - h).dot(d)) * sst(0.35, 0.3, (q - h).length());
        let base = (rust * (1.0 + 0.16 * noise(q * v(26.0, 80.0, 80.0)))).lerp(dark, stripe * 0.85).lerp(cream, belly * 0.9).lerp(dark * 1.5, face * 0.55 * sst(0.0, 0.5, n.z));
        let sc = scale * (0.85 + 0.25 * (q.z * 330.0).sin().signum() * noise(q * 120.0));
        Paint { rgb: base.lerp(sc, leg), rough: 0.78 - 0.2 * leg, tint: 0.0 }
    });
    p.inner = 0.045; p.joint = 0.08;
    p.disp = Some(|q| 0.0026 * noise(q * v(24.0, 60.0, 60.0)));
    p.prims = c.base(&[]);
    let rich = c.rich();
    if rich { p.inner = 0.02; p.joint = 0.055; p.cell = 0.0085; }
    if !rich { p.prims.extend([
        ell(head, h + d * 0.02 + Z * r * 0.28, [r * 1.35, r * 0.95, r * 0.86]),
        cone(head, h + d * len * 0.3, tip, r * 0.86, r * 0.52),
        cone(head, h + d * len * 0.05 - Z * r * 0.75, tip - Z * r * 0.72 - d * r * 0.3, r * 0.42, r * 0.28),
    ]); }
    // Çene ayrımı.
    p.cuts.push(Geo::RBox { c: h.lerp(tip, 0.75) - Z * r * 0.46, q: Quat::from_rotation_arc(X, d), h: v(len * 0.55, r * 1.4, r * 0.055), r: 0.002 });
    p.cut_k = 0.004;
    let ns = c.seg(neck);
    p.prims.push(ell_to(neck, ns.at(0.1), ns.dir(), [ns.r * 2.0, ns.r * 1.25, ns.r * 1.35]));
    let mut claw = Piece::new(0.0052, plain(0x1B1614, 0.28, 0.0));
    claw.last_lod = 1; claw.inner = 0.004;
    // Aile renginde tüyler: tepe, kol kanatçığı, kuyruk yelpazesi.
    let mut quill = Piece::new(0.0068, move |q, _| Paint { rgb: Vec3::splat(0.74 + 0.16 * (q.x * 160.0 + q.z * 90.0).sin()), rough: 0.7, tint: 1.0 });
    quill.inner = 0.010;
    let mut wing = Piece::new(0.0042, move |q, _| {
        let bar = sst(-0.6, 0.9, (q.z * 52.0 - q.x * 14.0).sin());
        Paint { rgb: Vec3::splat(0.34 + 0.22 * bar + 0.10 * noise(q * v(60.0, 400.0, 260.0))), rough: 0.80, tint: 0.92 }
    });
    wing.inner = 0.0015;
    for i in 0..5 { let t = i as f32 / 4.0; let o = h + d * (0.045 - 0.085 * t) + Z * r * (1.02 - 0.12 * t); quill.prims.push(ell_to(head, o + v(-0.04, 0.0, 0.022 - 0.02 * t), v(-1.0, 0.0, 0.75 - 0.6 * t), [0.066, 0.006, 0.014])); }
    for l in &limbs {
        let u = c.seg(l[0]);
        let k = u.a.y.signum();
        let end = c.seg(*l.last()?);
        if u.r < 0.045 { // kol
            // Uzun telekler ön kol boyunca yelpaze gibi açılır; üstlerinde kısa örtü tüyleri.
            for i in 0..12 {
                let t = i as f32 / 11.0;
                let (o, a) = (end.at(0.10 + 0.88 * t), -0.35 - 0.80 * t);
                let d = v(-a.cos(), 0.10 * k, a.sin()).normalize();
                let len = 0.066 + 0.030 * (t * 2.6).sin();
                wing.prims.push(Prim { part: end.part, geo: Geo::Ell { c: o + d * len + v(0.0, (0.006 + 0.0016 * (i % 2) as f32) * k, 0.0), q: Quat::from_rotation_arc(X, d), r: v(len, 0.0036, 0.0175) } });
                if i % 2 == 0 { wing.prims.push(Prim { part: end.part, geo: Geo::Ell { c: o + d * 0.032 + v(0.0, 0.0125 * k, 0.004), q: Quat::from_rotation_arc(X, d), r: v(0.040, 0.0042, 0.019) } }); }
            }
            for t in [-1.0, 0.0, 1.0f32] { claw.prims.push(cone(end.part, end.b + v(0.005, t * 0.012, -0.012), end.b + v(0.034, t * 0.02, -0.045), 0.0065, 0.002)); }
            continue;
        }
        p.prims.push(ell_to(u.part, u.at(0.25), u.dir(), [u.r * 2.3, u.r * 1.15, u.r * 1.75]));
        if let Some(&s) = l.get(1) { let s = c.seg(s); p.prims.push(ell_to(s.part, s.at(0.22), s.dir(), [s.r * 2.4, s.r * 1.25, s.r * 1.45])); }
        let (mut a, mut b) = (Vec3::splat(1e9), Vec3::splat(-1e9));
        for p in c.shapes(end.part) { let (lo, hi) = match p.geo { Geo::Cone { a, b, ra, .. } => (a.min(b) - ra, a.max(b) + ra), Geo::Ell { c, r, .. } => (c - r, c + r), Geo::RBox { c, h, .. } => (c - h, c + h), _ => continue }; a = a.min(lo); b = b.max(hi); }
        let o = v(a.x, (a.y + b.y) * 0.5, a.z);
        p.prims.retain(|q| q.part != end.part);
        p.prims.push(ell(end.part, o + v((b.x - a.x) * 0.25, 0.0, 0.028), [0.05, 0.028, 0.026]));
        for t in [-1.0, 0.0, 1.0f32] {
            let e = o + v((b.x - a.x) * (0.92 - 0.12 * t.abs()), t * 0.05, 0.016);
            p.prims.push(cone(end.part, o + v((b.x - a.x) * 0.25, t * 0.012, 0.026), e, 0.021, 0.015));
            claw.prims.push(cone(end.part, e + X * 0.008, e + v(0.045, t * 0.008, -0.010), 0.011, 0.002));
        }
        // Orak pençe.
        let s = o + v((b.x - a.x) * 0.36, -0.03 * k, 0.05);
        claw.prims.push(cone(end.part, s, s + v(0.03, 0.0, 0.022), 0.012, 0.010));
        claw.prims.push(cone(end.part, s + v(0.03, 0.0, 0.022), s + v(0.062, 0.0, -0.012), 0.010, 0.002));
    }
    if let Some(t) = mid(&["kuyruk_ucu", "kuyruk2", "kuyruk", "tail"]) {
        let t = c.seg(t);
        for i in -3..=3i32 { let a = i as f32; quill.prims.push(ell_to(t.part, t.at(0.72) + v(-0.05, a * 0.018, 0.0), v(-1.0, a * 0.13, 0.04), [0.21 - 0.014 * a.abs(), 0.026, 0.007])); }
    }
    let mut teeth = Piece::new(0.0042, plain(0xEFE6D0, 0.3, 0.0));
    teeth.last_lod = 0; teeth.inner = 0.001;
    for i in 0..7 { for k in [1.0f32, -1.0] { let t = 0.45 + 0.085 * i as f32; let rr = r * (0.80 - 0.36 * t); let o = h.lerp(tip, t) + v(0.0, rr * 0.82 * k, -r * 0.40); teeth.prims.push(cone(head, o, o - Z * 0.014, 0.0046, 0.0012)); } }
    let ec = eye_spots(c, head, h, r, v(0.62, 0.74, 0.46));
    Some(vec![p, quill, wing, claw, teeth, eyes(head, ec, [v(0.45, 1.0, 0.1), v(0.45, -1.0, 0.1)], r * 0.25, 0xE0A21C, 0xE8B32A, 0.25)])
}

fn kangaroo(c: &Ctx) -> Option<Vec<Piece>> {
    let mid = |n: &[&str]| c.find(n, Side::Middle);
    let head = mid(&["bas", "kafa", "head"])?;
    let neck = mid(&["boyun", "neck"]).or(c.b.parts[head].parent)?;
    let pel = 0;
    let (h, tip, hr) = snout(c, head);
    let d = (tip - h).normalize_or(X);
    let len = (tip - h).length().max(0.05);
    let r = hr.max(0.05);
    let limbs = c.limbs();
    let root = c.joint(0);
    let (red, cream, dark) = (hex(0x9A5A38), hex(0xDCC3A0), hex(0x2E211C));
    let up = root.z * 0.55;
    let mut p = Piece::new(0.0105, move |q, n| {
        let belly = sst(0.15, 0.75, n.x - 0.4 * n.z) * sst(0.13, 0.07, q.y.abs()) * sst(up, up + 0.08, q.z) * sst(h.z - 0.08, h.z - 0.14, q.z);
        let foot = sst(0.2, 0.05, q.z) * 0.6;
        let muzzle = sst(len * 0.55, len * 1.05, (q - h).dot(d)) * sst(0.36, 0.30, (q - h).length());
        let tail = sst(root.x - 0.45, root.x - 0.9, q.x) * 0.75;
        let ear = sst(h.z + 0.06, h.z + 0.075, q.z) * sst(0.35, 0.7, n.x) * sst(h.x + 0.02, h.x, q.x);
        Paint { rgb: (red * (1.0 + 0.12 * noise(q * v(60.0, 60.0, 25.0)) + 0.10 * noise(q * 8.0))).lerp(cream, belly).lerp(hex(0xC99A86), ear).lerp(dark, foot.max(muzzle * 0.8).max(tail)), rough: 0.88, tint: 0.0 }
    });
    p.inner = 0.05; p.joint = 0.09;
    p.disp = Some(|q| 0.0024 * noise(q * v(50.0, 60.0, 26.0)));
    p.prims = c.base(&[]);
    let rich = c.rich();
    if rich { p.inner = 0.022; p.joint = 0.055; p.cell = 0.0085; }
    if !rich { p.prims.extend([
        ell(head, h + Z * 0.01, [r * 1.1, r * 0.9, r * 0.92]), cone(head, h + d * len * 0.3, tip, r * 0.66, r * 0.42),
        ell(pel, root + v(0.03, 0.0, 0.02), [0.19, 0.155, 0.20]), ell(pel, root + v(0.13, 0.0, 0.02), [0.09, 0.095, 0.12]),
    ]); }
    let inner = hex(0xC99A86);
    let mut ear = Piece::new(0.006, move |q, n| Paint { rgb: if n.x > 0.35 { inner } else { red * (0.9 + 0.1 * noise(q * 60.0)) }, rough: 0.85, tint: 0.0 });
    if !rich { for k in [1.0f32, -1.0] {
        let o = h + v(-r * 0.45, r * 0.5 * k, r * 0.8);
        let e = v(-0.18, 0.34 * k, 1.0).normalize();
        ear.prims.push(Prim { part: head, geo: Geo::Ell { c: o + e * 0.062, q: Quat::from_rotation_arc(Z, e), r: v(0.013, 0.027, 0.078) } });
        ear.cuts.push(Geo::Ell { c: o + e * 0.066 + X * 0.014, q: Quat::from_rotation_arc(Z, e), r: v(0.012, 0.019, 0.062) });
    } }
    if !rich { for l in &limbs {
        let u = c.seg(l[0]);
        if u.r > 0.05 { p.prims.push(ell_to(u.part, u.at(0.35), u.dir(), [u.r * 2.1, u.r * 1.05, u.r * 1.6])); }
        else { let e = c.seg(*l.last()?); for t in [-1.0, 0.0, 1.0f32] { p.prims.push(cone(e.part, e.b + v(0.0, t * 0.006, -0.01), e.b + v(0.018, t * 0.013, -0.05), 0.0095, 0.006)); } }
    } }
    let par: Vec<_> = c.b.parts.iter().map(|p| p.parent).collect();
    let er = r * 0.24;
    let ec = [1.0f32, -1.0].map(|k| { let e = v(0.50, 0.80 * k, 0.36).normalize(); crate::skin::surface(&p, &par, h, e) - e * er * 0.45 });
    let eye = eyes(head, ec, [v(0.6, 1.0, 0.1), v(0.6, -1.0, 0.1)], er, 0x1E120C, 0x4A2B16, 0.3);
    let mut nose = Piece::new(0.004, plain(0x0E0B0A, 0.25, 0.0));
    nose.prims = { let e = (d + Z * 0.25).normalize(); vec![ell(head, crate::skin::surface(&p, &par, tip, e) - e * r * 0.03, [r * 0.17, r * 0.25, r * 0.16])] };
    nose.last_lod = 1;
    let ns = c.neck(neck, head);
    let neck = ns.part;
    let mut scarf = Piece::new(0.008, move |q, _| Paint { rgb: Vec3::splat(0.8 + 0.1 * noise(q * 30.0)), rough: 0.9, tint: 1.0 });
    let nc = ns.at(0.42);
    scarf.prims = vec![collar(neck, nc, ns.dir(), ns.r * 1.18, 0.013, 0.010), ell_to(neck, nc + v(ns.r * 1.3, 0.0, -0.045), v(0.25, 0.0, -1.0), [0.075, 0.05, 0.012])];
    scarf.inner = 0.03;
    // Kese: karnın yüzünde hilal biçimli bir ağız, altında belli belirsiz dolgunluk.
    let e = v(1.0, 0.0, -0.12).normalize();
    let jo = crate::skin::surface(&p, &par, v(root.x, 0.0, root.z + 0.10), e);
    p.prims.push(ell(pel, jo + v(-0.040, 0.0, -0.055), [0.052, 0.070, 0.075]));
    let jo = crate::skin::surface(&p, &par, v(root.x, 0.0, root.z + 0.10), e);
    for i in -3..=3i32 { let (a, b) = (i as f32 / 3.0 - 0.17, i as f32 / 3.0 + 0.17); let q = |t: f32| jo + v(0.004 - 0.020 * t * t, 0.052 * t, 0.012 * t * t); p.cuts.push(Geo::Cone { a: q(a), b: q(b), ra: 0.0062, rb: 0.0062 }); }
    Some(vec![p, ear, eye, nose, scarf])
}

fn caterpillar(c: &Ctx) -> Vec<Piece> {
    // Kırlangıçkuyruk tırtılı: açık yeşil, siyah kuşak; kuşaktaki benekler aile renginde.
    let mut mids: Vec<usize> = (0..c.b.parts.len()).filter(|&i| c.b.parts[i].side == Side::Middle).collect();
    let cen = |i: usize| { let s = c.seg(i); (s.a + s.b) * 0.5 };
    mids.sort_by(|&a, &b| cen(a).x.total_cmp(&cen(b).x));
    let Some(&head) = mids.last() else { return generic(c, 0x9DB84E) };
    let rad = |i: usize| c.shapes(i).iter().map(|p| match p.geo { Geo::Ell { r, .. } => r.max_element().min(r.z * 1.4), Geo::Cone { ra, .. } => ra, Geo::RBox { h, .. } => h.z, _ => 0.05 }).fold(0.03, f32::max);
    let (green, black, pale) = (hex(0x7E9A3C), hex(0x17190F), hex(0xB9C489));
    let bands: Vec<(f32, f32, f32)> = mids[..mids.len() - 1].iter().map(|&i| (cen(i).x, cen(i).z, rad(i))).collect();
    let mut p = Piece::new(0.0095, move |q, n| {
        let near = bands.iter().copied().min_by(|a, b| (a.0 - q.x).abs().total_cmp(&(b.0 - q.x).abs())).unwrap_or((0.0, 0.0, 0.1));
        let t = (q.x - near.0) / near.2;
        let a = n.y.atan2(n.z);
        let band = sst(0.27, 0.21, t.abs()) * sst(2.3, 2.0, a.abs());
        let pit = 1.0 - 0.35 * sst(0.80, 1.0, t.abs());
        let dot = band * sst(0.62, 0.75, (a * 4.2).cos()) * sst(0.21, 0.15, t.abs());
        let belly = sst(-0.2, -0.9, n.z);
        Paint { rgb: (green * pit * (1.0 + 0.16 * noise(q * 40.0) + 0.14 * noise(q * 130.0))).lerp(pale, belly * 0.8).lerp(black, band * (1.0 - dot)).lerp(Vec3::splat(0.95), dot), rough: 0.58, tint: dot }
    });
    p.inner = 0.03; p.joint = 0.05;
    let mut feet = Piece::new(0.0075, plain(0x2A2A18, 0.6, 0.0));
    feet.last_lod = 1;
    for (n, &i) in mids.iter().enumerate() {
        let (o, r) = (cen(i), rad(i));
        if i != head {
            p.prims.extend(c.shapes(i));
            p.prims.push(ell(i, o, [r * 0.92, r * 1.04, r * 1.02]));
            for k in [1.0f32, -1.0] { feet.prims.push(cone(i, o + v(0.0, r * 0.45 * k, -r * 0.7), o + v(if n * 2 > mids.len() { 0.02 } else { 0.0 }, r * 0.55 * k, -r * 0.97), 0.022, 0.014)); }
        }
    }
    for i in 0..c.b.parts.len() { if c.b.parts[i].side != Side::Middle { p.prims.extend(c.shapes(i)); } }
    let (h, r) = (cen(head) + X * rad(head) * 0.15, rad(head) * 1.12);
    p.prims.push(ell(head, h - X * r * 0.62, [r * 0.95, r * 0.92, r * 0.90]));
    let (face, cheek) = (hex(0x8C9A48), hex(0x5E6A2C));
    let mut hd = Piece::new(0.0075, move |q, _| {
        let l = (q - h) / r;
        let ch = (sst(0.10, 0.02, (l.y.abs() - 0.10 - 0.34 * l.z.max(0.0)).abs()) * sst(0.05, 0.25, l.z)).max(0.35 * sst(0.3, 0.9, noise(q * 85.0)));
        let smile = sst(0.05, 0.02, (l.z + 0.36 - 0.45 * l.y * l.y).abs()) * sst(0.36, 0.30, l.y.abs()) * sst(0.4, 0.5, l.x);
        Paint { rgb: face.lerp(cheek, ch * 0.8).lerp(black, smile * 0.85), rough: 0.5, tint: 0.0 }
    });
    hd.prims = vec![ell(head, h, [r * 1.02, r * 1.08, r * 1.05])];
    let mut ant = Piece::new(0.0065, move |q, _| { let t = sst(0.05, 0.065, (q.z - h.z) / 1.0 - r * 1.35); Paint { rgb: black.lerp(Vec3::splat(0.9), t), rough: 0.4, tint: t } });
    ant.last_lod = 1;
    for k in [1.0f32, -1.0] {
        let (a, b) = (h + v(r * 0.35, r * 0.4 * k, r * 0.85), h + v(r * 0.70, r * 0.62 * k, r * 1.42));
        ant.prims.push(cone(head, a, b, 0.008, 0.006));
        ant.prims.push(ell(head, b, [0.012; 3]));
    }
    let ec = [1.0f32, -1.0].map(|k| h + v(r * 0.86, r * 0.44 * k, r * 0.16));
    let tail = mids[0];
    let (to, tr) = (cen(tail), rad(tail));
    let mut horn = Piece::new(0.007, plain(0xC4602A, 0.4, 0.0));
    horn.prims = vec![cone(tail, to + v(-tr * 0.35, 0.0, tr * 0.8), to + v(-tr * 0.95, 0.0, tr * 1.6), 0.02, 0.004)];
    vec![p, hd, feet, ant, horn, eyes(head, ec, [v(1.0, 0.22, 0.05), v(1.0, -0.22, 0.05)], r * 0.185, 0x1A120C, 0x3A2414, 0.5)]
}
