"""İnsansının yürüyüş görevi: ölçüt, düşme, destek, adalar ve bit bit aynı tekrar."""
import os
import tempfile
import unittest

import numpy as np

from evrim.bodies import PLANS, Pose
from evrim.genetics import POP, Population
from evrim.parallel import _eval_chunk
from evrim.sim import SPIKE_PRICE, TASKS, Terrain, Walk, World, brain_layout, task_of

INSAN = PLANS["insansi"]


def genomes(n, seed=0):
    return brain_layout(INSAN).random(n, np.random.default_rng(seed))


def kısa(w, adım=90):
    for _ in range(adım):
        w.step()
    return w


class Görev(unittest.TestCase):
    def test_kimin_görevi_ne(self):
        self.assertIsInstance(task_of(INSAN), Walk)
        for key in ("raptor", "dortayakli", "kanguru", "tirtil"):
            self.assertIs(task_of(PLANS[key]), TASKS["mesafe"])
        self.assertIs(World(INSAN, genomes(1), lethal=(), min_h=0).task, TASKS["mesafe"])

    def test_öteki_gövdelerin_bedeli_yalnız_atım(self):
        plan = PLANS["raptor"]
        r = kısa(World(plan, brain_layout(plan).random(6, np.random.default_rng(1)))).result()
        np.testing.assert_array_equal(r[:, 2], SPIKE_PRICE * r[:, 3])

    def test_eğilen_düşmüş_sayılır(self):
        for eğim, sağ in ((0.0, True), (1.2, False)):         # 1.2 rad = 69°
            w = World(INSAN, genomes(1), task="yürüyüş", lethal=(), pose=Pose(eğim, {}))
            w.step()
            self.assertEqual(bool(w.alive[0]), sağ)

    def test_puan(self):
        """Aynı yol: adımsız ya da kasılarak gidilen daha az eder; puan kazancı aşamaz."""
        w = World(INSAN, genomes(3), task="yürüyüş")
        t = w.tally
        w.dist[:] = 10.0
        t["yol"][:] = 10.0, 10.0, 4.0
        t["süre"][:] = 15.0
        t["kol"][:] = 0, 30, 0
        puan = w.result()[:, 0] - w.result()[:, 2]
        self.assertAlmostEqual(puan[0], 10 + 15 * Walk.ALIVE)
        self.assertTrue(puan[0] > puan[1] > 0 and puan[0] > puan[2] > 0)

    def adımlar(self, *olaylar):
        """steps()'i elle yürütür. olay: (uzak bileğin önde oluşu, yüksekte oluşu, hangi ayaklar yerde, yol)."""
        w = World(INSAN, genomes(1), task="yürüyüş")
        for önde, yüksek, yerde, yol in olaylar:
            for (n, q), (x, y) in zip(w.ankles, ((önde, 1 + yüksek), (0.0, 1.0))):
                b = w.bodies[0][n]
                b.angle = 0.0
                b.position = (x - q[0], y - q[1])
            w.contacts[:] = 0
            for t, k in zip("UY", w.touch):
                w.contacts[0, k[0]] = t in yerde
            w.since += yol
            w.task.steps(w)
        return w.tally["yol"][0] / (1 - Walk.BASE), int(w.tally["adım"][0])

    def test_yol_adımla_sayılır(self):
        L, S = Walk.LIFT, Walk.STRIDE
        başla = [(-0.2, 0.0, "UY", 0.0)]
        geç = lambda h, s: [(-0.01, h, "Y", 0.3), (0.01, h, "Y", 0.1), (s, 0.0, "UY", 0.2)]
        for h, s, yol in ((L, S, 0.6), (L / 2, S, 0.3), (L, S / 2, 0.3), (0.0, S, 0.0), (-L, S, 0.0)):
            m, n = self.adımlar(*başla, *geç(h, s))
            self.assertAlmostEqual(m, yol)
            self.assertEqual(n, 2)                              # ilk basış yalnız başlangıçtır
        # hep aynı bacak önde: geçiş yok, yol sayılmaz
        m, n = self.adımlar((0.1, 0.0, "UY", 0.0), *[(0.5, L, "Y", 0.3), (0.5, 0.0, "UY", 0.3), (0.1, 0.0, "UY", 0.3)] * 3)
        self.assertEqual((m, n), (0.0, 1))

    def test_bilek_ancak_diz_bükülünce_yükselir(self):
        """Düz bacak ötekini geçerken bilekler aynı yüksekliktedir; bükülen diz bileği LIFT kadar kaldırır."""
        for diz, yeter in ((0.0, False), (-1.1, True)):
            w = World(INSAN, genomes(1), task="yürüyüş", lethal=(), pose=Pose(0.0, {"dizU": diz, "kalçaU": -diz / 2}))
            uzak, yakın = (w.bodies[0][n].local_to_world(q) for n, q in w.ankles)
            self.assertLess(abs(uzak.x - yakın.x), 0.05)
            self.assertEqual(uzak.y - yakın.y > Walk.LIFT, yeter)

    def test_destek_tutar(self):
        g = np.zeros((1, brain_layout(INSAN).size), np.int16)
        g[:, brain_layout(INSAN).bmap[0]] = 500                # hiçbir şey hissetmeyen beyin
        serbest, tutulan = World(INSAN, g), World(INSAN, g, support=1.0)
        while not (serbest.done and tutulan.done):
            serbest.step()
            tutulan.step()
        self.assertGreater(tutulan.t, 1.5 * serbest.t)


class Tekrar(unittest.TestCase):
    def test_tek_toplu_ve_izleme_aynı(self):
        """İzleme (events=True), turbo (_eval_chunk) ve şampiyonun tek başına tekrarı."""
        g = genomes(8, 7)
        for rough, destek in ((False, 0.4), (True, 0.0)):
            izle = World(INSAN, g, Terrain(rough, 9), events=True, support=destek).run()
            np.testing.assert_array_equal(np.concatenate(
                [_eval_chunk(("insansi", p, rough, 9, destek)) for p in (g[:3], g[3:])]), izle)
            c = int(np.argmax(izle[:, 0] - izle[:, 2]))
            np.testing.assert_array_equal(World(INSAN, g[c], Terrain(rough, 9), support=destek).run()[0], izle[c])

    def test_itmeler_nesile_bağlı(self):
        a, b, c = (World(INSAN, genomes(1), Terrain(False, s)).pushes for s in (5, 5, 6))
        self.assertEqual(a, b)
        self.assertNotEqual(a, c)


class Evrim(unittest.TestCase):
    def nesil(self, pop, dist, price, ayakta):
        pop.evolve(dist, np.arange(POP) < ayakta, price, np.zeros(POP))

    def test_şampiyon_en_iyi_yürüyen(self):
        pop = Population(brain_layout(INSAN), seed=1)
        dist, price = np.zeros(POP), np.zeros(POP)
        dist[3], price[3] = 20.0, 15.0                        # uzağa gitti ama kötü yürüdü
        dist[7], price[7] = 12.0, 2.0
        iyi = pop.genomes[7].copy()
        self.nesil(pop, dist, price, 50)
        np.testing.assert_array_equal(pop.best_ever["genome"], iyi)
        self.assertEqual((pop.best_ever["fit"], pop.history[-1]["best"]), (12.0, 12.0))

    def test_destek_yürüyenlerle_azalır(self):
        many, step = Walk.FADE
        sonraki = lambda destek, iyi: Walk().next_support(destek, np.where(np.arange(POP) < iyi, Walk.GOOD, 0.0))
        self.assertEqual(sonraki(0.5, many - 1), 0.5)
        self.assertAlmostEqual(sonraki(0.5, many), 0.5 - step)
        self.assertEqual(sonraki(step / 2, many), 0.0)
        self.assertEqual(sonraki(0.0, 0), 0.0)                          # biten destek dönmez

    def test_toplu_düşüş_iyi_soyu_silmez(self):
        pop = Population(brain_layout(INSAN), seed=4)
        puan = np.zeros(POP)
        puan[5] = 10.0
        soy = pop.lineage[5]
        self.nesil(pop, puan, np.zeros(POP), 0)
        kalan = (pop.lineage == soy).sum()
        rng = np.random.default_rng(0)
        self.nesil(pop, rng.uniform(0, 0.2, POP), np.zeros(POP), 0)      # herkes düştü
        self.assertGreater((pop.lineage == soy).sum(), kalan)

    def test_mutasyon_destekle_seyrekleşir(self):
        def değişen(destek):
            pop = Population(brain_layout(INSAN), seed=3)
            pop.genomes[:] = pop.genomes[0]
            önce, pop.support = pop.genomes[0].copy(), destek
            self.nesil(pop, np.zeros(POP), np.zeros(POP), 0)
            return (pop.genomes != önce).mean()
        self.assertGreater(değişen(1.0), 2 * değişen(0.0))
        self.assertGreater(değişen(0.0), 0)

    def test_desteksiz_şampiyon_desteklileri_siler(self):
        pop = Population(brain_layout(INSAN), seed=1)
        self.assertEqual(pop.support, 1.0)
        yarı = np.full(POP, 5.0)
        self.nesil(pop, yarı, yarı, POP)
        self.assertEqual(pop.support, 1.0)                    # ayaktalar ama yürüyen yok: destek sürer
        while pop.support:
            önce = pop.support
            self.nesil(pop, yarı, np.zeros(POP), POP)
            self.assertLess(pop.support, önce)
        self.assertGreater(pop.best_ever["support"], 0)
        self.nesil(pop, yarı / 2, np.zeros(POP), 0)
        self.assertEqual((pop.best_ever["support"], pop.best_ever["fit"], pop.support), (0, 2.5, 0))

    def test_adalar_karışmaz(self):
        pop = Population(brain_layout(INSAN), seed=1)
        rng, n = np.random.default_rng(0), Walk.islands
        ada = np.arange(POP) * n // POP
        for _ in range(4):
            self.nesil(pop, rng.normal(size=POP), np.zeros(POP), 0)
            np.testing.assert_array_equal(ada[pop.lineage], ada)
        pop.gen = Walk.merge
        self.nesil(pop, np.arange(POP, dtype=float), np.zeros(POP), 0)
        self.assertTrue((ada[pop.lineage] != ada).any())

    def test_destek_kaydedilir(self):
        L = brain_layout(INSAN)
        pop = Population(L, seed=2)
        self.nesil(pop, np.arange(POP, dtype=float), np.zeros(POP), POP)
        with tempfile.TemporaryDirectory() as d:
            pop.save(os.path.join(d, "a.npz"))
            q = Population.load(L, os.path.join(d, "a.npz"))
        self.assertEqual((q.support, q.best_ever["support"]), (pop.support, 1.0))
        np.testing.assert_array_equal(q.merit, pop.merit)


if __name__ == "__main__":
    unittest.main()
