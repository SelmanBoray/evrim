"""Genom geçerliliği, ayna düzeni, kayıt, kural kimliği ve bit bit aynı tekrar."""
import copy
import inspect
import os
import tempfile
import unittest
from unittest import mock

import numpy as np

from evrim import brain, rules, sim
from evrim.bodies import ORDER, PLANS
from evrim.brain import Brains
from evrim.genetics import POP, Population, peek, set_aside
from evrim.parallel import Evaluator, _eval_chunk
from evrim.sim import Terrain, World, brain_layout


class Genom(unittest.TestCase):
    def test_nesiller_boyunca_geçerli(self):
        rng = np.random.default_rng(3)
        for key in ORDER:
            L = brain_layout(PLANS[key])
            pop = Population(L, seed=5)
            pop.sigma[:] = 3.0
            for _ in range(15):
                self.assertTrue(L.valid(pop.genomes))
                pop.evolve(rng.normal(size=POP), np.ones(POP, bool), rng.random(POP), rng.random(POP))
            self.assertTrue(L.valid(pop.genomes))
            Brains(L, pop.genomes)

    def test_bloklar_genomu_tam_örter(self):
        for key in ORDER:
            L = brain_layout(PLANS[key])
            genler = np.concatenate([np.arange(s, e) for s, e in L.blocks])
            np.testing.assert_array_equal(genler, np.arange(L.size))

    def test_ayna(self):
        for key in ("insansi", "raptor", "dortayakli"):
            L = brain_layout(PLANS[key])
            self.assertTrue(L.mirrored)
            W = Brains(L, L.random(2, np.random.default_rng(0))).W
            post = L.twin[L.n_in:] - L.n_in
            np.testing.assert_array_equal(W, W[:, post][:, :, L.twin[:L.n_in + L.n_hid]])

    def test_uymayan_genom_reddedilir(self):
        L = brain_layout(PLANS["kanguru"])
        with self.assertRaises(ValueError):
            Brains(L, np.random.default_rng(0).normal(size=(1, L.size)))
        g = L.random(1, np.random.default_rng(0)).astype(int)
        g[0, 0] = 400
        with self.assertRaises(ValueError):
            Brains(L, g)


class Seçim(unittest.TestCase):
    def test_bedel_seçimi_etkiler_metreyi_etkilemez(self):
        pop = Population(brain_layout(PLANS["tirtil"]), seed=1)
        dist, price = np.arange(POP, dtype=float) / 10, np.zeros(POP)
        price[-1] = 5.0                                  # en uzağa giden çok pahalı
        ucuz, uzak = pop.genomes[-2].copy(), pop.genomes[-1].copy()
        pop.evolve(dist, np.ones(POP, bool), price, price)
        np.testing.assert_array_equal(pop.genomes[0], ucuz)
        np.testing.assert_array_equal(pop.best_ever["genome"], uzak)
        self.assertEqual(pop.best_ever["fit"], dist[-1])
        self.assertEqual(pop.history[-1]["best"], dist[-1])
        self.assertAlmostEqual(pop.history[-1]["price"], 5.0 / POP)


class Kayıt(unittest.TestCase):
    def test_gidiş_dönüş(self):
        L = brain_layout(PLANS["raptor"])
        pop = Population(L, seed=2)
        pop.evolve(np.arange(POP, dtype=float), np.ones(POP, bool))
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "snn", "raptor.npz")
            pop.save(path)
            q = Population.load(L, path)
            self.assertEqual(peek(L, path), {"gen": 2, "record": POP - 1.0})
        for ad in ("genomes", "sigma", "lineage", "drift", "uid", "base_hue"):
            np.testing.assert_array_equal(getattr(pop, ad), getattr(q, ad))
        np.testing.assert_array_equal(pop.best_ever["genome"], q.best_ever["genome"])
        self.assertEqual((pop.gen, pop.history, pop.next_uid), (q.gen, q.history, q.next_uid))

    def test_eski_tanh_kaydı_reddedilir(self):
        L = brain_layout(PLANS["insansi"])
        for boy in (587, L.size):                        # eski genom boyu ve rastlantıyla aynı boy
            with tempfile.TemporaryDirectory() as d:
                path = os.path.join(d, "insansi.npz")
                np.savez(path, genomes=np.random.default_rng(0).normal(size=(POP, boy)),
                         lineage=np.arange(POP), drift=np.zeros(POP), uid=np.arange(POP),
                         base_hue=np.zeros(POP), best_genome=np.zeros(boy),
                         meta=np.array('{"gen": 3, "best_ever": {"fit": 1.0}}'))
                with self.assertRaises(ValueError):
                    Population.load(L, path)
                self.assertIsNone(peek(L, path))

    def test_başka_gövdenin_kaydı_reddedilir(self):
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "x", "a.npz")
            Population(brain_layout(PLANS["tirtil"]), seed=0).save(path)
            with self.assertRaises(ValueError):
                Population.load(brain_layout(PLANS["raptor"]), path)


    def test_yedek_başka_oyunun_yedeğini_ezmez(self):
        with tempfile.TemporaryDirectory() as d:
            path, bir, iki = (os.path.join(d, ad) for ad in ("a.npz", "a-eski-1.npz", "a-eski-2.npz"))
            with open(path, "w") as f:
                f.write("benim")
            aç = os.open

            def önce_öteki(ad, *a):                  # öteki oyun, tam ad seçilirken aynı adı alır
                if ad == bir and not os.path.exists(bir):
                    with open(bir, "w") as f:
                        f.write("onun")
                return aç(ad, *a)
            with mock.patch.object(os, "open", önce_öteki):
                self.assertEqual(set_aside(path), iki)
            for ad, yazı in ((bir, "onun"), (iki, "benim")):
                with open(ad) as f:
                    self.assertEqual(f.read(), yazı)
            with self.assertRaises(OSError):         # taşınacak kayıt yok: boş yedek kalmaz
                set_aside(path)
            self.assertEqual(sorted(os.listdir(d)), ["a-eski-1.npz", "a-eski-2.npz"])


class Kurallar(unittest.TestCase):
    def kimlik(self, plan=PLANS["kanguru"]):
        return rules.fingerprint(plan)

    def test_kararlı_ve_gövdeye_özgü(self):
        kimlikler = [self.kimlik(PLANS[k]) for k in ORDER]
        self.assertEqual(kimlikler, [self.kimlik(PLANS[k]) for k in ORDER])
        self.assertEqual(len(set(kimlikler)), len(ORDER))

    def test_kural_değişince_değişir(self):
        önce = self.kimlik()
        değişimler = [mock.patch.object(brain, "TRACE", 0.4), mock.patch.object(brain, "OUT_REST", 1480),
                      mock.patch.dict(brain.DECAY, inter=(512, 260)), mock.patch.object(sim, "KP", 13.0),
                      mock.patch.object(sim, "EPISODE", 20.0),
                      mock.patch.object(sim, "YENİ_SABİT", 1, create=True)]      # kimseye haber vermeden eklenen
        duy = sim.World.sense
        değişimler.append(mock.patch.object(sim.World, "sense", lambda w: duy(w) * 0.99))    # sabit değil, kod
        for d in değişimler:
            with d:
                self.assertNotEqual(self.kimlik(), önce)
        self.assertEqual(self.kimlik(), önce)

    def test_gövde_değişince_değişir(self):
        önce = self.kimlik()
        for yap in (lambda p: setattr(p.joints[1], "torque", 321), lambda p: setattr(p.parts[3], "friction", 0.7),
                    lambda p: setattr(p, "min_h", 0.6)):
            p = copy.deepcopy(PLANS["kanguru"])
            yap(p)
            self.assertNotEqual(self.kimlik(p), önce)

    def test_koşuyu_etkilemeyen_kimliğe_girmez(self):
        önce = self.kimlik()
        p = copy.deepcopy(PLANS["kanguru"])
        p.title, p.accent = "Başka", (1, 2, 3)
        self.assertEqual(self.kimlik(p), önce)
        for ad in rules.FREE:
            modül = brain if hasattr(brain, ad) else sim          # listede olmayan bir ad kalmasın
            with mock.patch.object(modül, ad, getattr(modül, ad)):
                pass
        with mock.patch.object(brain, "P_MUT", 0.05), mock.patch.object(sim, "SPIKE_PRICE", 0.02):
            self.assertEqual(self.kimlik(), önce)

    def test_arazinin_biçimi_kimliktedir(self):
        önce, kur = self.kimlik(), sim.Terrain.__init__

        def seyrek(t, *a, **kw):
            kur(t, *a, **kw)
            t.xs = t.xs * 1.1                    # yükseklikler aynı, aralık başka
        with mock.patch.object(sim.Terrain, "__init__", seyrek):
            self.assertNotEqual(self.kimlik(), önce)

    def test_öngerilimin_sınırı_girer_yayılımı_girmez(self):
        önce = self.kimlik()
        for ad, (lo, hi, yayılım) in brain.BIAS.items():
            with mock.patch.dict(brain.BIAS, {ad: (lo, hi, yayılım + 1)}):
                self.assertEqual(self.kimlik(), önce)
            with mock.patch.dict(brain.BIAS, {ad: (lo, hi - 1, yayılım)}):
                self.assertNotEqual(self.kimlik(), önce)

    def test_görevin_kuralı_yalnız_kendi_gövdesinin_kimliğinde(self):
        insan, W = PLANS["insansi"], sim.Walk
        önce, öteki = self.kimlik(insan), self.kimlik()
        self.assertNotEqual(rules.fingerprint(insan, "mesafe"), önce)
        değişimler = [mock.patch.object(W, ad, değer) for ad, değer in (
            ("lag", 0.08), ("min_h", 0.71), ("MAX_LEAN", 59.0), ("PUSH", 0.11), ("PUSHES", 5), ("HOLD", (400.0, 41.0)),
            ("pose", "oturma"), ("lethal", ("baş",)), ("LIFT", 0.11), ("ALIVE", 0.2), ("COST", dict(W.COST, kol=0.4)))]
        değişimler.append(mock.patch.object(sim, "SPIKE_PRICE", 0.02))           # puanın parçası
        değişimler.append(mock.patch.object(W, "YENİ_KURAL", 1, create=True))
        itme, adım = W.before, W.steps
        değişimler.append(mock.patch.object(W, "before", lambda t, w: itme(t, w) if w.t < 10 else None))
        değişimler.append(mock.patch.object(W, "steps", lambda t, w: (adım(t, w), w.tally["yol"].__iadd__(0.01))))
        for d in değişimler:
            with d:
                self.assertNotEqual(self.kimlik(insan), önce)
                self.assertEqual(self.kimlik(), öteki)
        self.assertEqual(self.kimlik(insan), önce)

    def test_geç_ya_da_desteksiz_işleyen_puan_kimliktedir(self):
        insan, W = PLANS["insansi"], sim.Walk
        önce, bedel = self.kimlik(insan), W.price
        with mock.patch.object(W, "price", lambda t, w: bedel(t, w) + (w.support == 0)):
            self.assertNotEqual(self.kimlik(insan), önce)

        class Geç(W):
            def price(self, w):
                return super().price(w) + (w.tally["süre"] > 14)
        self.assertNotEqual(rules.fingerprint(insan, Geç()), önce)
        kaynak = inspect.getsource
        with mock.patch.object(inspect, "getsource", lambda c: kaynak(c).replace("        T = w.tally\n", "        # not\n\n        T = w.tally   # not\n")):
            self.assertEqual(self.kimlik(insan), önce)               # yorum ve boşluk kural değildir

    def test_geçerli_yükseklik_kimliktedir(self):
        insan = copy.deepcopy(PLANS["insansi"])
        önce = self.kimlik(insan)
        insan.min_h -= 0.1                           # Walk kendi yüksekliğini koyar: plandaki hiç kullanılmaz
        self.assertEqual(self.kimlik(insan), önce)
        self.assertNotEqual(rules.fingerprint(insan, "mesafe"), rules.fingerprint(PLANS["insansi"], "mesafe"))

    def test_seçim_ayarı_ve_yeni_görev_kaydı_geçersiz_kılmaz(self):
        önce = [self.kimlik(PLANS[k]) for k in ORDER]

        class Otur(sim.Task):
            pose, min_h, EŞİK = "oturma", 0.3, 2.0
        insan = copy.deepcopy(PLANS["insansi"])
        insan.poses["yeni"] = next(iter(insan.poses.values()))
        self.assertEqual(self.kimlik(insan), önce[ORDER.index("insansi")])
        değişimler = [mock.patch.dict(sim.TASKS, otur=Otur())]
        for ad in rules.TASK_FREE:
            self.assertTrue(hasattr(sim.Walk, ad))
        değişimler += [mock.patch.object(sim.Walk, ad, değer) for ad, değer in (
            ("islands", 2), ("tournament", (5, 3)), ("elite", (2, 2)), ("mutation", (0.3, 0.5)), ("memory", 0.5),
            ("merge", 10), ("cross", (0.1, 0.1)), ("support", 0.5), ("GOOD", 2.0), ("FADE", (5, 0.1)))]
        for d in değişimler:
            with d:
                self.assertEqual([self.kimlik(PLANS[k]) for k in ORDER], önce)

    def test_başka_kuralların_kaydı_reddedilir(self):
        plan = PLANS["tirtil"]
        with tempfile.TemporaryDirectory() as d:
            path = os.path.join(d, "tirtil.npz")
            with mock.patch.object(brain, "TRACE", 0.4):
                Population(brain_layout(plan), seed=0).save(path)
            L = brain_layout(plan)
            with self.assertRaisesRegex(ValueError, "kural"):
                Population.load(L, path)
            self.assertIsNone(peek(L, path))


class Tekrar(unittest.TestCase):
    def test_tek_toplu_ve_işçi_süreç_bit_bit_aynı(self):
        for key, rough in (("dortayakli", False), ("tirtil", True)):
            plan = PLANS[key]
            g = brain_layout(plan).random(10, np.random.default_rng(7))
            toplu = World(plan, g, Terrain(rough, 4)).run()
            self.assertEqual(toplu.shape, (10, 4))
            for c in np.argsort(-toplu[:, 0])[:3]:
                tek = World(plan, g[c], Terrain(rough, 4), events=True).run()
                np.testing.assert_array_equal(tek[0], toplu[c])
            ev = Evaluator(2)
            try:
                np.testing.assert_array_equal(ev.submit(key, g, rough, 4).result(), toplu)
            finally:
                ev.close()
            np.testing.assert_array_equal(_eval_chunk((key, g[3:7], rough, 4)), toplu[3:7])


if __name__ == "__main__":
    unittest.main()
