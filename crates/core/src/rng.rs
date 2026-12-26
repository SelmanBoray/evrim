//! Küçük, taşınabilir rastgele sayı üreteci (xoshiro256++). Dış pakete bağlı değildir: aynı tohum her
//! sürümde aynı diziyi verir.
#[derive(Clone, Debug)]
pub struct Rng { s: [u64; 4] }

pub fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

impl Rng {
    pub fn new(seed: u64) -> Rng {
        let mut z = seed;
        Rng { s: std::array::from_fn(|_| { z = mix(z); z }) }
    }
    /// Tohum ve iki sayıdan bağımsız dizi: iş parçacığı ve sıra fark etmez.
    pub fn of(seed: u64, a: u64, b: u64) -> Rng { Rng::new(mix(mix(mix(seed) ^ a) ^ b)) }
    pub fn next(&mut self) -> u64 {
        let s = &mut self.s;
        let r = s[0].wrapping_add(s[3]).rotate_left(23).wrapping_add(s[0]);
        let t = s[1] << 17;
        s[2] ^= s[0]; s[3] ^= s[1]; s[1] ^= s[2]; s[0] ^= s[3]; s[2] ^= t; s[3] = s[3].rotate_left(45);
        r
    }
    /// 0..1
    pub fn f(&mut self) -> f64 { (self.next() >> 11) as f64 * (1.0 / (1u64 << 53) as f64) }
    pub fn range(&mut self, lo: f64, hi: f64) -> f64 { lo + (hi - lo) * self.f() }
    pub fn below(&mut self, n: usize) -> usize { ((self.next() >> 32) * n as u64 >> 32) as usize }
    pub fn chance(&mut self, p: f64) -> bool { self.f() < p }
    pub fn normal(&mut self) -> f64 { (-2.0 * (1.0 - self.f()).ln()).sqrt() * (std::f64::consts::TAU * self.f()).cos() }
    pub fn state(&self) -> [u64; 4] { self.s }
    pub fn from_state(s: [u64; 4]) -> Rng { Rng { s } }
}
