//! Atımlı beyin: Intel Loihi 1 nöron modelinin tamsayı benzetimi (Davies ve ark. 2018, IEEE Micro,
//! doi 10.1109/MM.2018.112130359; güncelleme kuralı Lava ve Brian2Loihi'den). Gerçek çipte çalışmaz.
//!
//! * t tikinde çıkan atım hedefe t+1'de ulaşır. Tik süresi (TICK_MS) bizim seçimimizdir.
//! * u ve v işaretli 24 bittir (u taşınca başa sarar, v doyar):
//!   u ← u·(4096-δu)/4096 + Σ J·atım,  v ← v·(4096-δv)/4096 + u + öngerilim; kalan sıfıra doğru yuvarlanır.
//!   v > eşik olunca nöron atar, v sıfırlanır ve dinlenme boyunca sıfırda kalır (u işlemeyi sürdürür).
//! * Ağırlık w işaretli 8 bit; J = 2w · 2^(6+e), e kaynak ve hedef öbeğine ortaktır. 0 ağırlık yer tutmaz.
//! * Nöronlar arasında yalnız 0/1 atım dolaşır. Sürekli sayılar yalnız çipin dışında, sınırdadır.
//!
//! Nöron sırası: girdi | tempo, halka, ara (gizli) | motor (çıktı). Tempo nöronu öngerilimle dolar, her
//! atımı halkadaki jetonu bir ileri taşır: 16 atım bir adım devridir. Motor dinlenmede 8 tikte bir
//! atar (0 komutu); susma -1, iki katı +1.
use crate::rng::Rng;


pub const TICK_MS: f64 = 2.0;
/// Kontrol adımı başına 25/3 tik (60 Hz × 2 ms): 8, 8, 9, ...
const TICKS: (u64, u64) = (25, 3);
pub const W_LO: i16 = -128;
pub const W_HI: i16 = 127;
const V_MAX: i32 = (1 << 23) - 1;
const BIAS_MAX: i32 = 4095;
// çekirdek sınırları (Loihi 1)
pub const CORE_NEURONS: usize = 1024;
pub const CORE_SYN_BYTES: usize = 128 * 1024;
pub const CORE_AXONS: usize = 4096;
pub const SYN_BYTES: usize = 2;
// Davies 2018'e atfedilen değerler, birincil kaynaktan doğrulanmadı: sonuç bir tahmindir.
pub const SYNOP_J: f64 = 23.6e-12;
pub const UPDATE_J: f64 = 81e-12;

pub const RING: usize = 16;
pub const THETA: i32 = 1024 << 6;
const IN_DIV: i32 = 2;
const OUT_REST: i32 = 1500;
const BIAS_SHIFT: i32 = 3;
const RING_EXP: i32 = 9;
const W_STEP: i32 = 77;

/// İlk beyinlerin ağırlıkları yayılımın bu katıdır: gövde kendi duruşuyla ayakta başlar, adım oradan evrilir.
/// Büyük ağırlıklı rastgele beyin bir saniyede düşer ve seçilime gösterecek bir şeyi olmaz.
const INIT: f64 = 0.3;

/// Nöron kuralları dışında kalan, beynin sınırındaki seçimler.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Plan {
    /// Kanal başına aynı girdiyi alan motor nöronu sayısı ve öngerilimlerinin yayılımı: tek nöronun atım
    /// aralığı tam sayı tik olduğundan basamaklıdır; hafif farklı nöronların ortalaması ince ayarlanır.
    pub pool: usize, pub spread: f64,
    /// Çözücü süzgecinin bir kontrol adımındaki payı.
    pub trace: f64,
    /// Halka aynada yarım devir ileri mi (iki yan ters evrede). Değilse iki yan aynı anda.
    pub half_turn: bool,
    /// Halkanın doğal hızı (Hz) verilirse tempo onun yarısı ile bir buçuk katı arasında evrilir.
    pub hz: Option<f64>,
    /// Baştaki bu kadar algı, işaretli bir büyüklüğün + ve - kanal çiftleridir.
    pub pairs: usize,
}
/// Python uygulamasının planı: beynin bit bit kanıtı bununla koşar.
pub const CLASSIC: Plan = Plan { pool: 1, spread: 0.0, trace: 0.5, half_turn: true, hz: None, pairs: 0 };

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum G { In, Tempo, Ring, Inter, Out }
/// (δu, δv) ve dinlenme tiki.
const fn neuron(g: G) -> (i32, i32, i32) {
    match g { G::Tempo => (4096, 32, 1), G::Ring => (4096, 0, 1), G::Inter => (512, 256, 2), _ => (512, 256, 1) }
}
/// J = w · 2^üs; çipteki karşılığı e = üs - 7.
const fn exponent(pre: G, post: G) -> i32 {
    match (pre, post) {
        (G::In, G::Tempo) => 5, (G::In, G::Inter) => 4, (G::In, G::Out) => 6,
        (G::Ring, G::Inter) => 8, (G::Ring, G::Out) => 9,
        (G::Inter, G::Inter) => 6, (G::Inter, G::Out) => 7,
        (_, G::Ring) => RING_EXP,
        _ => 0,
    }
}

/// Halkayı saniyede hz kez döndüren tempo öngerilimi mantisi.
pub fn tempo_gene(hz: f64) -> f64 {
    let (_, dv, rest) = neuron(G::Tempo);
    let n = 1000.0 / (hz * RING as f64 * TICK_MS) - rest as f64;
    let leak = dv as f64 / 4096.0;
    THETA as f64 * leak / (1.0 - (1.0 - leak).powf(n)) / (1 << BIAS_SHIFT) as f64
}
pub fn ticks_between(step: u64) -> u64 { (step + 1) * TICKS.0 / TICKS.1 - step * TICKS.0 / TICKS.1 }

/// Bir genin türü ve sınırları.
#[derive(Clone, Copy, Debug)]
pub struct Gene { pub pre: Option<G>, pub post: G, pub lo: i16, pub hi: i16, pub spread: f32, pub density: f32 }

/// Genomun çip ağına açılımı. Eşi olan gövdelerde beynin yarısı genomdadır, öteki yarı aynasıdır;
/// halkada ayna yarım devir ileridir: iki yan aynı işi ters evrede yapar.
#[derive(Clone, Debug)]
pub struct Layout {
    /// n_out: çıktı kanalı; kanal başına plan.pool nöron vardır.
    pub n_in: usize, pub inter: usize, pub n_out: usize, pub mirrored: bool, pub plan: Plan,
    pub twin: Vec<usize>, pub genes: Vec<Gene>,
    /// [hedef * n_pre + kaynak] ve [hedef] -> gen, usize::MAX: yok
    gmap: Vec<usize>, bmap: Vec<usize>,
    /// Çaprazlama öbekleri: bir nöronun gelen sinapsları ve öngerilimi.
    pub blocks: Vec<(usize, usize)>,
}
const NONE: usize = usize::MAX;

impl Layout {
    pub fn new(twin_in: &[usize], twin_out: &[usize], inter: usize) -> Layout { Self::with(twin_in, twin_out, inter, CLASSIC) }
    pub fn with(twin_in: &[usize], twin_out: &[usize], inter: usize, plan: Plan) -> Layout {
        let (n_in, n_out, nh) = (twin_in.len(), twin_out.len(), 1 + RING + inter);
        let (n, n_pre, n_post) = (n_in + nh + n_out, n_in + nh, nh + n_out);
        let mirrored = twin_out.iter().enumerate().any(|(i, &t)| i != t);
        let (ring, int, out) = (n_in + 1, n_in + 1 + RING, n_in + nh);
        let mut twin: Vec<usize> = (0..n).collect();
        if mirrored {
            twin[..n_in].copy_from_slice(twin_in);
            for i in 0..RING { twin[ring + i] = ring + (i + if plan.half_turn { RING / 2 } else { 0 }) % RING; }
            for i in 0..inter { twin[int + i] = int + (i + inter / 2) % inter; }
            for i in 0..n_out { twin[out + i] = out + twin_out[i]; }
        }
        let bias = |post: G| match post {
            G::Tempo => { let (lo, hi) = plan.hz.map_or((0.4, 4.0), |f| (0.5 * f, 1.5 * f)); (tempo_gene(lo) as i16, tempo_gene(hi) as i16, 100.0) }
            G::Inter => (-2000, 2000, 400.0),
            _ => (-2500, 2500, 250.0),
        };
        let weight = |pre: G, post: G| match (pre, post) {
            (G::In, G::Tempo) => (20.0, 0.1), (G::In, G::Out) => (30.0, 0.25), (G::Inter, G::Out) => (30.0, 0.5),
            (G::Ring, _) => (40.0, 1.0), _ => (40.0, 0.25),
        };
        let (mut gmap, mut bmap, mut genes, mut blocks) = (vec![NONE; n_post * n_pre], vec![NONE; n_post], vec![], vec![]);
        for post in std::iter::once(n_in).chain(int..n) {
            let g = if post == n_in { G::Tempo } else if post < out { G::Inter } else { G::Out };
            if twin[post] < post { continue; }                 // aynası zaten yazıldı
            let start = genes.len();
            for pre in 0..n_pre {
                let p = if pre < n_in { G::In } else if pre < ring { G::Tempo } else if pre < int { G::Ring } else { G::Inter };
                if p == G::Tempo || (g == G::Tempo && p != G::In) { continue; }
                if twin[post] == post && twin[pre] < pre { continue; }   // orta hat nöronu iki yanı eşit dinler
                gmap[(post - n_in) * n_pre + pre] = genes.len();
                gmap[(twin[post] - n_in) * n_pre + twin[pre]] = genes.len();
                let (spread, density) = weight(p, g);
                genes.push(Gene { pre: Some(p), post: g, lo: W_LO, hi: W_HI, spread, density });
            }
            bmap[post - n_in] = genes.len();
            bmap[twin[post] - n_in] = genes.len();
            let (lo, hi, spread) = bias(g);
            genes.push(Gene { pre: None, post: g, lo, hi, spread, density: 1.0 });
            blocks.push((start, genes.len()));
        }
        Layout { n_in, inter, n_out, mirrored, plan, twin, genes, gmap, bmap, blocks }
    }
    pub fn size(&self) -> usize { self.genes.len() }
    pub fn n_hid(&self) -> usize { 1 + RING + self.inter }
    pub fn neurons(&self) -> usize { self.n_hid() + self.n_out * self.plan.pool }
    pub fn tempo(&self) -> usize { self.bmap[0] }
    pub fn valid(&self, g: &[i16]) -> bool { g.len() == self.size() && g.iter().zip(&self.genes).all(|(x, k)| (k.lo..=k.hi).contains(x)) }
    pub fn round(&self, x: &[f32]) -> Vec<i16> { x.iter().zip(&self.genes).map(|(x, k)| x.round_ties_even().clamp(k.lo as f32, k.hi as f32) as i16).collect() }
    /// Gürültüye beynin yapısını verir, büyüklüğünü değiştirmez: halkada komşu evreler benzer (yumuşak hareket),
    /// bir algının + ve - kanalları çoğunlukla ters (işaretli, doğrusal refleks) oynar.
    pub fn shape(&self, e: &mut [f32]) {
        let (wide, anti) = (2.5f32, 0.9f32);
        for &(from, to) in &self.blocks {
            let kind = |i: usize| self.genes[i].pre;
            {
                let ring: Vec<usize> = (from..to).filter(|i| kind(*i) == Some(G::Ring)).collect();
                let (n, old) = (ring.len(), ring.iter().map(|i| e[*i]).collect::<Vec<_>>());
                let k: Vec<f32> = (0..n).map(|d| { let d = d.min(n - d) as f32; (-0.5 * (d / wide) * (d / wide)).exp() }).collect();
                let norm = k.iter().map(|x| x * x).sum::<f32>().sqrt();
                for (a, i) in ring.iter().enumerate() { e[*i] = (0..n).map(|b| k[(a + n - b) % n] * old[b]).sum::<f32>() / norm; }
            }
            // yan eşi olan hedefte bütün algılar sırayla durur; orta hat hedefinde işaretliler teke iner
            if kind(from + 2 * self.plan.pairs) == Some(G::In) && self.senses(from, to) == self.n_in {
                for p in 0..self.plan.pairs { let (a, b) = (from + 2 * p, from + 2 * p + 1); e[b] = -anti * e[a] + (1.0 - anti * anti).sqrt() * e[b]; }
            }
        }
    }
    fn senses(&self, from: usize, to: usize) -> usize { (from..to).filter(|i| self.genes[*i].pre == Some(G::In)).count() }
    /// Rastgele seyrek beyin; tek bir kazanç, sakinden taşkına çeşitlilik verir.
    pub fn random(&self, rng: &mut Rng) -> Vec<i16> {
        let gain = INIT * (0.4 * rng.normal()).exp();
        let mut e: Vec<f32> = self.genes.iter().map(|_| rng.normal() as f32).collect();
        self.shape(&mut e);
        let mut x: Vec<f32> = self.genes.iter().zip(&e).map(|(k, e)| {
            let v = *e as f64 * k.spread as f64 * if k.pre.is_some() { gain } else { INIT };
            if k.pre == Some(G::Ring) || rng.chance(k.density as f64) { v as f32 } else { 0.0 }
        }).collect();
        let (lo, hi) = self.plan.hz.map_or((0.7, 3.0), |f| (0.7 * f, 1.4 * f));
        x[self.tempo()] = tempo_gene(rng.range(lo.ln(), hi.ln()).exp()) as f32;
        self.round(&x)
    }
}

/// Girdisiz motor nöronunun atım aralığı (tik): bir tik dinlenir, sonra eşiği aşana dek dolar.
fn rest_period(mantissa: i32) -> f64 {
    let (_, dv, rest) = neuron(G::Out);
    let (mut v, mut n) = (0, 0);
    while v <= THETA { v = decay(v, 4096 - dv) + (mantissa << BIAS_SHIFT); n += 1; if n > 1000 { break; } }
    (n + rest) as f64
}

/// Bir beynin çipteki sabitleri ve durumu. Durum yalnız tamsayıdır.
#[derive(Clone)]
pub struct Brain {
    pub n_in: usize, pub n_hid: usize, pub n_out: usize,
    /// J: [kaynak * hedef sayısı + hedef]
    charge: Vec<i32>,
    fan_out: Vec<u32>, bias: Vec<i32>, keep_u: Vec<i32>, keep_v: Vec<i32>, ref_len: Vec<i32>,
    v_in: Vec<i32>, drive: Vec<i32>, pub u: Vec<i32>, pub v: Vec<i32>, refr: Vec<i32>, fired: Vec<i32>,
    /// Önceki tikte atan kaynaklar.
    events: Vec<u32>,
    pub trace: Vec<f64>, pub out: Vec<f64>,
    step_no: u64, pool: usize, decode: f64, trace_rate: f64,
    count: Vec<u32>,
    pub n_syn: usize, pub spikes: u64, pub body_spikes: u64, pub synops: u64, pub ticks: u64,
    due: u64,
}

impl Brain {
    pub fn new(l: &Layout, genome: &[i16]) -> Brain {
        assert!(l.valid(genome), "genom bu beynin sınırlarına uymuyor");
        let (ni, nh, np) = (l.n_in, l.n_hid(), l.neurons());
        let n_pre = ni + nh;
        let pool = l.plan.pool;
        let channel = |n: usize| if n < nh { n } else { nh + (n - nh) / pool };          // nöron -> gen haritasındaki hedef
        let group = |n: usize| if n < ni { G::In } else if n == ni { G::Tempo } else if n <= ni + RING { G::Ring } else if n < n_pre { G::Inter } else { G::Out };
        let mut w = vec![0i32; n_pre * np];
        for post in 0..np { for pre in 0..n_pre {
            let g = l.gmap[channel(post) * n_pre + pre];
            if g != NONE { w[pre * np + post] = genome[g] as i32; }
        } }
        for a in 0..RING {
            w[ni * np + 1 + a] = W_STEP;
            // Atan halka nöronu, ardılı dışındakilerin tempodan aldığı yükü geri alır: yük yalnız ardılda kalır.
            for b in 0..RING { if b != a && b != (a + 1) % RING { w[(ni + 1 + a) * np + 1 + b] = -W_STEP; } }
        }
        let fan_out: Vec<u32> = (0..n_pre).map(|p| w[p * np..][..np].iter().filter(|x| **x != 0).count() as u32).collect();
        for pre in 0..n_pre { for post in 0..np { w[pre * np + post] <<= exponent(group(pre), group(ni + post)); } }
        let k: Vec<_> = (0..np).map(|n| neuron(group(ni + n))).collect();
        let rest: Vec<i32> = (0..pool).map(|k| (OUT_REST as f64 * (1.0 + l.plan.spread * ((2 * k + 1) as f64 / pool as f64 - 1.0))).round() as i32).collect();
        let bias = (0..np).map(|n| {
            let c = channel(n);
            let m = if l.bmap[c] == NONE { 0 } else { genome[l.bmap[c]] as i32 } + if n >= nh { rest[(n - nh) % pool] } else { 0 };
            m.clamp(-BIAS_MAX, BIAS_MAX) << BIAS_SHIFT
        }).collect();
        let mut b = Brain {
            n_in: ni, n_hid: nh, n_out: l.n_out, charge: w, n_syn: fan_out.iter().sum::<u32>() as usize, fan_out, bias,
            keep_u: k.iter().map(|k| 4096 - k.0).collect(), keep_v: k.iter().map(|k| 4096 - k.1).collect(), ref_len: k.iter().map(|k| k.2).collect(),
            v_in: vec![0; ni], drive: vec![0; ni], u: vec![0; np], v: vec![0; np], refr: vec![0; np], fired: vec![0; np], events: Vec::with_capacity(n_pre),
            trace: vec![1.0; l.n_out], out: vec![0.0; l.n_out], step_no: 0, pool, trace_rate: l.plan.trace,
            decode: pool as f64 / rest.iter().map(|m| 1.0 / rest_period(*m)).sum::<f64>(), count: vec![0; ni + np],
            spikes: 0, body_spikes: 0, synops: 0, ticks: 0, due: 0,
        };
        b.reset();
        b
    }
    pub fn reset(&mut self) {
        for x in [&mut self.v_in, &mut self.u, &mut self.v, &mut self.refr] { x.fill(0); }
        self.v[1] = W_STEP << RING_EXP;                          // jeton ilk halka nöronunda
        self.events.clear();
        self.trace.fill(1.0);
        self.out.fill(0.0);
        (self.step_no, self.spikes, self.body_spikes, self.synops, self.ticks, self.due) = (0, 0, 0, 0, 0, 0);
    }
    /// x: algı şiddetleri 0..1. Bir kontrol adımı kadar tik koşar; `log` verilirse her tikin 0/1 satırını ekler.
    pub fn control(&mut self, x: &[f64], mut log: Option<&mut Vec<Vec<u8>>>) -> &[f64] {
        let (ni, n_pre) = (self.n_in, self.n_in + self.n_hid);
        let t = ticks_between(self.step_no);
        self.step_no += 1;
        for (d, x) in self.drive.iter_mut().zip(x) { *d = (x.clamp(0.0, 1.0) * (THETA / IN_DIV) as f64).round_ties_even() as i32; }
        self.count.fill(0);
        for _ in 0..t {
            self.synops += self.due;                             // geçen tikin atımları şimdi hedefe ulaşıyor
            tick(self);
            self.events.clear();
            self.due = 0;
            for i in 0..ni {                                     // kodlayıcı: eşiği her aşışta bir atım, artan saklanır
                self.v_in[i] += self.drive[i];
                if self.v_in[i] >= THETA { self.v_in[i] -= THETA; self.events.push(i as u32); }
            }
            for (i, f) in self.fired[..self.n_hid].iter().enumerate() { if *f != 0 { self.events.push((ni + i) as u32); } }
            for &e in &self.events { self.count[e as usize] += 1; self.due += self.fan_out[e as usize] as u64; }
            for (c, f) in self.count[n_pre..].iter_mut().zip(&self.fired[self.n_hid..]) { *c += (*f != 0) as u32; }
            if let Some(log) = log.as_deref_mut() {
                let mut row = vec![0u8; self.count.len()];
                for &e in &self.events { row[e as usize] = 1; }
                for (r, f) in row[ni..].iter_mut().zip(&self.fired) { *r = (*f != 0) as u8; }
                log.push(row);
            }
        }
        let total = |c: &[u32]| c.iter().sum::<u32>() as u64;
        self.spikes += total(&self.count);
        self.body_spikes += total(&self.count[ni..]);
        self.ticks += t;
        for i in 0..self.n_out {                                 // çözücü: atım sıklığı / dinlenme sıklığı izi
            let spikes = self.count[n_pre + i * self.pool..][..self.pool].iter().sum::<u32>() as f64;
            self.trace[i] += self.trace_rate * (spikes * (self.decode / (t as f64 * self.pool as f64)) - self.trace[i]);
            self.out[i] = (self.trace[i] - 1.0).clamp(-1.0, 1.0);
        }
        &self.out
    }
    pub fn rate_hz(&self) -> f64 { self.body_spikes as f64 / (self.ticks.max(1) as f64 * TICK_MS / 1000.0 * (self.n_hid + self.n_out * self.pool) as f64) }
    /// Tahmin: yalnız sinaps işlemi ve nöron güncellemesi.
    pub fn energy_j(&self) -> f64 { self.synops as f64 * SYNOP_J + (self.ticks * (self.n_hid + self.n_out * self.pool) as u64) as f64 * UPDATE_J }
    /// Beynin sığması için gereken çekirdek sayısı.
    pub fn cores(&self) -> usize {
        (self.n_hid + self.n_out * self.pool).div_ceil(CORE_NEURONS).max((self.n_syn * SYN_BYTES).div_ceil(CORE_SYN_BYTES)).max((self.n_in + self.n_hid).div_ceil(CORE_AXONS))
    }
}

fn tick(b: &mut Brain) {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") { return unsafe { tick_avx2(b) }; }
    tick_any(b)
}
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
unsafe fn tick_avx2(b: &mut Brain) { tick_any(b) }

/// x · keep / 4096, sıfıra doğru yuvarlanmış; |x| < 2^24 ve keep <= 4096 için ara sonuç 32 bite sığar.
#[inline(always)]
fn decay(x: i32, keep: i32) -> i32 {
    let (a, s) = (x.abs(), x >> 31);
    (((a >> 12) * keep + ((a & 4095) * keep >> 12)) ^ s) - s
}
/// Bütün nöronların bir tiki. Yalnız tamsayı: vektör genişliği sonucu değiştirmez.
#[inline(always)]
fn tick_any(b: &mut Brain) {
    let n = b.u.len();
    let (u, v, refr, fired) = (&mut b.u[..n], &mut b.v[..n], &mut b.refr[..n], &mut b.fired[..n]);
    let (ku, kv, bias, len) = (&b.keep_u[..n], &b.keep_v[..n], &b.bias[..n], &b.ref_len[..n]);
    for i in 0..n { u[i] = decay(u[i], ku[i]); }
    for &e in &b.events {
        let row = &b.charge[e as usize * n..][..n];
        for i in 0..n { u[i] = u[i].wrapping_add(row[i]); }
    }
    for i in 0..n {
        u[i] = (u[i] << 8) >> 8;                                 // 24 bitte başa sarar
        let x = (decay(v[i], kv[i]) + u[i] + bias[i]).clamp(-V_MAX, V_MAX);
        let x = if refr[i] == 0 { x } else { 0 };                // dinlenen nöron sıfırda tutulur
        let f = -((x > THETA) as i32);
        v[i] = x & !f;
        fired[i] = f;
        refr[i] = (refr[i] - 1).max(0) + (f & len[i]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Denklemi tek tek nöron ve sinaps üzerinden 64 bitle işleyen yalın kod. u'nun sarması ve v'nin
    /// doyması için yükler çipin 21 bit sınırına kadar büyütülür.
    #[test]
    fn plain_loop_matches_at_the_limits() {
        let l = Layout::new(&[1, 0, 2, 4, 3], &[1, 0, 2], 4);
        let mut rng = Rng::new(5);
        let (mut wraps, mut full) = (0, 0);
        for round in 0..30 {
            let g: Vec<i16> = l.genes.iter().map(|k| k.lo + rng.below((k.hi - k.lo) as usize + 1) as i16).collect();
            let mut b = Brain::new(&l, &g);
            if round % 2 == 1 { for c in &mut b.charge { *c = rng.range(-1048576.0, 1048575.0) as i32; } }
            if round % 3 == 2 { b.keep_u.fill(4096); }
            let n = b.u.len();
            let (mut u, mut v, mut r) = (vec![0i64; n], vec![0i64; n], vec![0i64; n]);
            v[1] = (W_STEP as i64) << RING_EXP;
            let mut pre = vec![0u8; b.count.len()];
            for _ in 0..60 {
                let x: Vec<f64> = (0..5).map(|_| rng.f() * 1.2).collect();
                let mut log = vec![];
                b.control(&x, Some(&mut log));
                for row in log {
                    let mut now = vec![0u8; pre.len()];
                    now[..5].copy_from_slice(&row[..5]);
                    for i in 0..n {
                        let cut = |x: i64, k: i32| (x.abs() * k as i64 >> 12) * x.signum();
                        let sum = cut(u[i], b.keep_u[i]) + (0..b.n_in + b.n_hid).filter(|p| pre[*p] == 1).map(|p| b.charge[p * n + i] as i64).sum::<i64>();
                        u[i] = (sum + (1 << 23)).rem_euclid(1 << 24) - (1 << 23);
                        wraps += (u[i] != sum) as u32;
                        let raw = cut(v[i], b.keep_v[i]) + u[i] + b.bias[i] as i64;
                        v[i] = raw.clamp(-V_MAX as i64, V_MAX as i64);
                        full += (v[i] != raw) as u32;
                        if r[i] > 0 { v[i] = 0; r[i] -= 1; }
                        else if v[i] > THETA as i64 { v[i] = 0; r[i] = b.ref_len[i] as i64; now[5 + i] = 1; }
                    }
                    assert_eq!(now, row);
                    pre = now;
                }
                assert!(u.iter().zip(&b.u).all(|(a, b)| *a == *b as i64) && v.iter().zip(&b.v).all(|(a, b)| *a == *b as i64));
            }
        }
        assert!(wraps > 100 && full > 100, "sınırlar denenmedi: {wraps} {full}");
    }

    #[test]
    fn ring_carries_one_token_at_the_asked_rate() {
        let l = Layout::new(&[0], &[1, 0], 2);
        for hz in [0.5, 1.0, 2.0, 3.0] {
            let mut g = vec![0; l.size()];
            g[l.tempo()] = tempo_gene(hz).round() as i16;
            let (mut b, mut log) = (Brain::new(&l, &g), vec![]);
            for _ in 0..600 { b.control(&[0.0], Some(&mut log)); }
            let hits: Vec<usize> = log.iter().flat_map(|r| { let on: Vec<_> = (0..RING).filter(|i| r[2 + i] == 1).collect(); assert!(on.len() <= 1); on }).collect();
            assert!(hits.windows(2).all(|w| (w[0] + 1) % RING == w[1]));
            assert!((hits.len() as f64 / RING as f64 / 10.0 - hz).abs() < 0.08 * hz);
        }
    }
}
