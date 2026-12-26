"""EVRİM — ana uygulama: menü, izleme modu, turbo modu, şampiyon tekrarı."""
import math
import os
import time
import warnings

import numpy as np
import pygame

from . import brain, hud
from .bodies import ORDER, PLANS
from .chip_die import Die
from .chip_raster import Raster
from .chip_tape import SpikeTape
from .genetics import POP, Population, peek, set_aside
from .hud import DIM, GOLD, MINT
from .render import (Backdrop, Camera, CreaturePainter, GroundPainter, Particles, Trail,
                     hsv, spaced, text)
from .sim import EPISODE, Terrain, World, brain_layout, input_groups
from .ui import H, S, W, px

# "snn" alt klasörü: spike beyinlerin kayıtları. Üst klasördeki eski kayıtlara dokunulmaz.
SAVE_DIR = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "kayitlar", "snn")
SPEEDS = [1, 2, 4, 8, 0]          # 0 = sınırsız
SLOW = 0.25                       # ağır çekim: spike'lar tek tek görülür
MILESTONES = [5, 10, 20, 30, 50, 75, 100, 150, 200]
PANEL_X = W - px(440)
PANEL_W = px(424)
GRAPH_Y, GRAPH_H = px(16), px(165)
DIE_Y, DIE_H = px(188), px(386)
TOP_Y, TOP_H = px(581), px(184)
CHRON_Y, CHRON_H = px(772), px(111)
FLOW = (px(16), px(628), PANEL_X - px(26), px(242))     # spike akışı kartı


def save_path(key):
    return os.path.join(SAVE_DIR, f"{key}.npz")


def supported(rec):
    """Dış destekle elde edilmiş sonucun yanına yazılan not."""
    return " (destekli)" if rec.get("support") else ""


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
        self.locked, old = False, None          # old: kenara ayrılan kaydın yeni adı
        if os.path.exists(save_path(key)):
            try:                        # baştan başlarken de tümü okunur: üstüne yalnız sağlam kayıt yazılır
                pop = Population.load(self.layout, save_path(key))
                self.chron.add(pop.gen, f"Kayıttan devam ediliyor: nesil {pop.gen}.", MINT)
                for h in pop.history:           # kronik dönüm noktalarını tekrar tetiklemesin
                    self._mark_seen(h)
                self.pop = None if fresh else pop
            except Exception as e:      # bozuk ya da başka kurallı kayıt: saklanır, sıfırdan başlanır
                print("kayıt yüklenemedi:", e)
                try:
                    old = os.path.basename(set_aside(save_path(key)))
                except OSError as e:    # taşınamadı: üstüne yazmaktansa bu oturum kaydedilmez
                    print("eski kayıt taşınamadı, bu oturum kaydedilmeyecek:", e)
                    self.locked = True
        if self.pop is None:
            self.chron = hud.Chronicle()
            self.pop = Population(self.layout)
            self.chron.add(1, f"{POP} rastgele beyin doğdu. Hiçbiri yürümeyi bilmiyor.", MINT)

        self.painter = CreaturePainter(self.plan)
        self.die = self.raster = None           # ilk dünya kurulunca (nöron sayısı ondan gelir)
        self.graph = hud.Graph(PANEL_W, GRAPH_H)
        self.banners = hud.Banners()
        if self.locked:
            self.banners.push("BU OTURUM KAYDEDİLMEYECEK", "eski kayıt taşınamadı, üstüne yazılmıyor", GOLD, 6.0)
        if old:
            self.chron.add(1, f"Eski kayıt ayrıldı: {old}", GOLD)
            self.banners.push("ESKİ KAYIT SAKLANDI", f"kuralları farklı ya da okunamıyor  ·  {old}", GOLD, 6.0)
        self.parts = Particles()
        self.trail = Trail()
        self.cam = Camera(W, H)
        self.ghost = pygame.Surface((W, H), pygame.SRCALPHA)
        self.fx = pygame.Surface((W, H), pygame.SRCALPHA)

        self.speed_i = 0
        self.paused = False
        self.slow, self.owed = False, 0.0       # ağır çekim ve birikmiş adım payı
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
    def set_view(self, world, hues, names, label, tape=None):
        self.view, self.vhues, self.vnames, self.vlabel = world, list(hues), list(names), label
        self.tape = tape or SpikeTape(world)
        if self.die is None:
            groups = input_groups(self.plan)
            self.die = Die(PANEL_W, DIE_H, self.plan, world, groups, brain.TICK_MS)
            self.raster = Raster(FLOW[2], FLOW[3], self.plan, world, groups, brain.TICK_MS)
        self.selected, self.hero = None, None
        self.trail.clear()

    def start_watch(self):
        pop = self.pop
        self.world = World(self.plan, pop.genomes, Terrain(self.rough, pop.gen), events=True, support=pop.support)
        self.world_rough = self.rough
        self.set_view(self.world, [pop.hue(i) for i in range(POP)], [pop.name(i) for i in range(POP)],
                      f"Nesil {pop.gen} canlı değerlendiriliyor")

    def start_showcase(self):
        s = self.snapshot
        if s is None:
            return
        w = World(self.plan, s["genomes"], Terrain(s["rough"], s["gen"]), events=True, support=s["support"])
        self.set_view(w, s["hues"], s["names"], f"Nesil {s['gen']}'in en iyi 6'sı · tekrar")

    def start_replay(self):
        be = self.pop.best_ever
        if not be:
            self.banners.push("HENÜZ ŞAMPİYON YOK", "önce bir nesil tamamlanmalı", DIM, 1.6)
            return
        w = World(self.plan, be["genome"][None, :], Terrain(be.get("rough", False), be["gen"]), events=True,
                  support=be.get("support", 0.0))
        self.replay = (self.view, self.vhues, self.vnames, self.vlabel, self.tape)
        self.set_view(w, [be["hue"]], [be["name"]],
                      f"ŞAMPİYON · {be['name']} · nesil {be['gen']} · {be['fit']:.1f} m{supported(be)}")
        self.replay_end = 0.0

    def stop_replay(self):
        if self.replay:
            before, self.replay = self.replay, None
            self.set_view(*before)
            if self.mode == "turbo":
                self.start_showcase()

    # ── nesil bitişi ──
    def finish_generation(self, result):
        dist, alive, price, rate = result.T
        alive = alive > 0.5
        pop = self.pop
        by_score = pop.task.by_score
        prev = pop.best_ever["fit"] if pop.best_ever else -1e9
        top = np.argsort(-(dist - price) if by_score else -dist)[:6]
        self.snapshot = {"genomes": pop.genomes[top].copy(), "hues": [pop.hue(i) for i in top],
                         "names": [pop.name(i) for i in top], "gen": pop.gen, "rough": self.world_rough,
                         "support": pop.support}
        pop.evolve(dist, alive, price, rate)
        h = pop.history[-1]
        h["rough"] = self.world_rough
        if pop.best_ever["gen"] == h["gen"]:
            pop.best_ever["rough"] = self.world_rough
        turbo = self.mode == "turbo"
        now = time.time()
        self.gen_rate = 0.8 * self.gen_rate + 0.2 / max(1e-3, now - self.last_gen_t) if self.gen_rate else \
            1.0 / max(1e-3, now - self.last_gen_t)
        self.last_gen_t = now

        if h["support"] and not pop.support:
            self.chron.add(h["gen"], "Denge desteği kalktı: artık kendi başlarına yürüyorlar.", MINT)
        # puanla seçilen şampiyon öncekinden az yol almış olabilir; o yüzden adı rekor değildir
        fresh = pop.best_ever["gen"] == h["gen"] if by_score else h["best"] > prev + 1e-9
        if fresh and h["gen"] > 1:
            self.chron.add(h["gen"], f"{'En iyi yürüyüş' if by_score else 'Yeni rekor'} {h['best']:.1f} m · {h['top_name']}"
                                     f"{supported(h)}", GOLD)
            if not turbo:
                self.banners.push("YENİ ŞAMPİYON!" if by_score else "YENİ REKOR!", f"{h['top_name']}  ·  {h['best']:.1f} m", GOLD, 3.2)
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
        far, name = h.get("far", h["best"]), h.get("far_name", h["top_name"])      # eski kayıtta yoktur
        for m in MILESTONES:
            if far >= m:
                ch.add(g, f"İlk kez {m} metre aşıldı!", (255, 230, 150), key=("m", m))
                if announce and len(ch.items) > before and self.mode == "turbo":
                    self.banners.push(f"{m} METRE!", f"nesil {g} · {name}", GOLD, 2.2)
                before = len(ch.items)
        if self.lethal and h.get("survivors", -1) > 0 and not h.get("support"):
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
        if self.locked:
            return False
        try:
            self.pop.save(save_path(self.key))
        except Exception as e:
            print("kaydedilemedi:", e)
            return False
        return True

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
                self.speed_i, self.slow = k - pygame.K_1, False
            elif k in (pygame.K_PLUS, pygame.K_EQUALS, pygame.K_KP_PLUS):
                self.speed_i = min(len(SPEEDS) - 1, self.speed_i + 1)
            elif k in (pygame.K_MINUS, pygame.K_KP_MINUS):
                self.speed_i = max(0, self.speed_i - 1)
            elif k == pygame.K_y:
                self.slow = not self.slow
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
                if self.save():
                    self.banners.push("KAYDEDİLDİ", os.path.relpath(save_path(self.key)), MINT, 1.4)
                else:
                    self.banners.push("KAYDEDİLEMEDİ", "ayrıntı konsolda", GOLD, 2.4)
        elif e.type == pygame.MOUSEWHEEL:
            self.cam.ppm = float(np.clip(self.cam.ppm * (1.12 ** e.y), 25 * S, 320 * S))
        elif e.type == pygame.MOUSEBUTTONDOWN and e.button == 1:
            if e.pos[0] < PANEL_X and not pygame.Rect(FLOW).collidepoint(e.pos):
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
        if self.slow:
            self.owed += SLOW
            if self.owed < 1:
                self.parts.update(dt * SLOW)
                return
            self.owed, sp = 0.0, 1
        t0 = time.perf_counter()
        steps = 0
        while not w.done:
            w.step()
            self.tape.record(w)         # kare başına değil adım başına: hiçbir spike atlanmaz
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
                self.finish_generation(w.result())
                self.start_watch()
            elif self.mode == "turbo":
                self.start_showcase()

    def update_turbo(self):
        ev = self.app.evaluator()
        if self.batch is None:
            self.world_rough = self.rough
            self.batch = ev.submit(self.key, self.pop.genomes, self.rough, self.pop.gen, self.pop.support)
            return
        if self.batch.done():
            r = self.batch.result()
            self.batch = None
            first = self.snapshot is None
            self.finish_generation(r)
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
            self.batch = ev.submit(self.key, self.pop.genomes, self.rough, self.pop.gen, self.pop.support)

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
                        f"{'ŞAMPİYON' if self.pop.task.by_score else 'REKOR'} {be['fit']:.1f} m" if be else "")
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
            self.painter.effort_glow(screen, w, focus, cam, self.die.joint_flash(self.tape, focus))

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
        speed = f"×{SLOW:g} ağır çekim" if self.slow else \
            f"×{SPEEDS[self.speed_i]}" if SPEEDS[self.speed_i] else "SINIRSIZ"
        if self.mode == "turbo":
            col = (255, 120, 200)
            wpx = hud.pill(screen, px(26), y, f"TURBO  ·  {self.gen_rate:.1f} nesil/sn", col)
            if self.batch is not None:
                hud.progress_bar(screen, px(34) + wpx, y + px(10), px(90), self.batch.progress(), col)
            if self.want_watch:
                screen.blit(text("izlemeye geçiliyor: nesil bitiriliyor…", 12, col), (px(28), y + px(30)))
        else:
            hud.pill(screen, px(26), y, f"İZLE  ·  {speed}", (120, 200, 255))
        if self.paused:
            hud.pill(screen, px(26), y + px(34), "DURAKLATILDI", GOLD)
        be = pop.best_ever
        info = []                       # (yükseklik, yazı); arkasına zemin: önünden sürü geçerken de okunur
        if w is not None:
            ground = f"arazi: {'engebeli' if w.terrain.rough else 'düz'}"
            if self.lethal:
                ground = f"ayakta: {int(w.alive.sum())}/{w.P}   ·   {ground}"
            if w.support:
                ground += f"   ·   denge desteği %{100 * w.support:.0f}"
            info += [(62, text(self.vlabel, 12, (165, 175, 208))), (80, text(ground, 12, (165, 175, 208)))]
        if be:
            info += [(102, text(f"{'şampiyon' if pop.task.by_score else 'rekor'}  {be['fit']:.1f} m{supported(be)}", 15, GOLD, True)),
                     (125, text(f"{be['name']} · nesil {be['gen']}", 12, (210, 190, 130)))]
        if info:
            hud.card(screen, (px(16), y + px(54), max(t.get_width() for _, t in info) + px(26),
                              px(info[-1][0] - 54 + 26)), None, self.plan.accent, 170)
            for dy, t in info:
                screen.blit(t, (px(28), y + px(dy)))

        # ── sağ panel ve spike akışı ──
        x = PANEL_X
        self.graph.draw(screen, x, GRAPH_Y, pop.history, be["fit"] if be else None)
        if w is not None:
            focus = self.selected if self.selected is not None else self.hero
            if focus is not None:
                name, hue = self.vnames[focus], self.vhues[focus]
                self.die.draw(screen, x, DIE_Y, w, self.tape, focus, name, hue)
                self.raster.draw(screen, FLOW[0], FLOW[1], self.tape, focus, name, hue)
            ranks = np.argsort(-w.dist)[:5]
            rows = [(self.vnames[c], self.vhues[c], float(w.dist[c]), bool(w.alive[c])) for c in ranks]
            hud.leaderboard(screen, x, TOP_Y, PANEL_W, TOP_H, rows, pop)
        self.chron.draw(screen, x, CHRON_Y, PANEL_W, CHRON_H)

        # ── alt ──
        hint = ("SPACE duraklat   TAB turbo   1–5 hız   Y ağır çekim   T arazi   R şampiyon   tık: seç   "
                "sürükle: kamera   C: takip   tekerlek: yakınlaş   H yardım   ESC menü")
        screen.blit(text(hint, 12, (125, 135, 170)), (px(26), H - px(25)))
        self.banners.draw(screen, dt, PANEL_X / 2 + px(60), px(26))
        if self.show_help:
            self.draw_help(screen)

    def draw_help(self, screen):
        lines = [
            ("Nasıl çalışır?", None),
            ("Her yaratığın beyni bir spike sinir ağıdır (SNN) ve nöromorfik çip kurallarıyla koşar:", 0),
            ("nöronlar zar potansiyeli biriktirir, eşiği aşınca tek bitlik bir spike yollar ve sıfırlanır.", 0),
            ("Ağırlıklar tam sayıdır. Duyular spike'a çevrilir, motor spike'ları eklem hedefini belirler.", 0),
            ("Her neslin sonunda ebeveynler puana göre seçilir: gidilen mesafe eksi küçük bir spike bedeli.", 0),
            ("Beyinleri çaprazlanır, küçük mutasyonlar eklenir. Rekor ise bedelsiz mesafedir.", 0),
            ("İnsansının puanı ne kadar iyi yürüdüğüdür. Yolu adım adım sayılır: arkadaki ayak yerden", 0),
            ("kalkıp ötekini geçmeli ve önde yere basmalı, gövde dik durmalı. Hareketin kendisi verilmez.", 0),
            ("Başta dengeyi tutan bir destek vardır; yürüyebilenler çoğaldıkça azalır ve biter.", 0),
            ("", 0),
            ("Ekranı okumak", None),
            ("ÇİP: hücrenin dolgusu eşiğe ne kadar yaklaştığı, parlaması ateşlemesidir. Tellerde ilerleyen", 0),
            ("ışıklar gerçek spike'lardır, görünsün diye yavaşlatıldı. Turuncu uyarır, mavi baskılar.", 0),
            ("Enerji bir tahmindir: sızıntı ile giriş/çıkış hesaba katılmaz.", 0),
            ("Ortadaki halka ritim üretecidir: tempo nöronu ateşledikçe sıra bir sonraki hücreye geçer.", 0),
            ("SPIKE AKIŞI: her satır bir nöron, her çizgi bir spike. Altındaki şeritler ayağın yerde", 0),
            ("olduğu anlar. Y ile ağır çekime geçip spike'ları tek tek izleyebilirsin.", 0),
            ("ADIM KİLİDİ: noktanın yönü nöronun adımın hangi anında ateşlediği, merkezden uzaklığı bu", 0),
            ("ana ne kadar sadık olduğudur. Dıştaki parlak yay ayağın yerde olduğu bölümdür.", 0),
            ("Yaratıkta: eklem ışığı kasın zorlanması (maviden kırmızıya), halka motor spike sıklığı.", 0),
            ("Renkler aileleri gösterir. Altın bayrak tüm zamanların rekoru, insansıda en iyi yürüyendir.", 0),
        ]
        w_, h_ = px(730), px(40 + 26 * len(lines))
        x, y = PANEL_X / 2 - w_ / 2 + px(40), px(96)
        hud.card(screen, (x, y, w_, h_), "YARDIM", MINT, 245)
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
        self.cam.ay = H * 0.70
        self.cards = []
        cw, ch, gap = px(270), px(360), px(22)
        x0 = (W - (5 * cw + 4 * gap)) / 2
        for i, key in enumerate(ORDER):
            plan = PLANS[key]
            L = brain_layout(plan)
            w = World(plan, L.random(1, np.random.default_rng(0)))      # yalnız duruş çizilir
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
            c["save"] = peek(c["L"], save_path(c["key"]))
            c["stale"] = c["save"] is None and os.path.exists(save_path(c["key"]))
            c["live"] = None

    def _live(self, c):
        """Üzerine gelinen kartın kayıtlı şampiyonu: gerçek beyniyle yürür, spike'ları altta akar."""
        if c["live"] is None:
            try:
                be = Population.load(c["L"], save_path(c["key"])).best_ever
                w = World(c["plan"], be["genome"][None, :], Terrain(be.get("rough", False), be["gen"]),
                          support=be.get("support", 0.0))
                c["live"] = {"be": be, "world": w, "tape": SpikeTape(w), "x0": w.torso[0].position.x}
            except Exception as e:      # kayıt okunamadı: kart duran hâliyle kalır
                print("şampiyon gösterilemedi:", e)
                c["live"] = {}
        lv = c["live"]
        if not lv:
            return None
        if lv["world"].done:
            w = World(c["plan"], lv["be"]["genome"][None, :], lv["world"].terrain, support=lv["world"].support)
            lv.update(world=w, tape=SpikeTape(w))
        lv["world"].step()
        lv["tape"].record(lv["world"])
        if c.get("raster") is None:
            c["raster"] = Raster(W - 2 * int(self.cards[0]["rect"].x), px(206), c["plan"], lv["world"],
                                 input_groups(c["plan"]), brain.TICK_MS)
        return lv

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
        sub2 = text("beyinleri spike sinir ağı, kuralları nöromorfik çip", 15, (140, 150, 190))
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
            lv = self._live(c) if hov and c["save"] else None
            if lv:
                cam.ppm *= 0.86             # koşarken doğrulan gövde karttan taşmasın
                cam.x += lv["world"].torso[0].position.x - lv["x0"]
                cam.y = float(lv["world"].terrain.y(cam.x))
                c["painter"].draw(screen, lv["world"], 0, cam, lv["be"]["hue"], "hero")
                c["raster"].draw(screen, self.cards[0]["rect"].x, px(666), lv["tape"], 0,
                                 f"{lv['be']['name']} · {lv['world'].dist[0]:.1f} m", lv["be"]["hue"])
            else:
                c["painter"].draw(screen, c["world"], 0, cam, _hue_of(acc), "hero")
            screen.blit(text(f"{i + 1}", 13, (110, 120, 160), True), (rr.x + px(16), rr.y + px(14)))
            nm = text(c["plan"].title, 24, (245, 247, 255), True)
            screen.blit(nm, (rr.centerx - nm.get_width() / 2, rr.y + px(214)))
            _wrap(screen, c["plan"].blurb, rr.x + px(20), rr.y + px(252), rr.w - px(40), 13, (170, 178, 210))
            pl = c["plan"]
            mass = sum(p.mass + sum(e[2] for e in p.extras) for p in pl.parts)
            st = text(f"{len(pl.hinges)} eklem · {mass:.0f} kg · {c['world'].brains.chip_usage()['neurons']} nöron", 12, (130, 140, 175))
            screen.blit(st, (rr.centerx - st.get_width() / 2, rr.y + px(296)))
            sv = c["save"]
            best = "şampiyon" if c["L"].task.by_score else "rekor"
            lab = f"devam: nesil {sv['gen']} · {best} {sv['record']:.1f} m" if sv else \
                "eski kayıt saklanır · yeni başla" if c["stale"] else "yeni başla"
            t2 = text(lab, 12, acc if sv else (150, 160, 190), True)
            screen.blit(t2, (rr.centerx - t2.get_width() / 2, rr.y + px(324)))

        hint = text("sol tık / 1–5: başla veya devam et     ·     sağ tık: sıfırdan başla     ·     "
                    "üzerine gel: şampiyonu izle     ·     F11: tam ekran", 13, (135, 145, 185))
        screen.blit(hint, (W / 2 - hint.get_width() / 2, H - px(26)))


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
