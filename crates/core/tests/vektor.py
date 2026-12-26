"""Eski Python beyninden (evrim/brain.py) sınama vektörü üretir: python -B crates/core/tests/vektor.py
Biçim, hepsi küçük uçlu: u32 örnek sayısı; örnek başına u32 n_in, n_out, ara, gen, adım; u32 eşler; i16 genom;
f32 algı[adım, n_in]; adım adım u8 atım[tik, n]; i32 u, v; f64 out; u64 spikes, synops, ticks, body."""
import struct, sys, pathlib
import numpy as np
sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[3]))
from evrim import brain as B
from evrim.bodies import PLANS
from evrim.sim import brain_layout

rng, out, cases = np.random.default_rng(7), [], 0
peak = 0
for key, steps in (("insansi", 60), ("kanguru", 40), ("tirtil", 40)):
    L = brain_layout(PLANS[key])
    G = [L.random(1, rng)[0], L.random(1, rng)[0], L.hi, L.lo, rng.integers(L.lo, L.hi + 1)]
    for g in G:
        g = np.asarray(g, np.int16)
        b = B.Brains(L, g[None])
        x = np.clip(rng.normal(0.2, 0.6, (steps, L.n_in)), 0, 1).astype("<f4")
        rows = []
        for k in range(steps):
            b(x[k:k + 1].astype(float))
            rows.append(b.spikes[:, 0])
            peak = max(peak, int(np.abs(b.v_int).max()))
        n0 = L.n_in
        out.append(struct.pack("<5I", L.n_in, L.n_out, B.INTER, L.size, steps))
        out.append(np.concatenate([L.twin[:n0], L.twin[L.outs] - L.outs.start]).astype("<u4").tobytes())
        out += [g.astype("<i2").tobytes(), x.tobytes(), np.packbits(np.concatenate(rows)).tobytes()]
        out += [b.u[0].astype("<i4").tobytes(), b.v_int[0].astype("<i4").tobytes(), b.out[0].astype("<f8").tobytes()]
        out.append(struct.pack("<4Q", int(b.n_spikes[0]), int(b.n_synops[0]), int(b.n_ticks[0]), int(b.n_body[0])))
        cases += 1
p = pathlib.Path(__file__).with_name("beyin_vektor.bin")
p.write_bytes(struct.pack("<I", cases) + b"".join(out))
print(cases, "örnek", p.stat().st_size, "bayt; en büyük |v|", peak, "sınır", B.V_MAX)
