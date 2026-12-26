"""Gövde insanın yaptıklarını FİZİKSEL olarak yapabiliyor mu?

Buradaki hareketler yalnız testtir, oyunda yer almaz. Her biri, oyunla aynı servolara ve aynı kas
sınırlarına verilen zamanlı eklem hedefleridir; geri besleme yoktur. Tablolar rastgele aramayla
(CEM) bulundu. Satır: saniye, sonra doğuş duruşuna göre radyan: bel, omuz, dirsek, kalça, diz, bilek
(iki yan birlikte). Aradaki anlarda hedef doğrusal geçer.
"""
import math
import unittest

import numpy as np

from evrim.bodies import PLANS
from evrim.sim import CTRL_DT, Terrain
from tests.test_govde import INSAN, command, world

KANAL = ["bel", "omuz", "dirsek", "kalça", "diz", "bilek"]
HAREKET = {
    "takla": [
        (0.000, -0.000, 0.064, -0.134, -0.000, 0.000, 0.000),
        (0.410, -0.187, -0.735, -0.309, 1.548, -1.995, 0.507),
        (0.649, 0.419, 3.119, 1.854, -0.494, 0.079, -0.963),
        (0.679, 0.126, 2.059, 0.039, 1.026, -1.433, -0.911),
        (0.841, -1.161, 0.503, 0.848, 1.797, -2.368, 0.032),
        (1.161, -1.197, 0.885, 0.215, 1.523, -2.176, 0.042),
        (1.295, -1.084, 1.248, -0.084, 0.935, -1.012, 0.452),
        (1.725, -0.220, 0.979, -0.309, 0.415, -0.763, 0.247),
    ],
    "yüzüstü": [
        (0.000, -0.000, 3.031, -0.134, -0.058, 0.093, -0.890),
        (0.542, 0.176, 1.326, 1.526, -0.262, 0.162, 0.131),
        (1.269, 0.243, 0.654, -0.021, 0.422, -0.510, 0.470),
        (1.733, -0.635, 1.000, -0.291, 1.743, -0.705, 0.301),
        (2.302, -1.222, 2.490, -0.309, 2.015, -2.368, 0.507),
        (3.084, -0.974, 0.242, -0.309, 1.199, -1.356, 0.507),
        (3.370, -0.042, 0.162, -0.206, 0.061, -0.009, 0.007),
    ],
    "yer": [
        (0.000, -0.000, 0.064, -0.134, -0.000, 0.000, 0.000),
        (0.739, -0.827, 0.312, -0.309, 1.602, -1.735, 0.383),
        (1.368, -0.960, -0.679, -0.290, 1.628, -2.169, 0.144),
        (1.999, -0.635, -0.482, -0.195, 1.895, -0.890, -0.146),
        (2.965, -0.986, 0.413, 1.105, 1.923, -0.880, -0.230),
        (3.372, -1.105, 1.703, -0.239, 1.631, -2.368, 0.428),
        (3.746, -0.806, 1.583, -0.309, 1.895, -2.368, 0.507),
        (4.631, -0.661, 1.105, -0.309, 0.991, -1.140, 0.343),
        (5.360, -0.108, 0.195, -0.185, -0.084, 0.052, -0.012),
    ],
    "sandalye": [
        (0.000, -0.000, 0.064, -0.134, -0.000, 0.000, 0.000),
        (0.988, -0.737, 1.133, -0.309, 1.361, -1.361, 0.147),
        (1.488, -0.211, 0.143, 0.538, 1.467, -1.532, -0.211),
        (2.002, 0.120, 0.115, 0.875, 1.438, -1.534, -0.141),
        (2.557, -0.785, 1.455, 0.302, 1.699, -1.829, 0.231),
        (3.041, -0.421, 0.593, 0.136, 1.267, -1.171, 0.276),
        (3.708, -0.066, 0.195, -0.190, -0.002, 0.011, -0.010),
    ],
    "zıpla": [
        (0.000, -0.000, 0.064, -0.134, -0.000, 0.000, 0.000),
        (0.130, -0.436, -0.271, -0.126, 1.318, -1.765, 0.507),
        (0.400, 0.423, 2.796, 0.102, -0.171, -0.068, -0.977),
        (0.470, 0.098, 2.729, 0.102, 0.040, 0.008, -0.452),
    ],
    "sırtüstü": [
        (0.000, -0.000, 0.064, -0.169, -0.058, 0.093, -0.541),
        (0.177, -0.768, 2.468, -0.309, 1.567, 0.148, -0.186),
        (0.241, -0.653, 1.791, -0.270, 0.640, 0.162, -0.165),
        (0.506, -0.096, -0.824, 0.262, -0.109, 0.038, -0.206),
        (0.942, -0.661, 0.447, 1.281, 1.877, -0.862, -0.261),
        (1.281, -0.819, -0.630, 1.150, 1.808, -0.710, -0.212),
        (1.690, -1.105, 2.000, -0.197, 1.617, -2.368, 0.507),
        (2.029, -0.948, 1.445, -0.309, 1.836, -2.368, 0.507),
        (2.894, -0.468, 1.089, 0.421, 1.007, -1.087, 0.322),
        (3.654, -0.026, 0.064, -0.134, 0.038, 0.000, 0.000),
    ],
}
AD = [p.name for p in INSAN.parts]
SENSÖR = [p.name for p in INSAN.parts if p.sensor]
AYAK = [k for k, n in enumerate(SENSÖR) if n[:-1] in ("ayak", "parmak")]
BAŞKA = [k for k in range(len(SENSÖR)) if k not in AYAK]


def centre(w):
    """Kütle merkezi, hızı, ona göre eylemsizlik ve açısal momentum."""
    b, m = w.bodies[0], np.array([p.mass for p in INSAN.parts])
    p, v = (np.array([tuple(getattr(x, k)) for x in b]) for k in ("position", "velocity"))
    C, V = m @ p / m.sum(), m @ v / m.sum()
    d, u, i0 = p - C, v - V, np.array([x.moment for x in b])
    I = (i0 + m * (d ** 2).sum(1)).sum()
    return C, V, I, (i0 * [x.angular_velocity for x in b] + m * (d[:, 0] * u[:, 1] - d[:, 1] * u[:, 0])).sum()


def play(ad, seconds, watch=lambda w: None, **kw):
    tab = np.array(HAREKET[ad])
    w = world(**kw)
    while w.t < seconds:
        q = {k: np.interp(w.t, tab[:, 0], tab[:, 1 + i]) for i, k in enumerate(KANAL)}
        w.brains.out[0] = [command(j, q[j.name if j.name == "bel" else j.name[:-1]]) for j in INSAN.joints]
        w.step()
        watch(w)
    return w


class Beceri(unittest.TestCase):
    def ayakta(self, w):
        self.assertGreater(w.bodies[0][AD.index("baş")].position.y, 1.5)
        self.assertLess(abs(w.torso[0].angle), 0.3)
        self.assertFalse(w.contacts[0][BAŞKA].any())

    def test_ayakta_durur(self):
        w = world()
        for _ in range(int(5 / CTRL_DT)):
            w.step()
        self.ayakta(w)

    def test_zıplar(self):
        s = {"top": 0.0, "air": 0, "low": 9.0}

        def watch(w):
            y = centre(w)[0][1]
            s["top"] = max(s["top"], y)
            s["low"] = min(s["low"], y) if s["top"] < 1.05 else s["low"]
            s["air"] += y > 1.0 and not w.contacts[0].any()
        play("zıpla", 1.5, watch)
        self.assertLess(s["low"], 0.85)                       # önce çömelir
        self.assertTrue(0.35 < s["top"] - 1.0 < 0.65, s)      # sporcu bir insan ~0.4-0.6 m
        self.assertGreater(s["air"] * CTRL_DT, 0.45)

    def test_geriye_takla_atıp_ayağa_iner(self):
        s = {"off": None, "land": None, "fell": False, "I": 99.0}

        def watch(w):
            C, V, I, H = centre(w)
            foot, other = w.contacts[0][AYAK].any(), w.contacts[0][BAŞKA].any()
            if s["land"] is None:
                s["fell"] |= bool(other)
                if s["off"] is None and not foot and V[1] > 1:
                    s["off"] = w.t
                    s["H"], s["vy"] = H, V[1]
                elif s["off"] is not None:
                    s["I"] = min(s["I"], I)
                    if foot and w.t > s["off"] + 0.25:
                        s["land"], s["rot"] = w.t, w.torso[0].angle
        play("takla", 1.5, watch)
        self.assertFalse(s["fell"])
        self.assertIsNotNone(s["land"])
        self.assertGreater(s["rot"], 0.85 * 2 * math.pi)
        self.assertTrue(25 < s["H"] < 60, s)                  # kg·m²/s
        self.assertLess(s["I"], 5.0)

    def test_yere_ve_sandalyeye_oturup_kalkar(self):
        for ad, an, son, arazi in (("yer", (2.2, 3.0), 7.0, None),
                                   ("sandalye", (1.6, 2.2), 5.2, Terrain(blocks=[(-0.75, -0.16, 0.44)]))):
            otur = []

            def watch(w):
                if an[0] < w.t < an[1]:
                    otur.append(w.contacts[0][SENSÖR.index("leğen")] > 0 and abs(w.torso[0].angle) < 0.7)
            w = play(ad, son, watch, terrain=arazi)
            self.assertGreater(np.mean(otur), 0.8, ad)
            self.ayakta(w)

    def test_yatarken_kalkar(self):
        for ad, son in (("yüzüstü", 4.8), ("sırtüstü", 5.4)):
            if ad in HAREKET:
                self.ayakta(play(ad, son, pose=ad))


if __name__ == "__main__":
    unittest.main()
