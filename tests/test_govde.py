"""İnsan gövdesi: ölçüler, pozlar, temas düzeni ve çizim şeritleri."""
import unittest
from dataclasses import replace

import numpy as np

from evrim.bodies import ORDER, PLANS, place
from evrim.sim import Terrain, World, brain_layout

INSAN = PLANS["insansi"]
SEAT = Terrain(blocks=[(-0.45, 0.12, 0.44)])


class Dur:
    """Beyin yerine geçer: her eklemin hedefini (-1..1) testin yazdığı yerden okur."""
    rate_hz = 0.0

    def __init__(self, n, plan=INSAN):
        self.out = np.zeros((n, len(plan.joints)))

    def __call__(self, x, alive):
        return self.out


def world(n=1, plan=INSAN, **kw):
    kw.setdefault("lethal", ())
    kw.setdefault("min_h", 0)
    g = brain_layout(INSAN).random(1, np.random.default_rng(0))
    w = World(plan, np.repeat(g, n, axis=0), **kw)
    w.brains = Dur(n)
    return w


def command(joint, angle):
    """Servoyu verilen göreli açıya götüren komut."""
    return max(-1.0, min(1.0, angle / joint.hi if angle > 0 else -angle / joint.lo))


def gaps(w, c=0):
    """Eklem uçlarının birbirinden ayrılması (m)."""
    return [(k.a.local_to_world(k.anchor_a) - k.b.local_to_world(k.anchor_b)).length for k in w.cons[c][::3]]


class Ölçüler(unittest.TestCase):
    def test_boy_ve_kütle(self):
        P = INSAN.parts
        self.assertAlmostEqual(sum(p.mass for p in P), 73.0, delta=0.1)
        top = max(max(p.a[1] + p.r, p.b[1] + p.rb) for p in P)
        low = min(min(p.a[1] - p.r, p.b[1] - p.rb) for p in P)
        self.assertAlmostEqual(top - low, 1.75, delta=0.01)

    def test_kütle_merkezi_ve_eylemsizlik(self):
        def inertia(pose):
            at, m = place(INSAN, INSAN.poses[pose]), np.array([p.mass for p in INSAN.parts])
            xy = np.array([a[:2] for a in at])
            com = m @ xy / m.sum()
            return com, sum(p.mass * p.gyr ** 2 for p in INSAN.parts) + m @ ((xy - com) ** 2).sum(1)
        com, ayakta = inertia("ayakta")
        self.assertTrue(0.55 < com[1] / 1.75 < 0.58)          # yetişkin erkekte boyun ~%56'sı
        self.assertTrue(10 < ayakta < 14)                     # kg·m², kollar yanda
        self.assertTrue(3 < inertia("takla")[1] < 5)

    def test_öteki_gövdeler_eski_yoldan_geçer(self):
        for key in ORDER[1:]:
            p = PLANS[key]
            self.assertEqual(p.hinges, p.joints)
            self.assertFalse(p.muscle or p.solid or p.tight or p.poses)
            self.assertFalse(any(q.gyr or q.tone or q.lane or q.r2 for q in p.parts))

    def test_iki_yan_eş(self):
        for tek, çift in (("uylukU", "uylukY"), ("önkolU", "önkolY"), ("parmakU", "parmakY")):
            a, b = (next(p for p in INSAN.parts if p.name == n) for n in (tek, çift))
            self.assertEqual((a.a, a.b, a.mass, a.cm), (b.a, b.b, b.mass, b.cm))
        self.assertTrue(brain_layout(INSAN).mirrored)


class Pozlar(unittest.TestCase):
    def test_pozlar_eklemleri_bozmaz_ve_yere_değer(self):
        for ad, pose in INSAN.poses.items():
            w = world(pose=ad)
            self.assertLess(max(gaps(w)), 1e-6, ad)
            for j in INSAN.hinges:
                self.assertTrue(j.lo - 1e-9 <= pose.joints.get(j.name, 0) <= j.hi + 1e-9, (ad, j.name))
            low = min(s.cache_bb().bottom for sh in w.shapes[0] for s in sh)
            self.assertAlmostEqual(low, 0.02 + pose.height, delta=0.004, msg=ad)

    def test_pozlar_yerinde_kalır(self):
        for ad in ("ayakta", "çömelme", "oturma", "sandalye", "sırtüstü", "yüzüstü"):
            w = world(pose=ad, terrain=SEAT if ad == "sandalye" else None)
            q = INSAN.poses[ad].joints
            w.brains.out[:] = [command(j, q.get(j.name, 0.0)) for j in INSAN.joints]
            a0, y0 = w.torso[0].angle, w.torso[0].position.y
            for _ in range(180):
                w.step()
            self.assertLess(abs(w.torso[0].angle - a0), 0.15, ad)
            self.assertLess(abs(w.torso[0].position.y - y0), 0.05, ad)

    def test_düşme_kuralı_değiştirilebilir(self):
        g = brain_layout(INSAN).random(1, np.random.default_rng(0))
        for kw, sağ in (({}, False), ({"lethal": ()}, False), ({"min_h": 0}, False), ({"lethal": (), "min_h": 0}, True)):
            w = World(INSAN, g, pose="sırtüstü", **kw)
            for _ in range(20):
                w.step()
            self.assertEqual(bool(w.alive[0]), sağ, kw)
        self.assertGreater(w.contacts[0].sum(), 0)

    def test_gövde_uyluğun_içinden_geçmez(self):
        def derinlik(plan):
            w = world(pose="takla", plan=plan)
            w.brains.out[:] = [{"bel": -1, "kalçaU": 1, "kalçaY": 1}.get(j.name, 0) for j in plan.joints]
            for _ in range(20):
                w.step()
            ad = [p.name for p in plan.parts]
            pts = w.shapes[0][ad.index("gövde")][0].shapes_collide(w.shapes[0][ad.index("uylukY")][0]).points
            return -min([p.distance for p in pts], default=0)
        katı, geçirgen = derinlik(INSAN), derinlik(replace(INSAN, solid=[]))
        self.assertLess(katı, 0.06)                           # karın yumuşaktır: tam güçte ~4 cm
        self.assertGreater(geçirgen, katı + 0.03)


class Sağlamlık(unittest.TestCase):
    def test_şiddetli_hedefler(self):
        rng = np.random.default_rng(5)
        w = world(6)
        en = 0.0
        for i in range(900):
            if i % 6 == 0:
                w.brains.out[:] = rng.choice([-1.0, 1.0], w.brains.out.shape)
            w.step()
            en = max(en, max(max(gaps(w, c)) for c in range(w.P)))
        xy = np.array([tuple(b.position) for b in w.flat_bodies])
        self.assertTrue(np.isfinite(xy).all() and w.alive.all())
        self.assertLess(np.abs(xy).max(), 20)
        self.assertLess(en, 0.05)

    def test_kas_gücü_yöne_ve_hıza_bağlı(self):
        w = world()
        k = [j.name for j in INSAN.joints].index("dizY")
        w.brains.out[0, k] = -1                               # dizi bük: 130 N·m'den fazlası yok
        w.step()
        self.assertLessEqual(w.flat_motors[k].max_force, 130)
        self.assertLessEqual(np.abs(w.effort).max(), 1 + 1e-6)


class Şeritler(unittest.TestCase):
    def test_temas_şeritleri(self):
        from evrim.chip_raster import contact_lanes
        lanes = contact_lanes([p for p in INSAN.parts if p.sensor])
        self.assertEqual([n for n, _, _ in lanes], ["ayak uzak", "ayak yakın", "gövde", "dizler", "eller"])
        self.assertEqual(sorted(k for _, ks, _ in lanes for k in ks), list(range(10)))
        for key in ORDER[1:]:
            parts = [p for p in PLANS[key].parts if p.sensor]
            self.assertEqual([ks for _, ks, _ in contact_lanes(parts)], [[k] for k in range(len(parts))])


if __name__ == "__main__":
    unittest.main()
