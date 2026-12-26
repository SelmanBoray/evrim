"""Ekrandaki her spike simülasyondan gelir, simülasyondaki her spike ekrana gider.

Çalıştırma: .venv/bin/python -m unittest discover tests
"""
import os
import sys
import tempfile
import unittest
from unittest import mock

os.environ["SDL_VIDEODRIVER"] = os.environ["SDL_AUDIODRIVER"] = "dummy"
sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import numpy as np
import pygame

from evrim import app as A
from evrim import brain, chip_die
from evrim.bodies import PLANS
from evrim.chip_raster import RowMap
from evrim.chip_tape import SpikeTape, phase_lock, touchdowns
from evrim.genetics import POP, Population
from evrim.sim import World, brain_layout


def shown(raster):
    """Raster yüzeyinden spike'ları geri okur: (tik, nöron), soldan sağa eskiden yeniye."""
    assert raster.fold_t == raster.rows.fold.max() == 1
    px = pygame.surfarray.array3d(raster.ring)[::raster.zoom_t]
    px = np.roll(px, -(raster.head % raster.cols), axis=0)
    first = np.array([np.flatnonzero(raster.rows.src == r)[0] for r in raster.rows.row])
    return (px[:, first] == raster.col.astype(np.uint8)).all(axis=2)


class Screen(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.real_dir = A.SAVE_DIR
        A.SAVE_DIR = tempfile.mkdtemp()
        cls.app = A.App()

    def session(self, key, seed=1):
        """Oturum açar ve o andan sonra simülasyonun ürettiği her rasteri ayrıca toplar."""
        with mock.patch.object(A, "Population", lambda layout: Population(layout, seed)):
            self.app.start(key, True)
        s, truth = self.app.session, []
        w, step = s.view, s.view.step

        def spy():
            step()
            truth.append(w.brains.spikes.copy())
        w.step = spy
        return s, w, truth

    def check(self, s, truth, c):
        r = s.raster
        want = np.concatenate(truth)[:, c]
        self.assertEqual(s.tape.ticks, len(want))
        n = min(len(want), r.span)
        got = shown(r)
        np.testing.assert_array_equal(got[r.span - n:], want[len(want) - n:] > 0)
        self.assertFalse(got[:r.span - n].any())
        np.testing.assert_array_equal(s.tape.last_ticks(c, n), want[len(want) - n:])

    def test_every_speed(self):
        for i in range(len(A.SPEEDS)):
            with self.subTest(hiz=A.SPEEDS[i]):
                s, w, truth = self.session("kanguru")
                s.speed_i, s.selected = i, 0
                for _ in range(8):
                    s.update(1 / 60)
                    if w.done or s.view is not w:
                        break
                    s.draw(self.app.screen, 1 / 60, 0.0)
                    self.check(s, truth, s.selected if s.selected is not None else s.hero)
                self.assertGreater(len(truth), 0)
                self.assertGreater(np.concatenate(truth).sum(), 0)

    def test_slow_motion_and_switching(self):
        s, w, truth = self.session("insansi")
        s.speed_i = 1
        for frame in range(24):
            s.slow = 8 <= frame < 16
            s.selected = (frame // 4) % 3           # seçim değişince geçmiş de doğru yaratığın olmalı
            s.update(1 / 60)
            s.draw(self.app.screen, 1 / 60, 0.0)
            self.check(s, truth, s.selected)
        self.assertEqual(len(truth), 16 * 2 + 2)

    def test_window_is_full_after_switching(self):
        s, w, truth = self.session("tirtil")
        s.speed_i, s.selected = 0, 0
        for step in range(156):
            s.update(1 / 60)
            if step >= 147:                         # 8 ve 9 tiklik adımların her dizilişi
                s.selected = step % 2
                s.draw(self.app.screen, 1 / 60, 0.0)
                self.assertGreater(s.tape.ticks, s.raster.span)
                self.check(s, truth, s.selected)

    def test_new_run_replaces_the_old_picture(self):
        """Silinen kaydın bellekteki yeri yenisine verilebilir; resim yine de yeni kaydın olmalı."""
        s, w, _ = self.session("kanguru")
        r = s.raster
        g = brain_layout(s.plan).random(2, np.random.default_rng(0))
        worlds = [World(s.plan, g[k]) for k in range(2)]
        tape = SpikeTape(worlds[0])
        for _ in range(30):
            worlds[0].step()
            tape.record(worlds[0])
        r.draw(self.app.screen, 0, 0, tape, 0, "", 0.0)
        old = id(tape)
        del tape
        spare = [SpikeTape(worlds[1]) for _ in range(200)]
        tape = next((t for t in spare if id(t) == old), spare[0])
        for _ in range(30):
            worlds[1].step()
            tape.record(worlds[1])
        r.draw(self.app.screen, 0, 0, tape, 0, "", 0.0)
        want = tape.last_ticks(0, tape.ticks)
        np.testing.assert_array_equal(shown(r)[r.span - len(want):], want > 0)

    def test_joint_flashes_belong_to_the_drawn_creature(self):
        s, w, _ = self.session("dortayakli")
        seen, glow = [], s.painter.effort_glow
        s.painter.effort_glow = lambda sc, wo, c, cam, fired=None: (seen.append(list(fired)), glow(sc, wo, c, cam, fired))
        s.speed_i, s.selected = 3, 0
        for _ in range(4):
            s.update(1 / 60)
        s.draw(self.app.screen, 1 / 60, 0.0)
        s.paused = True
        k = int(chip_die.MOTOR_MS / brain.TICK_MS)
        live = np.flatnonzero(w.alive)[:6]          # düşenin eklem ışığı çizilmez
        flashes = {tuple(s.tape.last_ticks(c, k)[:, -8:].sum(0)) for c in live}
        self.assertEqual(len(flashes), 6)           # altı ayrı desen: başkasınınki çizilirse belli olur
        for c in live:
            seen.clear()
            s.selected = c
            s.draw(self.app.screen, 1 / 60, 0.0)
            want = np.minimum(s.tape.last_ticks(c, k)[:, -8:].sum(0) / (k / 2), 1)
            np.testing.assert_allclose(seen, [want])
        s.pop.evolve(np.arange(POP, dtype=float))
        s.start_replay()                            # duraklatılmışken: henüz hiç adım atmamış dünya
        s.draw(self.app.screen, 1 / 60, 0.0)
        self.assertEqual(seen[-1], [0.0] * 8)

    def test_energy_is_called_an_estimate(self):
        said, text = [], chip_die.text
        with mock.patch.object(chip_die, "text", lambda t, *a: (said.append(t), text(t, *a))[1]):
            s, _, _ = self.session("tirtil")
            s.update(1 / 60)
            s.draw(self.app.screen, 1 / 60, 0.0)
        labels = [t for t in said if "enerji" in t]
        self.assertTrue(labels and all("tahmin" in t for t in labels))

    def test_incompatible_save_is_kept(self):
        path = A.save_path("tirtil")
        with mock.patch.object(brain, "TRACE", 0.4):
            Population(brain_layout(PLANS["tirtil"]), seed=0).save(path)
        with open(path, "rb") as f:
            old = f.read()
        for n, fresh in ((1, False), (2, True)):    # devam et ya da sıfırdan başla: ikisinde de silinmez
            with open(path, "wb") as f:
                f.write(old)
            self.app.menu.refresh()
            card = self.app.menu.cards[A.ORDER.index("tirtil")]
            self.assertTrue(card["stale"] and card["save"] is None)
            self.app.start("tirtil", fresh)
            s, name = self.app.session, f"tirtil-eski-{n}.npz"
            self.assertEqual(s.pop.gen, 1)
            self.assertTrue(any(name in m for _, m, _ in s.chron.items))
            self.assertTrue(any(name in b[1] for b in s.banners.q))
            self.assertTrue(s.save())
            with open(os.path.join(A.SAVE_DIR, name), "rb") as f:
                self.assertEqual(f.read(), old)
        self.app.start("tirtil", False)             # yeni kayıt ise olağan biçimde sürer
        self.assertFalse(self.app.session.banners.q)
        with mock.patch.object(A, "set_aside", side_effect=OSError), open(path, "wb") as f:
            f.write(old)
            f.flush()
            self.app.start("tirtil", False)         # taşınamazsa üstüne de yazılmaz
            self.assertFalse(self.app.session.save())
        with open(path, "rb") as f:
            self.assertEqual(f.read(), old)
        os.remove(path)

    def test_counter_matches_raster(self):
        s, w, truth = self.session("tirtil")
        s.speed_i = 3
        for _ in range(5):
            s.update(1 / 60)
        total = np.concatenate(truth).sum(axis=(0, 2))
        self.assertEqual([w.brains.stats(c)["spikes"] for c in range(w.P)], total.tolist())

    def test_old_saves_are_separate(self):
        root = os.path.dirname(os.path.dirname(os.path.abspath(A.__file__)))
        self.assertEqual(self.real_dir, os.path.join(root, "kayitlar", "snn"))


class Pieces(unittest.TestCase):
    def test_contact_is_what_the_brain_sensed(self):
        """Temas nöronu, beynin yerde duyduğu adımda atar, havada duyduğunda susar."""
        for key in ("kanguru", "tirtil"):
            plan = PLANS[key]
            w = World(plan, brain_layout(plan).random(6, np.random.default_rng(4)))
            tape, n_in, landed = SpikeTape(w), w.brains.n_in, 0
            for _ in range(120):
                live = w.alive.copy()
                w.step()
                tape.record(w)
                fired = w.brains.spikes[:, live, n_in - w.ns:n_in].any(axis=0)
                np.testing.assert_array_equal(tape.steps[-1][3][live], fired)
                landed += (fired != (w.contacts[live, :w.ns] > 0)).sum()
            self.assertGreater(landed, 0)           # adım içinde konan ya da kalkan ayak gerçekten oldu

    def test_rows_keep_every_neuron(self):
        for sizes in ([10, 15, 5], [36, 17, 12, 6], [90, 200, 10], [120, 160, 20]):
            for height in (60, 150):
                m = RowMap(sizes, height, 4)
                self.assertLessEqual(m.h, height)
                self.assertEqual(set(m.row), set(m.src) - {-1})
                self.assertLessEqual(np.bincount(m.row).max(), m.fold.max())
                self.assertEqual(len(m.fold), m.n_rows)

    def test_phase_lock(self):
        contact = np.tile(np.r_[np.ones(15, bool), np.zeros(15, bool)], 8)
        contact[40] = False                          # titreme yeni adım sayılmaz
        self.assertEqual(len(touchdowns(contact)), 7)
        spikes = np.zeros((240, 2), int)
        spikes[::30, 0] = 1
        spikes[:, 1] = 1
        strides, phase, lock, n, stance = phase_lock(spikes, contact)
        self.assertEqual(strides, 6)
        self.assertAlmostEqual(lock[0], 1.0)
        self.assertLess(phase[0], 0.05)
        self.assertLess(lock[1], 0.05)
        self.assertGreater(stance[:12].min(), 0.8)
        self.assertEqual(stance[12:].max(), 0)


if __name__ == "__main__":
    unittest.main()
