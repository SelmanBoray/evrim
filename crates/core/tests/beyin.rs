//! Beyin, eski Python uygulamasıyla bit bit aynı: atımlar, u, v, komut ve sayaçlar (vektor.py üretti).
use evrim_core::brain::{Brain, Layout, ticks_between};

struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> &'a [u8] { let (a, b) = self.0.split_at(n); self.0 = b; a }
    fn u32(&mut self) -> usize { u32::from_le_bytes(self.take(4).try_into().unwrap()) as usize }
    fn u64(&mut self) -> u64 { u64::from_le_bytes(self.take(8).try_into().unwrap()) }
}

#[test]
fn matches_python_bit_by_bit() {
    let file = include_bytes!("beyin_vektor.bin");
    let mut b = Bytes(file);
    let cases = b.u32();
    assert!(cases >= 15);
    for case in 0..cases {
        let [n_in, n_out, inter, size, steps] = std::array::from_fn(|_| b.u32());
        let twin: Vec<usize> = (0..n_in + n_out).map(|_| b.u32()).collect();
        let l = Layout::new(&twin[..n_in], &twin[n_in..], inter);
        assert_eq!(l.size(), size, "gen haritası, örnek {case}");
        let genome: Vec<i16> = (0..size).map(|_| i16::from_le_bytes(b.take(2).try_into().unwrap())).collect();
        let x: Vec<f64> = (0..steps * n_in).map(|_| f32::from_le_bytes(b.take(4).try_into().unwrap()) as f64).collect();
        let ticks: u64 = (0..steps as u64).map(ticks_between).sum();
        let n = n_in + l.neurons();
        let bits = b.take((ticks as usize * n).div_ceil(8));
        let (mut brain, mut log) = (Brain::new(&l, &genome), vec![]);
        for k in 0..steps { brain.control(&x[k * n_in..][..n_in], Some(&mut log)); }
        assert_eq!(log.len() as u64, ticks);
        for (t, row) in log.iter().enumerate() { for (i, s) in row.iter().enumerate() {
            let k = t * n + i;
            assert_eq!(*s, bits[k / 8] >> (7 - k % 8) & 1, "örnek {case}, tik {t}, nöron {i}");
        } }
        for state in [&brain.u, &brain.v] { for s in state { assert_eq!(*s, i32::from_le_bytes(b.take(4).try_into().unwrap()), "durum, örnek {case}"); } }
        for o in &brain.out { assert_eq!(o.to_bits(), b.u64(), "komut, örnek {case}"); }
        assert_eq!([brain.spikes, brain.synops, brain.ticks, brain.body_spikes], std::array::from_fn(|_| b.u64()), "sayaçlar, örnek {case}");
        assert_eq!(brain.cores(), 1);
    }
    assert!(b.0.is_empty());
}
