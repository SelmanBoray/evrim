//! Fizik şekillerinden pürüzsüz deri: işaretli uzaklık alanı (SDF) -> naive surface nets -> parçalara ağırlık.
//! Bütün konumlar dinlenme duruşunda ve simülasyon eksenlerindedir (z yukarı).
use bevy::{asset::RenderAssetUsages, mesh::{Indices, Mesh, PrimitiveTopology}, prelude::*};

pub const LODS: usize = 3;
const LOD_SCALE: [f32; LODS] = [1.0, 2.3, 4.6];

#[derive(Clone, Copy, Debug)]
pub enum Geo {
    /// İki yarıçaplı kapsül.
    Cone { a: Vec3, b: Vec3, ra: f32, rb: f32 },
    Ell { c: Vec3, q: Quat, r: Vec3 },
    RBox { c: Vec3, q: Quat, h: Vec3, r: f32 },
    /// Yerel z eksenli halka (tasma, atkı); `flat` z yönünde uzatır.
    Ring { c: Vec3, q: Quat, big: f32, r: f32, flat: f32 },
}
impl Geo {
    fn dist(&self, p: Vec3, fat: f32) -> f32 {
        match *self {
            Geo::Cone { a, b, ra, rb } => {
                let ab = b - a;
                let t = ((p - a).dot(ab) / ab.length_squared().max(1e-9)).clamp(0.0, 1.0);
                (p - a - ab * t).length() - (ra + (rb - ra) * t).max(fat)
            }
            Geo::Ell { c, q, r } => {
                let r = r.max(Vec3::splat(fat));
                let l = q.inverse() * (p - c);
                let (k0, k1) = ((l / r).length(), (l / (r * r)).length());
                if k1 < 1e-6 { -r.min_element() } else { k0 * (k0 - 1.0) / k1 }
            }
            Geo::RBox { c, q, h, r } => {
                let d = (q.inverse() * (p - c)).abs() - (h.max(Vec3::splat(fat)) - r);
                d.max(Vec3::ZERO).length() + d.max_element().min(0.0) - r
            }
            Geo::Ring { c, q, big, r, flat } => {
                let l = q.inverse() * (p - c);
                Vec2::new(l.truncate().length() - big, (l.z.abs() - flat).max(0.0)).length() - r.max(fat)
            }
        }
    }
    fn bounds(&self) -> (Vec3, Vec3) {
        let (c, e) = match *self {
            Geo::Cone { a, b, ra, rb } => ((a + b) * 0.5, (a - b).abs() * 0.5 + ra.max(rb)),
            Geo::Ell { c, r, .. } => (c, Vec3::splat(r.max_element())),
            Geo::RBox { c, h, .. } => (c, Vec3::splat(h.length())),
            Geo::Ring { c, big, r, flat, .. } => (c, Vec3::splat(big + r + flat)),
        };
        (c - e, c + e)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Prim { pub part: usize, pub geo: Geo }

/// Yüzey rengi: doğrusal renk, pürüz, aile rengi payı.
#[derive(Clone, Copy)]
pub struct Paint { pub rgb: Vec3, pub rough: f32, pub tint: f32 }
pub type Painter = Box<dyn Fn(Vec3, Vec3) -> Paint + Send + Sync>;

/// Tek malzemeli bir yüzey (gömlek, saç, göz ...). Parçalar yalnız komşu eklemlerde birbirine kaynar.
pub struct Piece {
    pub prims: Vec<Prim>, pub cuts: Vec<Geo>,
    /// Yalnız tek parçayı kesen şekiller (kol ağzı, paça).
    pub trims: Vec<Prim>, pub paint: Painter,
    /// Parça içi ve parçalar arası kaynama yarıçapı, ızgara adımı (LOD 0).
    pub inner: f32, pub joint: f32, pub cell: f32,
    pub cut_k: f32, pub disp: Option<fn(Vec3) -> f32>,
    /// Bu düzeyden sonra çizilmez (küçük ayrıntılar).
    pub last_lod: usize,
    /// Kendi kıvrımlarına düşen gölgenin gücü.
    pub ao: f32,
}
impl Piece {
    pub fn new(cell: f32, paint: impl Fn(Vec3, Vec3) -> Paint + Send + Sync + 'static) -> Self {
        Self { prims: vec![], cuts: vec![], trims: vec![], paint: Box::new(paint), inner: 0.03, joint: 0.05, cell, cut_k: 0.008, disp: None, last_lod: LODS - 1, ao: 0.55 }
    }
}

fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k.max(1e-6);
    a.min(b) - h * h * k * 0.25
}

/// `o` noktasından `dir` yönünde gidince derinin bittiği yer (göz ve burun gerçek yüzeye otursun diye).
pub fn surface(piece: &Piece, parents: &[Option<usize>], o: Vec3, dir: Vec3) -> Vec3 {
    let f = Field::new(piece, parents, 0.0);
    let mut buf = vec![0.0; f.parts.len()];
    let mut t = 0.4;
    while t > 0.0 { let d = f.eval(o + dir * t, &mut buf); if d < 0.0004 { break; } t -= d.max(0.0004); }
    o + dir * t.max(0.0)
}

struct Field<'a> { piece: &'a Piece, parts: Vec<usize>, adj: Vec<(usize, usize)>, fat: f32 }
impl Field<'_> {
    fn new<'a>(piece: &'a Piece, parents: &[Option<usize>], fat: f32) -> Field<'a> {
        let mut parts: Vec<usize> = piece.prims.iter().map(|p| p.part).collect();
        parts.sort_unstable();
        parts.dedup();
        let mut adj = vec![];
        for i in 0..parts.len() { for j in i + 1..parts.len() {
            if parents[parts[j]] == Some(parts[i]) || parents[parts[i]] == Some(parts[j]) { adj.push((i, j)); }
        } }
        Field { piece, parts, adj, fat }
    }
    fn per_part(&self, p: Vec3, d: &mut [f32]) {
        d.fill(1e3);
        for pr in &self.piece.prims {
            let i = self.parts.iter().position(|&x| x == pr.part).unwrap();
            d[i] = smin(d[i], pr.geo.dist(p, self.fat), self.piece.inner);
        }
        for t in &self.piece.trims { if let Some(i) = self.parts.iter().position(|&x| x == t.part) { d[i] = d[i].max(-t.geo.dist(p, 0.0)); } }
    }
    fn eval(&self, p: Vec3, buf: &mut [f32]) -> f32 {
        self.per_part(p, buf);
        let mut d = buf.iter().copied().fold(1e3, f32::min);
        for &(i, j) in &self.adj { d = d.min(smin(buf[i], buf[j], self.piece.joint)); }
        for c in &self.piece.cuts { d = -smin(-d, c.dist(p, 0.0), self.piece.cut_k); }
        if let Some(f) = self.piece.disp { d += f(p); }
        d
    }
}

#[derive(Default)]
pub struct Raw { pos: Vec<Vec3>, nrm: Vec<Vec3>, col: Vec<[f32; 4]>, uv: Vec<[f32; 2]>, uv1: Vec<[f32; 2]>, idx: Vec<u32> }

/// Köşe başına veri: uv.x = üç parça numarası (6 bit), uv.y = 1. ağırlık, uv1.x = 2. ağırlık, uv1.y = aile rengi payı.
fn mesh_piece(piece: &Piece, parents: &[Option<usize>], lod: usize, out: &mut Raw) {
    if lod > piece.last_lod || piece.prims.is_empty() { return; }
    let cell = piece.cell * LOD_SCALE[lod];
    let f = Field::new(piece, parents, if lod == 0 { 0.0 } else { cell * 0.62 });
    let mut buf = vec![0.0; f.parts.len()];
    let (mut lo, mut hi) = (Vec3::splat(1e9), Vec3::splat(-1e9));
    for p in &piece.prims { let (a, b) = p.geo.bounds(); lo = lo.min(a); hi = hi.max(b); }
    let pad = cell * 2.0 + 0.02;
    lo -= pad; hi += pad;
    let n = ((hi - lo) / cell).ceil().as_uvec3() + 1;
    let (nx, ny, nz) = (n.x as usize, n.y as usize, n.z as usize);
    let at = |i: usize, j: usize, k: usize| i + nx * (j + ny * k);
    let pos = |i: usize, j: usize, k: usize| lo + Vec3::new(i as f32, j as f32, k as f32) * cell;
    let mut g = vec![1.0f32; nx * ny * nz];
    const B: usize = 6;
    // Yüzeyden uzak bloklar tek örnekle geçilir.
    for bk in (0..nz).step_by(B) { for bj in (0..ny).step_by(B) { for bi in (0..nx).step_by(B) {
        let half = B as f32 * 0.5;
        let c = lo + Vec3::new(bi as f32 + half, bj as f32 + half, bk as f32 + half) * cell;
        let d = f.eval(c, &mut buf);
        let skip = d.abs() > cell * half * 1.75 * 1.6 + 0.02;
        for k in bk..(bk + B).min(nz) { for j in bj..(bj + B).min(ny) { for i in bi..(bi + B).min(nx) {
            g[at(i, j, k)] = if skip { d } else { f.eval(pos(i, j, k), &mut buf) };
        } } }
    } } }
    let mut vid = vec![u32::MAX; g.len()];
    for k in 0..nz - 1 { for j in 0..ny - 1 { for i in 0..nx - 1 {
        let v: [f32; 8] = std::array::from_fn(|c| g[at(i + (c & 1), j + (c >> 1 & 1), k + (c >> 2))]);
        let m = v.iter().filter(|x| **x < 0.0).count();
        if m == 0 || m == 8 { continue; }
        let (mut s, mut cnt) = (Vec3::ZERO, 0.0);
        for (a, b) in [(0, 1), (2, 3), (4, 5), (6, 7), (0, 2), (1, 3), (4, 6), (5, 7), (0, 4), (1, 5), (2, 6), (3, 7)] {
            if (v[a] < 0.0) == (v[b] < 0.0) { continue; }
            let t = v[a] / (v[a] - v[b]);
            let q = |c: usize| Vec3::new((c & 1) as f32, (c >> 1 & 1) as f32, (c >> 2) as f32);
            s += q(a).lerp(q(b), t);
            cnt += 1.0;
        }
        let mut p = pos(i, j, k) + s / cnt * cell;
        let e = cell * 0.4;
        let mut grad = |p: Vec3| Vec3::new(
            f.eval(p + Vec3::X * e, &mut buf) - f.eval(p - Vec3::X * e, &mut buf),
            f.eval(p + Vec3::Y * e, &mut buf) - f.eval(p - Vec3::Y * e, &mut buf),
            f.eval(p + Vec3::Z * e, &mut buf) - f.eval(p - Vec3::Z * e, &mut buf)) / (2.0 * e);
        let nr = grad(p).normalize_or(Vec3::Z);
        // Kaba ızgarada yüzeye bir adım yaklaştır.
        let d = f.eval(p, &mut buf);
        p -= nr * d.clamp(-cell * 0.5, cell * 0.5);
        let ao = { let h = 0.05; let a = (f.eval(p + nr * h, &mut buf) / h).clamp(0.0, 1.0); let b = (f.eval(p + nr * h * 0.35, &mut buf) / (h * 0.35)).clamp(0.0, 1.0); 1.0 - piece.ao * (1.0 - a * 0.6 - b * 0.4) };
        // Ağırlık: en yakın parça ve onun komşuları.
        f.per_part(p, &mut buf);
        let near = (0..buf.len()).min_by(|&a, &b| buf[a].total_cmp(&buf[b])).unwrap();
        let kw = piece.joint * 1.5 + 0.004;
        let mut w: Vec<(usize, f32)> = vec![(near, 1.0)];
        for &(a, b) in &f.adj {
            let o = if a == near { b } else if b == near { a } else { continue };
            let x = (1.0 - (buf[o] - buf[near]) / kw).max(0.0);
            w.push((o, x * x * (3.0 - 2.0 * x)));
        }
        w.sort_by(|a, b| b.1.total_cmp(&a.1));
        w.truncate(3);
        while w.len() < 3 { w.push((near, 0.0)); }
        let sum: f32 = w.iter().map(|x| x.1).sum();
        let id = |i: usize| f.parts[w[i].0] as f32;
        let c = (piece.paint)(p, nr);
        vid[at(i, j, k)] = out.pos.len() as u32;
        out.pos.push(p);
        out.nrm.push(nr);
        out.col.push([c.rgb.x * ao, c.rgb.y * ao, c.rgb.z * ao, c.rough]);
        out.uv.push([id(0) + id(1) * 64.0 + id(2) * 4096.0, w[0].1 / sum]);
        out.uv1.push([w[1].1 / sum, c.tint]);
    } } }
    let mut quad = |a: u32, b: u32, c: u32, d: u32, flip: bool| {
        if [a, b, c, d].contains(&u32::MAX) { return; }
        // Kısa köşegenden böl.
        let p = |i: u32| out.pos[i as usize];
        let t = if p(a).distance_squared(p(c)) < p(b).distance_squared(p(d)) { [a, b, c, a, c, d] } else { [b, c, d, b, d, a] };
        if flip { out.idx.extend(t.iter().rev()); } else { out.idx.extend(t); }
    };
    for k in 1..nz - 1 { for j in 1..ny - 1 { for i in 1..nx - 1 {
        let s = g[at(i, j, k)] < 0.0;
        if s != (g[at(i + 1, j, k)] < 0.0) { quad(vid[at(i, j - 1, k - 1)], vid[at(i, j, k - 1)], vid[at(i, j, k)], vid[at(i, j - 1, k)], !s); }
        if s != (g[at(i, j + 1, k)] < 0.0) { quad(vid[at(i - 1, j, k - 1)], vid[at(i - 1, j, k)], vid[at(i, j, k)], vid[at(i, j, k - 1)], !s); }
        if s != (g[at(i, j, k + 1)] < 0.0) { quad(vid[at(i - 1, j - 1, k)], vid[at(i, j - 1, k)], vid[at(i, j, k)], vid[at(i - 1, j, k)], !s); }
    } } }
}

pub fn build(pieces: &[Piece], parents: &[Option<usize>], lod: usize) -> Raw {
    let mut raw = Raw::default();
    for p in pieces { mesh_piece(p, parents, lod, &mut raw); }
    raw
}
/// Pişmiş insan derileri (assets/insan/pisir.py): kişi başına üç ayrıntı düzeyi. Parça adları gövdeyle tutmazsa None.
pub fn people(names: &[String]) -> Option<Vec<Vec<Raw>>> {
    struct Rd(&'static [u8]);
    impl Rd {
        fn take(&mut self, n: usize) -> &'static [u8] { let (a, b) = self.0.split_at(n); self.0 = b; a }
        fn u32(&mut self) -> usize { u32::from_le_bytes(self.take(4).try_into().unwrap()) as usize }
        fn vec(&mut self) -> Vec3 { Vec3::from_array(std::array::from_fn(|_| f32::from_le_bytes(self.take(4).try_into().unwrap()))) }
    }
    let mut r = Rd(include_bytes!("../assets/insan/insan.bin"));
    if r.take(4) != b"EVIN" { return None; }
    let (n, np) = (r.u32(), r.u32());
    let map: Vec<u32> = (0..np).map(|_| { let b = r.take(16); let e = b.iter().position(|&c| c == 0).unwrap_or(16); names.iter().position(|x| x.as_bytes() == &b[..e]).map(|i| i as u32) }).collect::<Option<_>>()?;
    Some((0..n).map(|_| {
        let (lo, hi) = (r.vec(), r.vec());
        let (nv, ni) = (r.u32(), [r.u32(), r.u32(), r.u32()]);
        let mut all = Raw::default();
        for b in r.take(nv * 22).chunks_exact(22) {
            let u = |i: usize| u16::from_le_bytes([b[i], b[i + 1]]) as f32 / 65535.0;
            let s = |i: usize| i16::from_le_bytes([b[i], b[i + 1]]) as f32 / 32767.0;
            all.pos.push(lo + (hi - lo) * Vec3::new(u(0), u(2), u(4)));
            // Sekizyüzlü normal.
            let (x, y) = (s(6), s(8));
            let z = 1.0 - x.abs() - y.abs();
            let f = (-z).max(0.0);
            all.nrm.push(Vec3::new(x - f * x.signum(), y - f * y.signum(), z).normalize_or(Vec3::Z));
            all.uv.push([(map[b[14] as usize] + map[b[15] as usize] * 64 + map[b[16] as usize] * 4096) as f32, b[17] as f32 / 255.0]);
            all.uv1.push([b[18] as f32 / 255.0, b[21] as f32 / 255.0]);
            all.col.push([u(10), u(12), b[20] as f32 / 255.0, 2.0 + b[19] as f32]);
        }
        let lods = ni.map(|k| r.take(k * 6).chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]]) as u32).collect::<Vec<_>>());
        all.idx = lods[0].clone();
        all.tuck();
        lods.map(|tri| {
            let near = tri.len() == all.idx.len();
            let (mut at, mut o) = (vec![u32::MAX; nv], Raw::default());
            for t in tri {
                let t = t as usize;
                if at[t] == u32::MAX {
                    at[t] = o.pos.len() as u32;
                    o.pos.push(all.pos[t]); o.nrm.push(all.nrm[t]); o.uv.push(all.uv[t]); o.uv1.push(all.uv1[t]); o.col.push(all.col[t]);
                }
                o.idx.push(at[t]);
            }
            // Yakın düzey: üçgenler dörde bölünür, yeni köşeler komşu teğet düzlemlere oturur (Phong döşeme).
            if near { o.refine(); }
            o
        }).into()
    }).collect())
}
pub const PEOPLE_MAPS: &[u8] = include_bytes!("../assets/insan/insan.ktx2");

/// `p`ye üçgenin en yakın noktasının ağırlıkları.
fn closest(p: Vec3, [a, b, c]: [Vec3; 3]) -> Vec3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d00, d01, d11, d20, d21) = (ab.dot(ab), ab.dot(ac), ac.dot(ac), ap.dot(ab), ap.dot(ac));
    let k = d00 * d11 - d01 * d01;
    let (v, w) = ((d11 * d20 - d01 * d21) / k.max(1e-14), (d00 * d21 - d01 * d20) / k.max(1e-14));
    if v >= 0.0 && w >= 0.0 && v + w <= 1.0 { return Vec3::new(1.0 - v - w, v, w); }
    let e = |x: Vec3, y: Vec3| { let d = y - x; ((p - x).dot(d) / d.length_squared().max(1e-12)).clamp(0.0, 1.0) };
    let (s, t, u) = (e(a, b), e(b, c), e(c, a));
    [Vec3::new(1.0 - s, s, 0.0), Vec3::new(0.0, 1.0 - t, t), Vec3::new(u, 0.0, 1.0 - u)].into_iter().min_by(|x, y| { let d = |w: &Vec3| p.distance_squared(a * w.x + b * w.y + c * w.z); d(x).total_cmp(&d(y)) }).unwrap()
}
impl Raw {
    fn kind(&self, v: usize) -> u32 { (self.col[v][3] as u32 - 2) / 16 }
    fn weights(&self, v: usize) -> [(u32, f32); 3] { let id = self.uv[v][0] as u32; [(id & 63, self.uv[v][1]), (id >> 6 & 63, self.uv1[v][0]), (id >> 12, 1.0 - self.uv[v][1] - self.uv1[v][0])] }
    /// Kumaşın altında kalan deri, üstündeki kumaşla aynı eklemlere bağlanır ve biraz içeri çekilir; yoksa kol
    /// kalkınca ikisi ayrı bükülür ve deri gömlekten çıkar. Böyle köşenin aile payı alanına 1 yazılır (deride
    /// boştur): gölgelendirici onu derinlikte geri iter, kalan küçük çıkıntılar da kumaşın önüne geçemez.
    fn tuck(&mut self) {
        const DEEP: f32 = 0.008;
        let cloth: Vec<u32> = (0..self.pos.len() as u32).filter(|v| self.kind(*v as usize) == 1).collect();
        let mut around = vec![vec![]; self.pos.len()];
        for t in self.idx.chunks_exact(3).filter(|t| self.kind(t[0] as usize) == 1) { for v in t { around[*v as usize].push([t[0] as usize, t[1] as usize, t[2] as usize]); } }
        let (lo, hi) = cloth.iter().fold((Vec3::splat(1e9), Vec3::splat(-1e9)), |b, v| (b.0.min(self.pos[*v as usize]), b.1.max(self.pos[*v as usize])));
        for v in 0..self.pos.len() {
            let (p, n) = (self.pos[v], self.nrm[v]);
            if self.kind(v) != 0 || p.cmplt(lo - 0.01).any() || p.cmpgt(hi + 0.01).any() { continue; }
            // Kenarlardaki iç yüz ters bakar, sayılmaz. Başka uzvun kumaşı da: kol sarkarken el şorta değer.
            let own = self.weights(v);
            let kin = |c: usize| self.weights(c).iter().map(|a| own.iter().filter(|b| b.0 == a.0).map(|b| b.1).sum::<f32>().min(a.1)).sum::<f32>() > 0.2;
            let mut near: Vec<(f32, u32)> = cloth.iter().map(|c| (p.distance_squared(self.pos[*c as usize]), *c)).filter(|c| c.0 < 0.0036 && self.nrm[c.1 as usize].dot(n) > 0.2 && kin(c.1 as usize)).collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            let Some((_, t, w, d, m)) = near.iter().take(8).flat_map(|c| &around[c.1 as usize]).filter_map(|t| {
                let q = t.map(|i| self.pos[i]);
                let m = (q[1] - q[0]).cross(q[2] - q[0]).normalize_or_zero();
                let w = closest(p, q);
                let d = p - (q[0] * w.x + q[1] * w.y + q[2] * w.z);
                (m.dot(n) > 0.2).then_some((d.length_squared(), t, w, d, m))
            }).min_by(|a, b| a.0.total_cmp(&b.0)) else { continue };
            let side = d.dot(m);
            if side > 0.003 || side < -0.05 || (d - m * side).length() > 0.004 { continue; }
            let mut s: Vec<(u32, f32)> = vec![];
            for (i, k) in t.iter().zip(w.to_array()) { for (part, x) in self.weights(*i) { match s.iter_mut().find(|e| e.0 == part) { Some(e) => e.1 += x * k, None => s.push((part, x * k)) } } }
            s.sort_by(|a, b| b.1.total_cmp(&a.1));
            s.resize(3, (s[0].0, 0.0));
            self.uv1[v][1] = 1.0;
            // Koltuk altında kol derisi göğüs kumaşına değer; ona bağlanırsa kol kalkınca araya perde gerilir.
            if s.iter().map(|a| own.iter().filter(|b| b.0 == a.0).map(|b| b.1).sum::<f32>().min(a.1)).sum::<f32>() < 0.6 { continue; }
            let sum: f32 = s.iter().map(|e| e.1).sum();
            self.uv[v] = [(s[0].0 + s[1].0 * 64 + s[2].0 * 4096) as f32, s[0].1 / sum];
            self.uv1[v][0] = s[1].1 / sum;
            self.pos[v] -= m * (DEEP + side).max(0.0);
        }
    }
    fn refine(&mut self) {
        let mut mids: std::collections::HashMap<(u32, u32), u32> = default();
        let old = std::mem::take(&mut self.idx);
        for t in old.chunks_exact(3) {
            // Saç, göz, kaş kartları olduğu gibi kalır.
            if !matches!(self.kind(t[0] as usize), 0 | 1 | 5) { self.idx.extend(t); continue; }
            let m = [0, 1, 2].map(|k| {
                let (a, b) = (t[k].min(t[(k + 1) % 3]), t[k].max(t[(k + 1) % 3]));
                *mids.entry((a, b)).or_insert_with(|| {
                    let (a, b) = (a as usize, b as usize);
                    let (pa, pb, na, nb) = (self.pos[a], self.pos[b], self.nrm[a], self.nrm[b]);
                    let c = (pa + pb) * 0.5;
                    self.pos.push(c - (na * (c - pa).dot(na) + nb * (c - pb).dot(nb)) * 0.375);
                    self.nrm.push((na + nb).normalize_or(na));
                    self.col.push(std::array::from_fn(|i| (self.col[a][i] + self.col[b][i]) * 0.5));
                    let mut w: Vec<(u32, f32)> = vec![];
                    for v in [a, b] {
                        for (i, x) in self.weights(v) {
                            if let Some(e) = w.iter_mut().find(|e| e.0 == i) { e.1 += x } else { w.push((i, x)) }
                        }
                    }
                    w.sort_by(|a, b| b.1.total_cmp(&a.1));
                    w.resize(3, (w[0].0, 0.0));
                    let s: f32 = w.iter().map(|e| e.1).sum();
                    self.uv.push([(w[0].0 + w[1].0 * 64 + w[2].0 * 4096) as f32, w[0].1 / s]);
                    self.uv1.push([w[1].1 / s, (self.uv1[a][1] + self.uv1[b][1]) * 0.5]);
                    self.pos.len() as u32 - 1
                })
            });
            self.idx.extend([t[0], m[0], m[2], m[0], t[1], m[1], m[2], m[1], t[2], m[0], m[1], m[2]]);
        }
    }
    pub fn tris(&self) -> usize { self.idx.len() / 3 }
    pub fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nrm)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, self.uv1)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Gömleğin altındaki deri kumaşa bağlanır; kollar yana kalkınca hiçbir deri üçgeni uzayıp yırtılmaz (şorta
    /// değen el şorta bağlanırsa böyle olurdu).
    #[test]
    fn deri_kumasa_bagli() {
        let names: Vec<String> = evrim_core::body::all(false).iter().find(|b| b.key == "insansi").unwrap().info.parts.iter().map(|p| p.name.clone()).collect();
        let part = |n: &str| names.iter().position(|x| x == n).unwrap() as u32;
        for p in people(&names).unwrap() {
            let o = &p[1];
            let skin: Vec<usize> = (0..o.pos.len()).filter(|v| o.kind(*v) == 0).collect();
            let under: Vec<usize> = skin.iter().copied().filter(|v| o.uv1[*v][1] == 1.0).collect();
            assert!(under.len() > 60 && under.len() * 3 < skin.len(), "{} / {}", under.len(), skin.len());
            assert!(skin.iter().all(|v| o.weights(*v).iter().all(|w| w.1 > -0.01)));
            let (arm, root) = (["ustkol_sol", "onkol_sol", "el_sol"].map(part), Vec3::new(0.0, 0.19, 1.35));
            let up = |v: usize| { let k: f32 = o.weights(v).iter().filter(|w| arm.contains(&w.0)).map(|w| w.1).sum(); o.pos[v].lerp(root + Quat::from_rotation_x(1.6) * (o.pos[v] - root), k) };
            for t in o.idx.chunks_exact(3).filter(|t| o.kind(t[0] as usize) == 0) { for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                let (a, b) = (a as usize, b as usize);
                assert!(up(a).distance(up(b)) < o.pos[a].distance(o.pos[b]) * 1.6 + 0.03, "{:?} {:?} uzadı: {:?} {:?}", o.pos[a], o.pos[b], o.weights(a), o.weights(b));
            } }
        }
    }
    /// Kapalı yüzey: her kenar tam iki üçgende, zıt yönlerde geçer; normaller dışa bakar.
    #[test]
    fn deri_kapali_ve_disa_donuk() {
        let mut p = Piece::new(0.02, |_, _| Paint { rgb: Vec3::ONE, rough: 1.0, tint: 0.0 });
        p.prims = vec![Prim { part: 0, geo: Geo::Cone { a: Vec3::ZERO, b: Vec3::Z * 0.4, ra: 0.1, rb: 0.07 } }, Prim { part: 1, geo: Geo::Ell { c: Vec3::Z * 0.5, q: Quat::IDENTITY, r: Vec3::new(0.12, 0.09, 0.1) } }];
        for lod in 0..LODS {
            let r = build(std::slice::from_ref(&p), &[None, Some(0)], lod);
            let mut e = std::collections::HashMap::new();
            let mut vol = 0.0;
            for t in r.idx.chunks(3) {
                let v = [0, 1, 2].map(|k| r.pos[t[k] as usize]);
                vol += v[0].dot(v[1].cross(v[2])) / 6.0;
                for k in 0..3 { *e.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1; }
            }
            assert!(e.iter().all(|(&(a, b), &n)| n == 1 && e.get(&(b, a)) == Some(&1)), "lod {lod} açık");
            assert!(vol > 0.005, "lod {lod} ters: {vol}");
            assert!(r.uv.iter().zip(&r.uv1).all(|(a, b)| a[1] >= 0.0 && b[0] >= 0.0 && a[1] + b[0] <= 1.001));
        }
    }
}
