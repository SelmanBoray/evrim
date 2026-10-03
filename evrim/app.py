"""EVRİM — ana uygulama: menü, izleme modu, turbo modu, şampiyon tekrarı."""
import math
import os
import time
import warnings

import numpy as np
import pygame

from . import hud
from .bodies import ORDER, PLANS
from .genetics import POP, Population, peek
from .hud import DIM, GOLD, MINT
from .render import (Backdrop, Camera, CreaturePainter, GroundPainter, Particles, Trail,
                     hsv, spaced, text)
from .sim import EPISODE, Terrain, World, brain_layout, input_groups
from .ui import H, S, W, px

SAVE_DIR = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "kayitlar")
SPEEDS = [1, 2, 4, 8, 0]          # 0 = sınırsız
MILESTONES = [5, 10, 20, 30, 50, 75, 100, 150, 200]
PANEL_X = W - px(392)
PANEL_W = px(372)


def save_path(key):
    return os.path.join(SAVE_DIR, f"{key}.npz")


# ═══════════════════════════════════ OTURUM ═══════════════════════════════════
class Session:
    def __init__(self, app, key, fresh):
        self.app = app
        self.key = key
        self.plan = PLANS[key]
        self.layout = brain_layout(self.plan)
        self.chron = hud.Chronicle()
        self.mode = "watch"
        self.lethal = any(p.lethal for p in self.plan.parts)
        self.pop = None
        if not fresh and os.path.exists(save_path(key)):
            try:
                self.pop = Population.load(self.layout, save_path(key))
                self.chron.add(self.pop.gen, f"Kayıttan devam ediliyor: nesil {self.pop.gen}.", MINT)
                for h in self.pop.history:      # kronik dönüm noktalarını tekrar tetiklemesin
                    self._mark_seen(h)
            except Exception as e:      # bozuk/uyumsuz kayıt: sıfırdan
                print("kayıt yüklenemedi:", e)
        if self.pop is None:
            self.pop = Population(self.layout)
            self.chron.add(1, f"{POP} rastgele beyin doğdu. Hiçbiri yürümeyi bilmiyor.", MINT)

        self.painter = CreaturePainter(self.plan)
        self.brainview = hud.BrainView(PANEL_W, px(270), self.plan, input_groups(self.plan))
        self.graph = hud.Graph(PANEL_W, px(180))
        self.banners = hud.Banners()
        self.parts = Particles()
        self.trail = Trail()
        self.cam = Camera(W, H)
        self.ghost = pygame.Surface((W, H), pygame.SRCALPHA)
        self.fx = pygame.Surface((W, H), pygame.SRCALPHA)

        self.speed_i = 0
        self.paused = False
        self.rough = bool(self.pop.best_ever and self.pop.best_ever.get("rough"))
        self.free_cam = False
        self.drag = None
        self.selected = None
        self.hero = None
        self.batch = None
        self.want_watch = False
        self.gen_rate = 0.0
        self.last_gen_t = time.time()
        self.snapshot = None
        self.replay = None
        self.replay_end = 0.0
        self.show_help = False
        self.world = None
        self.start_watch()

    # ── görünüm dünyası ──
    def set_view(self, world, hues, names, label):
        self.view, self.vhues, self.vnames, self.vlabel = world, list(hues), list(names), label
        self.selected, self.hero = None, None
        self.trail.clear()

    def start_watch(self):
        pop = self.pop
        self.world = World(self.plan, pop.genomes, Terrain(self.rough, pop.gen), events=True)
        self.world_rough = self.rough
        self.set_view(self.world, [pop.hue(i) for i in range(POP)], [pop.name(i) for i in range(POP)],
                      f"Nesil {pop.gen} canlı değerlendiriliyor")

    def start_showcase(self):
        s = self.snapshot
        if s is None:
            return
        w = World(self.plan, s["genomes"], Terrain(s["rough"], s["gen"]), events=True)
        self.set_view(w, s["hues"], s["names"], f"Nesil {s['gen']}'in en iyi 6'sı · tekrar")

    def start_replay(self):
        be = self.pop.best_ever
        if not be:
            self.banners.push("HENÜZ ŞAMPİYON YOK", "önce bir nesil tamamlanmalı", DIM, 1.6)
            return
        w = World(self.plan, be["genome"][None, :], Terrain(be.get("rough", False), be["gen"]), events=True)
        self.replay = (self.view, self.vhues, self.vnames, self.vlabel)
        self.set_view(w, [be["hue"]], [be["name"]],
                      f"ŞAMPİYON · {be['name']} · nesil {be['gen']} · {be['fit']:.1f} m")
        self.replay_end = 0.0

    def stop_replay(self):
        if self.replay:
            v, h, n, l = self.replay
            self.replay = None
            self.set_view(v, h, n, l)
            if self.mode == "turbo":
                self.start_showcase()

    # ── nesil bitişi ──
    def finish_generation(self, dist, alive):
        pop = self.pop
        prev = pop.best_ever["fit"] if pop.best_ever else -1e9
        top = np.argsort(-dist)[:6]
        self.snapshot = {"genomes": pop.genomes[top].copy(), "hues": [pop.hue(i) for i in top],
                         "names": [pop.name(i) for i in top], "gen": pop.gen, "rough": self.world_rough}
        pop.evolve(dist, alive)
        h = pop.history[-1]
        h["rough"] = self.world_rough
        if pop.best_ever["gen"] == h["gen"]:
            pop.best_ever["rough"] = self.world_rough
        turbo = self.mode == "turbo"
        now = time.time()
        self.gen_rate = 0.8 * self.gen_rate + 0.2 / max(1e-3, now - self.last_gen_t) if self.gen_rate else \
            1.0 / max(1e-3, now - self.last_gen_t)
        self.last_gen_t = now

        if h["best"] > prev + 1e-9 and h["gen"] > 1:
            self.chron.add(h["gen"], f"Yeni rekor {h['best']:.1f} m · {h['top_name']}", GOLD)
            if not turbo:
                self.banners.push("YENİ REKOR!", f"{h['top_name']}  ·  {h['best']:.1f} m", GOLD, 3.2)
                self.confetti()
        elif not turbo:
            self.banners.push(f"NESİL {h['gen']} TAMAM",
                              f"en iyi {h['best']:.1f} m  ·  ortalama {h['mean']:.1f} m", MINT, 2.4)
        self._events(h, announce=True)
        if not turbo or h["gen"] % 10 == 0:
            self.save()

    def _mark_seen(self, h):
        self._events(h, announce=False)

    def _events(self, h, announce):
        g, ch = h["gen"], self.chron
        before = len(ch.items)
        for m in MILESTONES:
            if h["best"] >= m:
                ch.add(g, f"İlk kez {m} metre aşıldı!", (255, 230, 150), key=("m", m))
                if announce and len(ch.items) > before and self.mode == "turbo":
                    self.banners.push(f"{m} METRE!", f"nesil {g} · {h['top_name']}", GOLD, 2.2)
                before = len(ch.items)
        if self.lethal and h.get("survivors", -1) > 0:
            ch.add(g, "İlk kez biri 15 saniye boyunca düşmeden kaldı.", (170, 230, 255), key="s1")
            if h["survivors"] >= POP // 2:
                ch.add(g, "Popülasyonun yarısı artık ayakta kalabiliyor.", (170, 230, 255), key="s50")
        for n in (48, 24, 12, 6, 3):
            if h["lineages"] <= n:
                ch.add(g, f"Aile sayısı {h['lineages']}'e düştü; zayıf soylar silindi.", (200, 190, 255),
                       key=("l", n))
        if h["lineages"] == 1:
            sur = h["top_name"].split(" #")[0]
            ch.add(g, f"{sur} soyu tüm popülasyonu ele geçirdi.", (255, 160, 200), key="mono")

    def confetti(self):
        x, y = self.cam.x, self.cam.y + 1.6
        for k in range(6):
            col = hsv(k / 6, 0.6, 1.0)
            self.parts.spawn(x + (k - 2.5) * 0.4, y, 30, col, speed=4.5, up=0, life=1.6, size=3.5)

    def save(self):
        try:
            self.pop.save(save_path(self.key))
        except Exception as e:
            print("kaydedilemedi:", e)

    # ── mod geçişleri ──
    def toggle_turbo(self):
        if self.replay:
            self.stop_replay()
        if self.mode == "watch":
            self.mode = "turbo"
            self.want_watch = False
            self.batch = None
            self.world = None
            if self.snapshot:
                self.start_showcase()
            self.chron.add(self.pop.gen, "TURBO açıldı: nesiller tüm çekirdeklerde paralel.", (150, 200, 255))
        else:
            self.want_watch = True

    # ── olaylar ──
    def handle(self, e):
        if e.type == pygame.KEYDOWN:
            k = e.key
            if k == pygame.K_SPACE:
                self.paused = not self.paused
            elif k == pygame.K_TAB:
                self.toggle_turbo()
            elif pygame.K_1 <= k <= pygame.K_5:
                self.speed_i = k - pygame.K_1
            elif k in (pygame.K_PLUS, pygame.K_EQUALS, pygame.K_KP_PLUS):
                self.speed_i = min(len(SPEEDS) - 1, self.speed_i + 1)
            elif k in (pygame.K_MINUS, pygame.K_KP_MINUS):
                self.speed_i = max(0, self.speed_i - 1)
            elif k == pygame.K_t:
                self.rough = not self.rough
                self.chron.add(self.pop.gen, f"Arazi {'engebeli' if self.rough else 'düz'} olacak "
                                             f"(sonraki nesilden itibaren).", (180, 220, 160))
            elif k == pygame.K_r:
                self.stop_replay() if self.replay else self.start_replay()
            elif k == pygame.K_c:
                self.free_cam, self.selected = False, None
            elif k == pygame.K_h:
                self.show_help = not self.show_help
            elif k == pygame.K_s:
                self.save()
                self.banners.push("KAYDEDİLDİ", os.path.relpath(save_path(self.key)), MINT, 1.4)
        elif e.type == pygame.MOUSEWHEEL:
            self.cam.ppm = float(np.clip(self.cam.ppm * (1.12 ** e.y), 25 * S, 320 * S))
        elif e.type == pygame.MOUSEBUTTONDOWN and e.button == 1:
            if e.pos[0] < PANEL_X:
                self.drag = (e.pos, self.cam.x, self.cam.y, False)
        elif e.type == pygame.MOUSEMOTION and self.drag:
            (sx, sy), cx, cy, moved = self.drag
            dx, dy = e.pos[0] - sx, e.pos[1] - sy
            if moved or abs(dx) + abs(dy) > px(6):
                self.free_cam = True
                self.cam.x = cx - dx / self.cam.ppm
                self.cam.y = cy + dy / self.cam.ppm
                self.drag = ((sx, sy), cx, cy, True)
        elif e.type == pygame.MOUSEBUTTONUP and e.button == 1 and self.drag:
            moved = self.drag[3]
            self.drag = None
            if not moved:
                self.pick(e.pos)

    def pick(self, pos):
        w = self.view
        best, bd = None, px(70)
        for c in range(w.P):
            for b in w.bodies[c]:
                sx, sy = self.cam.to(*b.position)
                d = math.hypot(sx - pos[0], sy - pos[1])
                if d < bd:
                    best, bd = c, d
        self.selected = best
        self.free_cam = False
        self.trail.clear()

    # ── güncelleme ──
    def update(self, dt):
        if self.mode == "turbo":
            self.update_turbo()
        if self.paused:
            return
        w = self.view
        if w is None:
            return
        sp = SPEEDS[self.speed_i]
        t0 = time.perf_counter()
        steps = 0
        while not w.done:
            w.step()
            steps += 1
            if sp and steps >= sp:
                break
            if not sp and time.perf_counter() - t0 > 0.028:
                break
        self.emit_dust(w, sp)
        self.parts.update(dt)

        if w.done:
            if self.replay:
                self.replay_end += dt
                if self.replay_end > 2.0:
                    self.stop_replay()
            elif self.mode == "watch" and w is self.world:
                self.finish_generation(w.dist.copy(), w.alive.copy())
                self.start_watch()
            elif self.mode == "turbo":
                self.start_showcase()

    def update_turbo(self):
        ev = self.app.evaluator()
        if self.batch is None:
            self.world_rough = self.rough
            self.batch = ev.submit(self.key, self.pop.genomes, self.rough, self.pop.gen)
            return
        if self.batch.done():
            r = self.batch.result()
            self.batch = None
            first = self.snapshot is None
            self.finish_generation(r[:, 0], r[:, 1] > 0.5)
            if self.want_watch:
                self.mode = "watch"
                self.want_watch = False
                if self.replay:
                    self.stop_replay()
                self.start_watch()
                self.chron.add(self.pop.gen, "İzleme moduna dönüldü.", (150, 200, 255))
                return
            if first and not self.replay:
                self.start_showcase()
            self.world_rough = self.rough
            self.batch = ev.submit(self.key, self.pop.genomes, self.rough, self.pop.gen)

    def emit_dust(self, w, sp):
        if w.events is None:
            return
        if self.hero is not None:
            for c, x, y, spd in w.events:
                if c == self.hero or c == self.selected or (sp and sp <= 2 and np.random.rand() < 0.25):
                    col = hsv(self.vhues[c], 0.25, 0.95) if c in (self.hero, self.selected) else (150, 140, 170)
                    self.parts.spawn(x, y, int(3 + min(spd, 3) * 4), col, speed=0.6 + 0.4 * spd, life=0.7)
        w.events.clear()

    # ── çizim ──
    def draw(self, screen, dt, t):
        w = self.view
        cam = self.cam
        app = self.app
        if w is not None:
            d = w.dist
            alive = w.alive
            score = np.where(alive, d, -1e9) if alive.any() else d
            cand = int(np.argmax(score))
            if self.hero is None or self.hero >= w.P or (alive.any() and not alive[self.hero]) or \
                    score[cand] > score[self.hero] + 0.25:
                if self.hero != cand:
                    self.trail.clear()
                self.hero = cand
            focus = self.selected if self.selected is not None else self.hero
            fb = w.torso[focus]
            fx = fb.position.x
            if not self.free_cam:
                cam.follow(fx, float(w.terrain.y(fx)) + 0.55, dt, 2.5)
        app.backdrop.draw(screen, cam, t)
        be = self.pop.best_ever
        app.ground.draw(screen, cam, w.terrain if w else Terrain(), be["fit"] if be else None,
                        f"REKOR {be['fit']:.1f} m" if be else "")
        if w is None:
            self.draw_turbo_wait(screen, t)
            self.draw_hud(screen, dt, t)
            return

        x0, x1 = cam.view()
        order = np.argsort(d)
        podium = set(np.argsort(-np.where(alive, d, d - 1000))[:3].tolist())
        special = {self.hero, focus} | podium
        # hayaletler yarı saydam bir katmana çizilir; katman yalnızca yaratıkların
        # kapladığı dikdörtgen kadar temizlenip karıştırılır (1080p'de tam ekran pahalı)
        drawn = []
        for c in order:
            if c in special:
                continue
            tx = w.torso[c].position.x
            if tx < x0 - 2 or tx > x1 + 2:
                continue
            drawn.append(c)
        if drawn:
            rect = self._creature_rect(w, drawn)
            self.ghost.fill((0, 0, 0, 0), rect)
            self.painter.draw_many(self.ghost, w, drawn, cam, self.vhues, alive)
            self.ghost.set_alpha(105)
            screen.blit(self.ghost, rect.topleft, area=rect)

        hero_col = hsv(self.vhues[focus], 0.55, 1.0)
        tb = w.torso[focus]
        self.trail.push(tb.position.x, tb.position.y)
        rect = self._fx_rect()
        if rect.w > 0 and rect.h > 0:
            self.fx.fill((0, 0, 0, 0), rect)
            self.trail.draw(self.fx, cam, hero_col)
            self.parts.draw(self.fx, cam)
            screen.blit(self.fx, rect.topleft, area=rect)

        for c in sorted(podium - {focus}, key=lambda c: d[c]):
            self.painter.draw(screen, w, c, cam, self.vhues[c], "ghost" if alive[c] else "dead")
        self.painter.draw(screen, w, focus, cam, self.vhues[focus], "hero" if alive[focus] else "dead")
        if alive[focus]:
            self.painter.effort_glow(screen, w, focus, cam)

        # isim etiketi
        top_y = min(cam.to(*b.position)[1] for b in w.bodies[focus])
        sx, _ = cam.to(tb.position.x, 0)
        tag = f"{self.vnames[focus]}  ·  {d[focus]:.1f} m"
        lab = text(tag, 13, (240, 245, 255), True)
        bw, bh = lab.get_width() + px(22), px(26)
        bx, by = sx - bw / 2, top_y - px(52)
        s = pygame.Surface((bw, bh), pygame.SRCALPHA)
        pygame.draw.rect(s, (12, 15, 30, 210), (0, 0, bw, bh), border_radius=bh // 2)
        pygame.draw.rect(s, (*hero_col, 220), (0, 0, bw, bh), 1, border_radius=bh // 2)
        screen.blit(s, (bx, by))
        screen.blit(lab, (bx + px(11), by + (bh - lab.get_height()) / 2))
        pygame.draw.line(screen, hero_col, (sx, by + bh), (sx, top_y - px(10)), 1)
        if self.selected is not None:
            r = px(30) + px(4) * hud.pulse(t, 4)
            pygame.draw.circle(screen, hero_col, cam.to(*tb.position), r, 1)

        self.draw_hud(screen, dt, t)

    def _creature_rect(self, w, cs):
        cam = self.cam
        pts = np.array([tuple(w.torso[c].position) for c in cs])
        pad = 2.4 * cam.ppm
        x0, y0 = cam.to(pts[:, 0].min(), pts[:, 1].max())
        x1, y1 = cam.to(pts[:, 0].max(), pts[:, 1].min())
        return pygame.Rect(x0 - pad, y0 - pad, x1 - x0 + 2 * pad, y1 - y0 + 2 * pad).clip(self.ghost.get_rect())

    def _fx_rect(self):
        cam = self.cam
        xs, ys = [], []
        if len(self.parts.life):
            xs += [self.parts.p[:, 0].min(), self.parts.p[:, 0].max()]
            ys += [self.parts.p[:, 1].min(), self.parts.p[:, 1].max()]
        if self.trail.pts:
            tp = np.array(self.trail.pts)
            xs += [tp[:, 0].min(), tp[:, 0].max()]
            ys += [tp[:, 1].min(), tp[:, 1].max()]
        if not xs:
            return pygame.Rect(0, 0, 0, 0)
        sx0, sy0 = cam.to(min(xs), max(ys))
        sx1, sy1 = cam.to(max(xs), min(ys))
        pad = px(12)
        return pygame.Rect(sx0 - pad, sy0 - pad, sx1 - sx0 + 2 * pad, sy1 - sy0 + 2 * pad).clip(self.fx.get_rect())

    def draw_turbo_wait(self, screen, t):
        msg = text("İlk turbo nesli hesaplanıyor…", 20, (220, 225, 245), True)
        screen.blit(msg, (PANEL_X / 2 - msg.get_width() / 2, H * 0.4))

    def draw_hud(self, screen, dt, t):
        pop, w = self.pop, self.view
        # ── sol üst blok ──
        screen.blit(spaced("EVRİM", 36, (245, 248, 255), True, 7), (px(26), px(16)))
        screen.blit(text("yürümeyi kendi kendine öğrenen yaratıklar", 13, DIM), (px(28), px(64)))
        hud.pill(screen, px(26), px(90), self.plan.title.upper(), self.plan.accent)
        screen.blit(spaced("NESİL", 12, DIM, True, 3), (px(28), px(132)))
        screen.blit(text(f"{pop.gen}", 60, (250, 252, 255), True), (px(24), px(142)))
        if self.mode == "watch" or self.replay or (self.mode == "turbo" and w is not None):
            frac = w.t / EPISODE if w else 0
            hud.progress_bar(screen, px(28), px(222), px(290), frac)
            screen.blit(text(f"{w.t:4.1f} / {EPISODE:.0f} s" if w else "", 12, DIM), (px(28), px(232)))
        y = px(258)
        if self.mode == "turbo":
            col = (255, 120, 200)
            wpx = hud.pill(screen, px(26), y, f"TURBO  ·  {self.gen_rate:.1f} nesil/sn", col)
            if self.batch is not None:
                hud.progress_bar(screen, px(34) + wpx, y + px(10), px(90), self.batch.progress(), col)
            if self.want_watch:
                screen.blit(text("izlemeye geçiliyor: nesil bitiriliyor…", 12, col), (px(28), y + px(30)))
        else:
            sp = SPEEDS[self.speed_i]
            hud.pill(screen, px(26), y, f"İZLE  ·  {'×' + str(sp) if sp else 'SINIRSIZ'}", (120, 200, 255))
        if self.paused:
            hud.pill(screen, px(26), y + px(34), "DURAKLATILDI", GOLD)
        if w is not None:
            alive = int(w.alive.sum())
            info = f"{self.vlabel}"
            screen.blit(text(info, 12, (150, 160, 195)), (px(28), y + px(62)))
            if self.lethal:
                screen.blit(text(f"ayakta: {alive}/{w.P}   ·   arazi: {'engebeli' if w.terrain.rough else 'düz'}",
                                 12, (150, 160, 195)), (px(28), y + px(80)))
            else:
                screen.blit(text(f"arazi: {'engebeli' if w.terrain.rough else 'düz'}", 12, (150, 160, 195)),
                            (px(28), y + px(80)))
        be = pop.best_ever
        if be:
            screen.blit(text(f"rekor  {be['fit']:.1f} m", 15, GOLD, True), (px(28), y + px(104)))
            screen.blit(text(f"{be['name']} · nesil {be['gen']}", 12, (200, 180, 120)), (px(28), y + px(126)))

        # ── sağ panel ──
        x = PANEL_X
        self.graph.draw(screen, x, px(16), pop.history, be["fit"] if be else None)
        if w is not None:
            focus = self.selected if self.selected is not None else self.hero
            if focus is not None:
                self.brainview.draw(screen, x, px(206), w, focus, self.vnames[focus], self.vhues[focus])
            ranks = np.argsort(-w.dist)[:6]
            rows = [(self.vnames[c], self.vhues[c], float(w.dist[c]), bool(w.alive[c])) for c in ranks]
            hud.leaderboard(screen, x, px(486), PANEL_W, px(200), rows)
        self.chron.draw(screen, x, px(696), PANEL_W, px(188))

        # ── alt ──
        hud.lineage_bar(screen, px(26), H - px(96), PANEL_X - px(50), pop)
        hint = ("SPACE duraklat   TAB turbo   1–5 hız   T arazi   R şampiyon   tık: seç   "
                "sürükle: kamera   C: takip   tekerlek: yakınlaş   H yardım   ESC menü")
        screen.blit(text(hint, 12, (100, 110, 145)), (px(26), H - px(26)))
        self.banners.draw(screen, dt, PANEL_X / 2 + px(60), px(26))
        if self.show_help:
            self.draw_help(screen)

    def draw_help(self, screen):
        lines = [
            ("Nasıl çalışır?", None),
            ("Her yaratığın beyni küçük bir sinir ağıdır: eklem açıları, hızlar, gövde eğimi,", 0),
            ("ayak temasları ve bir iç ritim girer; her eklem için hedef açı çıkar.", 0),
            ("Kaslar gerçek fizikte tork sınırıyla çalışır. Gövdesi yere değen ya da çöken düşer.", 0),
            ("Her neslin sonunda en uzağa gidenler seçilir (turnuva), beyinleri çaprazlanır,", 0),
            ("küçük mutasyonlar eklenir. Kimse onlara yürümeyi öğretmez.", 0),
            ("", 0),
            ("Renkler aileleri gösterir; çocuk, güçlü ebeveyninin soyadını taşır.", 0),
            ("Eklemlerdeki ışık kasın ne kadar zorlandığını gösterir (mavi → kırmızı).", 0),
            ("Altın bayrak tüm zamanların rekorudur.", 0),
        ]
        w_, h_ = px(700), px(40 + 26 * len(lines))
        x, y = PANEL_X / 2 - w_ / 2 + px(40), H / 2 - h_ / 2
        hud.card(screen, (x, y, w_, h_), "YARDIM", MINT, 240)
        yy = y + px(36)
        for s, k in lines:
            screen.blit(text(s, 16 if k is None else 14, (240, 240, 250) if k is None else (200, 205, 225),
                             k is None), (x + px(24), yy))
            yy += px(26)


# ═══════════════════════════════════ MENÜ ═══════════════════════════════════
class Menu:
    def __init__(self, app):
        self.app = app
        self.cam = Camera(W, H)
        self.cards = []
        cw, ch, gap = px(270), px(360), px(22)
        x0 = (W - (5 * cw + 4 * gap)) / 2
        for i, key in enumerate(ORDER):
            plan = PLANS[key]
            L = brain_layout(plan)
            w = World(plan, np.zeros((1, L.size)))
            xs = [v for p in plan.parts for v in (p.a[0] - p.r, p.b[0] + p.r)]
            ys = [v for p in plan.parts for v in (p.a[1] + p.r, p.b[1] + p.r)]
            ys += [e[0][1] + e[1] for p in plan.parts for e in p.extras]
            xs += [e[0][0] + e[1] for p in plan.parts for e in p.extras]
            span_x, span_y = max(xs) - min(xs), max(ys)
            ppm = min((cw - px(50)) / span_x, px(150) / max(span_y, 0.3))
            self.cards.append({"key": key, "plan": plan, "world": w, "painter": CreaturePainter(plan),
                               "rect": pygame.Rect(x0 + i * (cw + gap), px(300), cw, ch), "ppm": ppm,
                               "cx": (max(xs) + min(xs)) / 2, "lift": 0.0, "L": L})
        self.refresh()

    def refresh(self):
        for c in self.cards:
            c["save"] = peek(save_path(c["key"]))

    def handle(self, e):
        if e.type == pygame.MOUSEBUTTONDOWN and e.button in (1, 3):
            for c in self.cards:
                if c["rect"].collidepoint(e.pos):
                    self.app.start(c["key"], fresh=(e.button == 3))
        elif e.type == pygame.KEYDOWN and pygame.K_1 <= e.key <= pygame.K_5:
            self.app.start(ORDER[e.key - pygame.K_1], fresh=False)

    def draw(self, screen, dt, t):
        app = self.app
        self.cam.x = t * 0.6
        app.backdrop.draw(screen, self.cam, t)
        app.ground.draw(screen, self.cam, Terrain(), start_line=False)
        shade = pygame.Surface((W, H), pygame.SRCALPHA)
        shade.fill((5, 6, 15, 90))
        screen.blit(shade, (0, 0))

        title = spaced("EVRİM", 92, (248, 250, 255), True, 18)
        screen.blit(title, (W / 2 - title.get_width() / 2, px(70)))
        sub = text("Yürümeyi kendi kendine öğrenen yaratıklar", 22, (210, 215, 240))
        screen.blit(sub, (W / 2 - sub.get_width() / 2, px(190)))
        sub2 = text("genetik algoritma  ·  sinir ağı beyin  ·  gerçek 2B fizik", 15, (140, 150, 190))
        screen.blit(sub2, (W / 2 - sub2.get_width() / 2, px(226)))

        mouse = pygame.mouse.get_pos()
        for i, c in enumerate(self.cards):
            r = c["rect"]
            hov = r.collidepoint(mouse)
            c["lift"] += ((px(10) if hov else 0) - c["lift"]) * min(1, dt * 12)
            rr = r.move(0, -c["lift"])
            acc = c["plan"].accent
            s = pygame.Surface(rr.size, pygame.SRCALPHA)
            pygame.draw.rect(s, (12, 15, 30, 225), (0, 0, *rr.size), border_radius=px(18))
            pygame.draw.rect(s, (*acc, 230 if hov else 90), (0, 0, *rr.size), 2 if hov else 1, border_radius=px(18))
            screen.blit(s, rr.topleft)
            # önizleme
            cam = Camera(W, H)
            cam.ppm = c["ppm"]
            cam.x, cam.y = c["cx"], 0.0
            cam.ax, cam.ay = rr.centerx, rr.y + px(190) + px(2) * math.sin(t * 2 + i)
            glow = pygame.Surface((rr.w - px(30), px(8)), pygame.SRCALPHA)
            pygame.draw.ellipse(glow, (*acc, 70), glow.get_rect())
            screen.blit(glow, (rr.x + px(15), rr.y + px(188)))
            c["painter"].draw(screen, c["world"], 0, cam, _hue_of(acc), "hero")
            screen.blit(text(f"{i + 1}", 13, (110, 120, 160), True), (rr.x + px(16), rr.y + px(14)))
            nm = text(c["plan"].title, 24, (245, 247, 255), True)
            screen.blit(nm, (rr.centerx - nm.get_width() / 2, rr.y + px(214)))
            _wrap(screen, c["plan"].blurb, rr.x + px(20), rr.y + px(252), rr.w - px(40), 13, (170, 178, 210))
            pl = c["plan"]
            mass = sum(p.mass + sum(e[2] for e in p.extras) for p in pl.parts)
            st = text(f"{len(pl.joints)} eklem · {mass:.0f} kg · {c['L'].size} gen", 12, (130, 140, 175))
            screen.blit(st, (rr.centerx - st.get_width() / 2, rr.y + px(296)))
            sv = c["save"]
            lab = f"devam: nesil {sv['gen']} · rekor {sv['record']:.1f} m" if sv else "yeni başla"
            t2 = text(lab, 12, acc if sv else (150, 160, 190), True)
            screen.blit(t2, (rr.centerx - t2.get_width() / 2, rr.y + px(324)))

        hint = text("sol tık / 1–5: başla veya devam et     ·     sağ tık: sıfırdan başla     ·     "
                    "F11: tam ekran", 13, (120, 130, 170))
        screen.blit(hint, (W / 2 - hint.get_width() / 2, H - px(60)))


def _hue_of(rgb):
    import colorsys
    return colorsys.rgb_to_hsv(*[v / 255 for v in rgb])[0]


def _wrap(screen, s, x, y, w, size, col):
    words, line = s.split(), ""
    for wd in words:
        trial = (line + " " + wd).strip()
        if text(trial, size, col).get_width() > w and line:
            t = text(line, size, col)
            screen.blit(t, (x + w / 2 - t.get_width() / 2, y))
            y += px(size + 6)
            line = wd
        else:
            line = trial
    if line:
        t = text(line, size, col)
        screen.blit(t, (x + w / 2 - t.get_width() / 2, y))


# ═══════════════════════════════════ UYGULAMA ═══════════════════════════════════
class App:
    def __init__(self):
        pygame.init()
        pygame.display.set_caption("EVRİM — yürümeyi öğrenen yaratıklar")
        # 1920×1080 doğal çözünürlük; masaüstü 1080p ise birebir piksel, tam ekran başlar.
        # F11 ile 1600×900 pencereye geçilir (görüntü pencereye ölçeklenir).
        # EVRIM_PENCERE=1 ile pencerede başlar.
        self.fullscreen = not os.environ.get("EVRIM_PENCERE")
        flags = pygame.SCALED | pygame.RESIZABLE | (pygame.FULLSCREEN if self.fullscreen else 0)
        self.screen = pygame.display.set_mode((W, H), flags, vsync=1)
        if not self.fullscreen:
            self.fullscreen = True
            self.toggle_fullscreen_size_only()
        pygame.event.pump()
        self.clock = pygame.time.Clock()
        self.backdrop = Backdrop(W, H)
        self.ground = GroundPainter(W, H)
        self._ev = None
        self.menu = Menu(self)
        self.session = None

    def toggle_fullscreen(self):
        pygame.display.toggle_fullscreen()
        self.toggle_fullscreen_size_only()

    def toggle_fullscreen_size_only(self):
        self.fullscreen = not self.fullscreen
        if not self.fullscreen:
            try:
                with warnings.catch_warnings():
                    warnings.simplefilter("ignore", DeprecationWarning)
                    win = pygame.Window.from_display_module()
                win.minimum_size = (640, 360)     # SCALED alt sınırı mantıksal boyuta kilitler
                win.size = (1600, 900)
                win.position = pygame.WINDOWPOS_CENTERED
            except Exception as e:      # eski pygame: pencere boyutu SDL'e kalır
                print("pencere boyutu ayarlanamadı:", e)

    def evaluator(self):
        if self._ev is None:
            from .parallel import Evaluator
            self._ev = Evaluator()
        return self._ev

    def start(self, key, fresh):
        self.session = Session(self, key, fresh)

    def back_to_menu(self):
        if self.session:
            self.session.save()
        self.session = None
        self.menu.refresh()

    def run(self):
        t = 0.0
        running = True
        while running:
            dt = min(self.clock.tick(60) / 1000.0, 0.05)
            t += dt
            for e in pygame.event.get():
                if e.type == pygame.QUIT:
                    running = False
                elif e.type == pygame.KEYDOWN and e.key == pygame.K_F11:
                    self.toggle_fullscreen()
                elif e.type == pygame.KEYDOWN and e.key == pygame.K_ESCAPE:
                    if self.session:
                        self.back_to_menu()
                    else:
                        running = False
                elif self.session:
                    self.session.handle(e)
                else:
                    self.menu.handle(e)
            if self.session:
                self.session.update(dt)
                self.session.draw(self.screen, dt, t)
            else:
                self.menu.draw(self.screen, dt, t)
            pygame.display.flip()
        if self.session:
            self.session.save()
        if self._ev:
            self._ev.close()
        pygame.quit()
