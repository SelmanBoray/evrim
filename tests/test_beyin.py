"""Çip kuralları: tamsayı durum, 8 bit ağırlık, 0/1 atım, dinlenme, sayaç tutarlılığı."""
import unittest

import numpy as np

from evrim import brain as B
from evrim.bodies import ORDER, PLANS
from evrim.sim import brain_layout, input_groups


def koştur(key, P=6, steps=40, seed=0, şiddet=0.6):
    """Rastgele algıyla koşan beyinler; bütün kontrol adımlarının atım dökümü birleşik döner."""
    rng = np.random.default_rng(seed)
    L = brain_layout(PLANS[key])
    b = B.Brains(L, L.random(P, rng))
    x = np.clip(rng.normal(0, şiddet, (P, L.n_in)), 0, 1)
    dökümler = []
    for _ in range(steps):
        b(x)
        dökümler.append(b.spikes)
    return L, b, np.concatenate(dökümler)


class Çip(unittest.TestCase):
    def test_durum_tamsayı_ve_24_bit(self):
        for key in ORDER:
            _, b, _ = koştur(key)
            for durum in (b.u, b.v_int, b.ref, b.bias, b.W, b._charge):
                self.assertTrue(np.issubdtype(durum.dtype, np.integer))
            for durum in (b.u, b.v_int):
                self.assertLessEqual(np.abs(durum).max(), 2 ** 23)

    def test_akım_taşınca_sarar_zar_doyar(self):
        L = brain_layout(PLANS["tirtil"])
        b = B.Brains(L, np.zeros((1, L.size), np.int16) + (np.arange(L.size) == L.bmap[0]) * 500)
        b.keep_u[:] = 4096
        b.u[0, -1], b.u[0, -2] = 2 ** 23 - 1, -2 ** 23
        b._charge[0, 0, -1] = 1                          # bir atım u'yu sınırdan geçirir
        b._events = (np.array([0]), np.array([0]))
        b(np.zeros((1, L.n_in)))
        self.assertEqual(b.u[0, -1], -2 ** 23)
        self.assertGreaterEqual(b.v_int[0, -2], -(2 ** 23 - 1))

    def test_ağırlık_ve_yük_aralığı(self):
        for key in ORDER:
            L, b, _ = koştur(key, steps=1)
            for c in range(b.P):
                pre, post, w = b.synapses(c)
                self.assertTrue((w != 0).all() and w.min() >= -128 and w.max() <= 127)
                self.assertTrue((pre < b.n_in + b.n_hid).all() and (post >= b.n_in).all())
            self.assertLess(np.abs(b._charge).max(), 2 ** 20)          # J 21 bit
            self.assertLessEqual(np.abs(b.bias >> B.BIAS_SHIFT).max(), 4095)
        for hedefler in B.EXP.values():                                # e = üs - 7, -8..7
            self.assertTrue(all(-8 <= e - 7 <= 7 for e in hedefler.values()))

    def test_atımlar_ikili(self):
        L, b, s = koştur("raptor")
        self.assertEqual(s.dtype, np.uint8)
        self.assertEqual(s.shape[1:], (b.P, b.n_in + b.n_hid + b.n_out))
        self.assertTrue(set(np.unique(s)) <= {0, 1})
        self.assertGreater(s.sum(), 0)

    def test_dinlenme(self):
        for key in ORDER:
            L, b, s = koştur(key, steps=80, şiddet=1.0)
            body = s[:, :, L.n_in:]
            for n in range(body.shape[2]):
                r = int(b.ref_len[n])
                for k in range(1, r + 1):
                    self.assertFalse((body[k:, :, n] & body[:-k, :, n]).any(), f"{key} nöron {n}")

    def test_sayaçlar_döküm_ve_sinapslarla_tutarlı(self):
        L, b, s = koştur("dortayakli")
        for c in range(b.P):
            pre, _, _ = b.synapses(c)
            fan = np.bincount(pre, minlength=L.n)
            st = b.stats(c)
            self.assertEqual(st["ticks"], len(s))
            self.assertEqual(st["spikes"], s[:, c].sum())
            # son tikte çıkan atımlar henüz hiçbir sinapsa ulaşmadı
            self.assertEqual(st["synops"], (s[:-1, c].sum(axis=0) * fan).sum())
            body = b.n_hid + b.n_out
            süre = len(s) * B.TICK_MS / 1000
            self.assertAlmostEqual(st["rate_hz"], s[:, c, L.n_in:].sum() / body / süre)
            self.assertAlmostEqual(st["energy_j"], st["synops"] * B.ENERGY_J["synop"]
                                   + len(s) * body * B.ENERGY_J["update"])

    def test_ölenin_son_atımları_sayılmaz(self):
        rng = np.random.default_rng(2)
        L = brain_layout(PLANS["dortayakli"])
        b, x = B.Brains(L, L.random(2, rng)), rng.random((2, L.n_in))
        s = []
        for k in range(20):
            b(x, [True, k < 12])
            s.append(b.spikes)
        s = np.concatenate(s)
        for c, tik in ((0, len(s)), (1, B._TICKS[0] * 12 // B._TICKS[1])):
            pre, _, _ = b.synapses(c)
            fan = np.bincount(pre, minlength=L.n)
            self.assertGreater((s[tik - 1, c] * fan).sum(), 0)
            self.assertEqual(b.stats(c)["synops"], (s[:tik - 1, c].sum(axis=0) * fan).sum())

    def test_ölünce_durum_donar(self):
        rng = np.random.default_rng(3)
        L = brain_layout(PLANS["insansi"])
        g, x = L.random(4, rng), rng.random((40, 4, L.n_in)) * 0.6
        b, tek = B.Brains(L, g), B.Brains(L, g[1])
        durum = ("v_in", "u", "v_int", "ref", "trace", "out", "n_spikes", "n_body", "n_synops", "n_ticks")
        for k in range(40):
            b(x[k], np.array([True, k < 15, True, k < 25]))
            if k < 15:
                tek(x[k, 1:2])
            else:
                self.assertFalse(b.spikes[:, 1].any())
            for ad in durum:                         # ölen, yalnız koşup o adımda duran beyinle aynı kalır
                np.testing.assert_array_equal(getattr(b, ad)[1], getattr(tek, ad)[0], ad)
        hepsi = B.Brains(L, g)
        for k in range(40):
            hepsi(x[k])
        for ad in durum:                             # yaşayanlar başkasının ölümünden etkilenmez
            np.testing.assert_array_equal(getattr(b, ad)[[0, 2]], getattr(hepsi, ad)[[0, 2]], ad)

    def test_başvuru_nöronuyla_aynı(self):
        """Toplu kod, denklemi tek tek nöron ve sinaps üzerinden işleyen yalın kodla bit bit aynıdır."""
        L, b, s = koştur("kanguru", P=1, steps=25)
        J = [[int(j) for j in row] for row in b._charge[0]]
        kes = lambda x, keep: (abs(x) * keep >> 12) * (1 if x >= 0 else -1)
        N = L.n_hid + L.n_out
        u, v, ref = [0] * N, [0] * N, [0] * N
        v[1] = B.W_STEP << B.RING_EXP
        önce = np.zeros(L.n, int)
        for t in range(len(s)):
            gelen = np.nonzero(önce[:L.n_in + L.n_hid])[0]
            şimdi = np.zeros(L.n, int)
            şimdi[:L.n_in] = s[t, 0, :L.n_in]
            for n in range(N):
                u[n] = kes(u[n], int(b.keep_u[n])) + sum(J[p][n] for p in gelen)
                v[n] = kes(v[n], int(b.keep_v[n])) + u[n] + int(b.bias[0, n])
                if ref[n]:
                    v[n], ref[n] = 0, ref[n] - 1
                elif v[n] > B.THETA:
                    v[n], ref[n], şimdi[L.n_in + n] = 0, int(b.ref_len[n]), 1
            np.testing.assert_array_equal(şimdi, s[t, 0])
            önce = şimdi
        self.assertEqual(u, b.u[0].tolist())
        self.assertEqual(v, b.v_int[0].tolist())

    def test_halka_tek_jeton_taşır(self):
        L = brain_layout(PLANS["insansi"])
        for hz in (0.5, 1.0, 2.0, 3.0):
            g = np.zeros((1, L.size), np.int16)
            g[:, L.bmap[0]] = round(float(B.tempo_gene(hz)))
            b = B.Brains(L, g)
            s = []
            for _ in range(600):
                b(np.zeros((1, L.n_in)))
                s.append(b.spikes[:, 0, L.ring])
            s = np.concatenate(s)
            self.assertLessEqual(s.sum(axis=1).max(), 1)
            sıra = np.nonzero(s)[1]
            self.assertTrue((np.diff(sıra) % B.RING == 1).all())
            self.assertAlmostEqual(len(sıra) / B.RING / 10, hz, delta=0.08 * hz)

    def test_dinlenen_motor_doğuş_pozu(self):
        L = brain_layout(PLANS["tirtil"])
        g = np.zeros((1, L.size), np.int16)
        g[:, L.bmap[0]] = 500
        b = B.Brains(L, g)
        out = np.array([b(np.zeros((1, L.n_in)))[0] for _ in range(300)])
        self.assertLess(np.abs(out[60:].mean(axis=0)).max(), 0.02)

    def test_sözleşme(self):
        for key in ORDER:
            plan = PLANS[key]
            L, b, _ = koştur(key, P=3, steps=2)
            self.assertEqual(sum(n for _, n in input_groups(plan)), b.n_in)
            self.assertEqual(b.n_out, len(plan.joints))
            self.assertEqual(b.v.shape, (3, b.n_hid + b.n_out))
            self.assertEqual(b.out.shape, (3, b.n_out))
            self.assertLessEqual(np.abs(b.out).max(), 1)
            use = b.chip_usage()
            self.assertEqual(use["cores"], 1)
            self.assertEqual(use["synapses"], max(len(b.synapses(c)[0]) for c in range(3)))
            self.assertIsNone(B.Brains(L, L.random(1, np.random.default_rng(1))).spikes)


if __name__ == "__main__":
    unittest.main()
