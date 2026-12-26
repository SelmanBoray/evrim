"""Dünya çizimi: gökyüzü, paralaks dağlar, neon zemin, yaratıklar, parçacıklar."""
import colorsys
import math
from collections import deque

import numpy as np
import pygame
from pygame import gfxdraw

from .ui import S, px

# ─────────────────────────────── yardımcılar ───────────────────────────────
_FONTS = {}
_TEXT = {}


def font(size, bold=False):
    k = (size, bold)
    if k not in _FONTS:
        f = pygame.font.SysFont("notosans,segoeui,segoeuisemibold,arial", px(size), bold=bold)
        _FONTS[k] = f
    return _FONTS[k]


def text(s, size, color=(230, 235, 245), bold=False):
    k = (s, size, color, bold)
    surf = _TEXT.get(k)
    if surf is None:
        if len(_TEXT) > 3000:
            _TEXT.clear()
        surf = _TEXT[k] = font(size, bold).render(s, True, color)
    return surf


def spaced(s, size, color, bold=True, gap=2):
    """Harf aralıklı başlık metni."""
    k = ("§", s, size, color, bold, gap)
    surf = _TEXT.get(k)
    if surf is None:
        glyphs = [font(size, bold).render(ch, True, color) for ch in s]
        gap = px(gap)
        w = sum(g.get_width() for g in glyphs) + gap * (len(glyphs) - 1)
        surf = pygame.Surface((max(w, 1), glyphs[0].get_height()), pygame.SRCALPHA)
        x = 0
        for g in glyphs:
            surf.blit(g, (x, 0))
            x += g.get_width() + gap
        _TEXT[k] = surf
    return surf


def hsv(h, s, v):
    r, g, b = colorsys.hsv_to_rgb(h % 1.0, max(0, min(1, s)), max(0, min(1, v)))
    return int(r * 255), int(g * 255), int(b * 255)


def lerp(c1, c2, t):
    t = max(0.0, min(1.0, t))
    return tuple(int(a + (b - a) * t) for a, b in zip(c1, c2))


def glow_sprite(radius, color, power=2.2):
    """Toplamalı karıştırma için yumuşak ışık lekesi."""
    size = radius * 2
    surf = pygame.Surface((size, size), pygame.SRCALPHA)
    yy, xx = np.mgrid[0:size, 0:size]
    d = np.sqrt((xx - radius + 0.5) ** 2 + (yy - radius + 0.5) ** 2) / radius
    a = np.clip(1 - d, 0, 1) ** power
    px = pygame.surfarray.pixels3d(surf)
    for i in range(3):
        px[..., i] = (color[i] * a).T.astype(np.uint8)
    del px
    al = pygame.surfarray.pixels_alpha(surf)
    al[...] = (255 * a).T.astype(np.uint8)
    del al
    return surf


# ─────────────────────────────────── kamera ───────────────────────────────────
class Camera:
    def __init__(self, W, H):
        self.W, self.H = W, H
        self.x, self.y = 0.0, 0.6
        self.ppm = 105.0 * S
        self.ax, self.ay = W * 0.36, H * 0.58      # altta spike akışına yer kalır

    def follow(self, x, y, dt, k=3.0):
        a = 1 - math.exp(-k * dt)
        self.x += (x - self.x) * a
        self.y += (y - self.y) * a

    def to(self, x, y):
        return self.ax + (x - self.x) * self.ppm, self.ay - (y - self.y) * self.ppm

    def world_x(self, sx):
        return self.x + (sx - self.ax) / self.ppm

    def view(self):
        return self.world_x(-50), self.world_x(self.W + 50)


# ───────────────────────────────── arka plan ─────────────────────────────────
class Backdrop:
    def __init__(self, W, H):
        self.W, self.H = W, H
        self.sky = pygame.Surface((W, H))
        stops = [(0.0, (6, 8, 22)), (0.45, (22, 18, 52)), (0.72, (70, 38, 82)), (0.86, (150, 72, 88)),
                 (1.0, (60, 30, 60))]
        for y in range(H):
            t = y / H
            for (t0, c0), (t1, c1) in zip(stops, stops[1:]):
                if t0 <= t <= t1:
                    pygame.draw.line(self.sky, lerp(c0, c1, (t - t0) / (t1 - t0)), (0, y), (W, y))
                    break
        self.moon = glow_sprite(px(260), (255, 170, 150), 2.6)
        self.moon_core = glow_sprite(px(70), (255, 230, 210), 1.2)
        rng = np.random.default_rng(7)
        n = int(260 * S * S)
        self.stars = np.column_stack([rng.uniform(0, W * 2, n), rng.uniform(0, H * 0.62, n),
                                      rng.uniform(0.3, 1.0, n), rng.uniform(0, 6.28, n),
                                      rng.uniform(0.5, 2.5, n)])
        self.layers = []
        for par, base, amp, col, seed in [(0.04, 0.47, 120, (46, 34, 84), 1), (0.10, 0.56, 90, (34, 26, 66), 2),
                                          (0.20, 0.645, 60, (22, 18, 46), 3)]:
            r = np.random.default_rng(seed)
            waves = [(f / S * r.uniform(0.8, 1.25), r.uniform(0, 6.28), a)
                     for f, a in ((0.0022, 1.0), (0.0055, 0.5), (0.013, 0.18), (0.034, 0.06))]
            self.layers.append((par, base, amp * S, col, waves))
        self.haze = pygame.Surface((W, H), pygame.SRCALPHA)
        for y in range(H):
            t = (y - H * 0.45) / (H * 0.3)
            a = int(70 * max(0.0, 1 - abs(t - 0.75)))
            pygame.draw.line(self.haze, (255, 120, 140, a), (0, y), (W, y))
        # sönük yıldızlar gökyüzüne bir kez çizilir (2W genişlikte, kaydırarak sarmalanır);
        # yalnızca parlak olanlar her karede pırıldar
        sky2 = pygame.Surface((W * 2, H))
        sky2.blit(self.sky, (0, 0))
        sky2.blit(self.sky, (W, 0))
        faint = self.stars[:, 2] <= 0.85
        for x, y, b in zip(self.stars[faint, 0] % W, self.stars[faint, 1], self.stars[faint, 2]):
            v = int(200 * b)
            for ox in (0, W):
                sky2.set_at((int(x) + ox, int(y)), (v, v, min(255, v + 25)))
        for ox in (0, W):     # ay sabit: bir kez gömülür
            mx = int(W * 0.66) + ox
            my = int(H * 0.30)
            for spr in (self.moon, self.moon_core):
                r = spr.get_width() // 2
                sky2.blit(spr, (mx - r, my - r), special_flags=pygame.BLEND_ADD)
            pygame.draw.circle(sky2, (255, 236, 220), (mx, my), px(34))
        self.sky = sky2
        self.stars = self.stars[~faint]
        rows = [y for y in range(int(H * 0.74)) if self.haze.get_at((0, y)).a > 0]
        self.haze_y = rows[0] if rows else 0
        self.haze = self.haze.subsurface((0, self.haze_y, W, max(1, (rows[-1] - rows[0] + 1) if rows else 1))).copy()

    def draw(self, screen, cam, t):
        off = int(cam.x * cam.ppm * 0.01) % self.W
        screen.blit(self.sky, (0, 0), area=(off, 0, self.W, self.H))
        # parlak yıldızlar
        sx = (self.stars[:, 0] % self.W - off) % self.W
        tw = 0.55 + 0.45 * np.sin(t * self.stars[:, 4] + self.stars[:, 3])
        for x, y, b, k in zip(sx, self.stars[:, 1], self.stars[:, 2], tw):
            v = int(255 * b * k)
            screen.set_at((int(x), int(y)), (v, v, min(255, v + 25)))
            if b > 0.93:
                pygame.draw.circle(screen, (v // 2, v // 2, v // 2 + 20), (int(x), int(y)), 1)
        # dağlar (ön katmana doğru koyulaşır, üst kenarda ay ışığı)
        xs = np.arange(-10, self.W + 20, 6)
        for par, base, amp, col, waves in self.layers:
            u = xs + cam.x * cam.ppm * par
            h = sum(a * np.sin(u * f + p) for f, p, a in waves) / 1.74
            ys = self.H * base - (cam.y * cam.ppm * par * 0.6) - amp * (h + 0.6)
            ridge = list(zip(xs, ys))
            pygame.draw.polygon(screen, col, ridge + [(self.W + 20, self.H), (-10, self.H)])
            pygame.draw.aalines(screen, lerp(col, (255, 190, 200), 0.22), False, ridge)
        screen.blit(self.haze, (0, self.haze_y))


# ─────────────────────────────────── zemin ───────────────────────────────────
class GroundPainter:
    def __init__(self, W, H):
        self.W, self.H = W, H
        self.glow = pygame.Surface((W, H), pygame.SRCALPHA)

    def surface_points(self, cam, terrain):
        x0, x1 = cam.view()
        inner = terrain.xs[(terrain.xs > x0) & (terrain.xs < x1)]
        xs = np.concatenate([[x0], inner, [x1]])
        ys = terrain.y(xs)
        return [cam.to(x, y) for x, y in zip(xs, ys)]

    def draw(self, screen, cam, terrain, record=None, record_label="", start_line=True):
        pts = self.surface_points(cam, terrain)
        poly = pts + [(self.W + 60, self.H + 10), (-60, self.H + 10)]
        pygame.draw.polygon(screen, (12, 12, 26), poly)
        for off, col in ((px(14), (20, 20, 40)), (px(40), (17, 16, 34)), (px(90), (15, 14, 30))):
            pygame.draw.lines(screen, col, False, [(x, y + off) for x, y in pts], 2)
        # çimen tutamları
        x0, x1 = cam.view()
        step = 0.18
        k0 = int(math.floor(x0 / step))
        for k in range(k0, int(x1 / step) + 1):
            hsh = (k * 2654435761) & 0xFFFFFFFF
            if hsh % 3:
                continue
            wx = k * step + (hsh % 97) / 97 * step
            sx, sy = cam.to(wx, float(terrain.y(wx)))
            hgt = (4 + (hsh >> 8) % 9) * S
            lean = ((hsh >> 4) % 7 - 3) * 0.9 * S
            pygame.draw.line(screen, (40, 110, 120), (sx, sy), (sx + lean, sy - hgt), 1)
        # mesafe işaretleri
        for m in range(int(math.floor(x0)), int(x1) + 1):
            sx, sy = cam.to(m, float(terrain.y(m)))
            if m % 5 == 0:
                pygame.draw.line(screen, (70, 90, 130), (sx, sy + px(4)), (sx, sy + px(22)), 2)
                lab = text(f"{m} m", 13, (120, 140, 180))
                screen.blit(lab, (sx - lab.get_width() / 2, sy + px(24)))
            else:
                pygame.draw.line(screen, (45, 55, 85), (sx, sy + px(4)), (sx, sy + px(10)), 1)
        # neon kenar
        ys = [p[1] for p in pts]
        top = int(max(0, min(ys) - px(12)))
        band = pygame.Rect(0, top, self.W, int(min(self.H, max(ys) + px(12))) - top)
        if band.h > 0:
            self.glow.fill((0, 0, 0, 0), band)
            pygame.draw.lines(self.glow, (40, 140, 200, 70), False, pts, px(9))
            pygame.draw.lines(self.glow, (60, 200, 255, 110), False, pts, px(4))
            screen.blit(self.glow, band.topleft, area=band, special_flags=pygame.BLEND_ADD)
        pygame.draw.aalines(screen, (150, 240, 255), False, pts)
        for bx0, bx1, top in terrain.blocks:              # oturulabilen kutular
            (sx0, sy0), (sx1, sy1) = cam.to(bx0, top), cam.to(bx1, 0)
            box = pygame.Rect(sx0, sy0, sx1 - sx0, sy1 - sy0)
            pygame.draw.rect(screen, (30, 34, 66), box, border_radius=px(4))
            pygame.draw.rect(screen, (150, 240, 255), box, 1, border_radius=px(4))
        # başlangıç çizgisi
        sx, sy = cam.to(0, 0)
        for y in (range(int(sy) - px(260), int(sy), px(10)) if start_line else ()):
            pygame.draw.line(screen, (90, 200, 255), (sx, y), (sx, y + px(5)), 2)
        if start_line:
            lab = text("BAŞLANGIÇ", 12, (120, 200, 255), True)
            screen.blit(lab, (sx - lab.get_width() / 2, sy - px(280)))
        # rekor çizgisi
        if record is not None and record > 0.5:
            gy = float(terrain.y(record))
            sx, sy = cam.to(record, gy)
            if -100 < sx < self.W + 100:
                for y in range(int(sy) - px(300), int(sy), px(12)):
                    pygame.draw.line(screen, (255, 200, 80), (sx, y), (sx, y + px(7)), 2)
                flag = [(sx, sy - px(300)), (sx + px(34), sy - px(290)), (sx, sy - px(280))]
                pygame.draw.polygon(screen, (255, 200, 80), flag)
                lab = text(record_label, 13, (255, 215, 120), True)
                screen.blit(lab, (sx + px(8), sy - px(276)))


# ────────────────────────────────── yaratıklar ──────────────────────────────────
_SIDE = {"far": 0, "mid": 1, "near": 2}


# giysili gövdede ton -> (doygunluk çarpanı, parlaklık); renk yine soyun rengidir
_TONES = {"ten": (0.36, 1.0), "saç": (0.75, 0.30), "üst": (0.80, 0.86), "alt": (0.70, 0.44), "ayakkabı": (0.10, 0.96)}


class CreaturePainter:
    def __init__(self, plan):
        self.plan = plan
        self.dressed = any(p.tone for p in plan.parts)
        self.order = sorted(range(len(plan.parts)),
                            key=lambda i: (_SIDE[plan.parts[i].side], plan.parts[i].kind == "torso"))
        self.glows = {}
        self._col_cache = {}
        self._loc = None
        with_head = [i for i, p in enumerate(plan.parts) if p.extras]
        torso_heads = [i for i in with_head if plan.parts[i].kind == "torso"]
        self.eye_part = torso_heads[0] if torso_heads else (with_head[-1] if with_head else -1)

    def _colors(self, hue, style):
        key = (round(hue, 3), style)
        cached = self._col_cache.get(key)
        if cached is not None:
            return cached
        out = []
        for p in self.plan.parts:
            if style == "dead":
                c = hsv(hue, 0.18, 0.30 if p.side == "far" else 0.40)
            elif p.kind == "torso":
                c = hsv(hue, 0.50, 0.98)
            elif p.side == "far":
                c = hsv(hue, 0.55, 0.50)
            elif p.kind == "foot":
                c = hsv(hue + 0.04, 0.40, 0.92)
            else:
                c = hsv(hue, 0.62, 0.85)
            out.append(c)
        edges = [lerp(c, (255, 255, 255), 0.45) for c in out]
        self._col_cache[key] = (out, edges)
        return out, edges

    def _local(self, world):
        """Parçaların gövdeye göre yerel geometrisi: tüm yaratıklarda aynı, bir kez okunur."""
        if self._loc is None:
            loc = []
            for p in self.plan.parts:
                ox, oy = p.origin
                loc.append(((p.a[0] - ox, p.a[1] - oy), (p.b[0] - ox, p.b[1] - oy), p.r, p.rb,
                            [((e[0][0] - ox, e[0][1] - oy), e[1]) for e in p.extras]))
            self._loc = loc
        return self._loc

    def geometry(self, world, c, cam):
        """Her parça için ekran uzayında (a, b, r_a, r_b, ekstralar, açı)."""
        ppm, cx, cy, ax, ay = cam.ppm, cam.x, cam.y, cam.ax, cam.ay
        geo = []
        for body, ((lax, lay), (lbx, lby), r, r2, extras) in zip(world.bodies[c], self._local(world)):
            x, y = body.position
            ang = body.angle
            ca, sa = math.cos(ang), math.sin(ang)
            ox, oy = ax + (x - cx) * ppm, ay - (y - cy) * ppm
            ca_p, sa_p = ca * ppm, sa * ppm
            a = (ox + ca_p * lax - sa_p * lay, oy - (sa_p * lax + ca_p * lay))
            b = (ox + ca_p * lbx - sa_p * lby, oy - (sa_p * lbx + ca_p * lby))
            ex = [((ox + ca_p * ex_ - sa_p * ey_, oy - (sa_p * ex_ + ca_p * ey_)), er * ppm)
                  for (ex_, ey_), er in extras]
            geo.append((a, b, r * ppm, r2 * ppm, ex, ang))
        return geo

    @staticmethod
    def _capsule(surf, a, b, r, r2, col, aa=False, edge=None):
        dx, dy = b[0] - a[0], b[1] - a[1]
        L = math.hypot(dx, dy) or 1e-6
        dx, dy = dx / L, dy / L
        s = max(-1.0, min(1.0, (r - r2) / L))         # konik uzuvda teğet noktaları kalın uçtan inceye kayar
        k = math.sqrt(1 - s * s)
        ux, uy, vx, vy = s * dx - k * dy, s * dy + k * dx, s * dx + k * dy, s * dy - k * dx
        poly = [(a[0] + ux * r, a[1] + uy * r), (b[0] + ux * r2, b[1] + uy * r2),
                (b[0] + vx * r2, b[1] + vy * r2), (a[0] + vx * r, a[1] + vy * r)]
        if aa:
            ipoly = [(int(px), int(py)) for px, py in poly]
            gfxdraw.filled_polygon(surf, ipoly, col)
            for (px, py), q in ((a, r), (b, r2)):
                gfxdraw.filled_circle(surf, int(px), int(py), max(1, int(q)), col)
                gfxdraw.aacircle(surf, int(px), int(py), max(1, int(q)), edge or col)
            gfxdraw.aapolygon(surf, ipoly, col)
            if edge:
                pygame.draw.aaline(surf, edge, poly[0], poly[1])
                pygame.draw.aaline(surf, edge, poly[2], poly[3])
        else:
            pygame.draw.polygon(surf, col, poly)
            pygame.draw.circle(surf, col, a, r)
            pygame.draw.circle(surf, col, b, r2)

    # ── giysili gövde ──
    def _pieces(self):
        """Çizim sırasıyla kapsüller. Aynı öbek (uzak kol, uzak bacak, gövde, yakın bacak, yakın kol)
        ortak dış çizgi alır; böylece uzuvlar gövdenin önünde ve arkasında seçilir."""
        if not hasattr(self, "_pc"):
            def layer(p):
                return {"far": 0, "mid": 2, "near": 4}[p.side] + (p.kind == "arm") * (1 if p.side == "near" else -1)
            parts = sorted(enumerate(self.plan.parts), key=lambda e: (layer(e[1]), e[1].kind != "head"))
            rows = [(i, layer(p), p.side == "far", a, b, ra, rb, tone) for i, p in parts
                    for a, b, ra, rb, tone in [(p.a, p.b, p.r, p.rb, p.tone)] + p.decor]
            org = np.array([self.plan.parts[row[0]].origin for row in rows])
            self._pc = {"part": np.array([row[0] for row in rows]), "layer": [row[1] for row in rows],
                        "look": [(row[7], row[2]) for row in rows],
                        "A": np.array([row[3] for row in rows]) - org, "B": np.array([row[4] for row in rows]) - org,
                        "r": np.array([row[5] for row in rows]), "r2": np.array([row[6] for row in rows])}
            self._pc["ghost"] = self._ghost_pieces(rows, parts)
        return self._pc

    def _ghost_pieces(self, rows, parts):
        """Kalabalık için sade çizim: [(kapsül, a ucu, b ucu)]. Uzak yandaki süsler ve küçük
        parçalar atlanır; komşu kapsülün örttüğü uç daireleri çizilmez."""
        own = {i: k for k, i in reversed(list(enumerate(row[0] for row in rows)))}      # parçanın kendi kapsülü
        keep = [k for k, row in enumerate(rows)
                if own[row[0]] == k or (not row[2] and max(row[5], row[6]) > 0.049)]
        names = {p.name: i for i, p in parts}
        hinge = {frozenset((names[j.parent], names[j.child])) for j in self.plan.hinges}
        out, drawn = [], []
        for k in keep:
            ends = []
            for q, r in ((rows[k][3], rows[k][5]), (rows[k][4], rows[k][6])):
                hidden = any(math.dist(q, q2) + r <= r2 + 0.003 for i2, q2, r2 in drawn
                             if i2 == rows[k][0] or frozenset((i2, rows[k][0])) in hinge)
                ends.append(not hidden)
                if not hidden:
                    drawn.append((rows[k][0], q, r))
            out.append((k, *ends))
        return out

    def _tones(self, hue, style):
        key = (round(hue, 3), style, "ton")
        if key not in self._col_cache:
            out = []
            for tone, far in self._pieces()["look"]:
                k, v = _TONES[tone]
                if style == "dead":
                    k, v = k * 0.35, v * 0.45
                out.append(hsv(hue, k, v * (0.50 if far else 1.0)))
            self._col_cache[key] = out
        return self._col_cache[key]

    @staticmethod
    def _shape(ax, ay, bx, by, r, r2):
        """Konik kapsüllerin dört teğet noktası: dizi (..., 4, 2)."""
        dx, dy = bx - ax, by - ay
        ln = np.hypot(dx, dy) + 1e-9
        dx, dy = dx / ln, dy / ln
        s = np.clip((r - r2) / ln, -1.0, 1.0)
        k = np.sqrt(1 - s * s)
        ux, uy, vx, vy = s * dx - k * dy, s * dy + k * dx, s * dx + k * dy, s * dy - k * dx
        return np.stack([np.stack([ax + ux * r, ay + uy * r], -1), np.stack([bx + ux * r2, by + uy * r2], -1),
                         np.stack([bx + vx * r2, by + vy * r2], -1), np.stack([ax + vx * r, ay + vy * r], -1)], -2)

    def _screen(self, bodies, cam):
        """(yaratık, kapsül) uç noktaları ekran uzayında."""
        pc = self._pieces()
        n = len(self.plan.parts)
        pos = np.array([tuple(b.position) for b in bodies]).reshape(-1, n, 2)[:, pc["part"]]
        ang = np.fromiter((b.angle for b in bodies), float, len(bodies)).reshape(-1, n)[:, pc["part"]]
        ca, sa = np.cos(ang) * cam.ppm, np.sin(ang) * cam.ppm
        ox, oy = cam.ax + (pos[..., 0] - cam.x) * cam.ppm, cam.ay - (pos[..., 1] - cam.y) * cam.ppm
        return [v for L in (pc["A"], pc["B"])
                for v in (ox + ca * L[:, 0] - sa * L[:, 1], oy - (sa * L[:, 0] + ca * L[:, 1]))]

    def _draw_dressed(self, surf, world, c, cam, hue, style):
        """Seçili yaratık: iki kat çözünürlükte çizilip küçültülür, kenarlar yumuşak olur."""
        pc, cols, k = self._pieces(), self._tones(hue, style), 2
        ax, ay, bx, by = (v[0] for v in self._screen(world.bodies[c], cam))
        r, r2 = np.maximum(pc["r"] * cam.ppm, 1.2), np.maximum(pc["r2"] * cam.ppm, 1.2)
        pad = float(r.max()) + 4
        x0, y0 = math.floor(min(ax.min(), bx.min()) - pad), math.floor(min(ay.min(), by.min()) - pad)
        w, h = int(max(ax.max(), bx.max()) + pad - x0) + 1, int(max(ay.max(), by.max()) + pad - y0) + 1
        if not surf.get_rect().colliderect((x0, y0, w, h)):
            return
        line = hsv(hue, 0.75, 0.16 if style != "dead" else 0.10)
        big = pygame.Surface((w * k, h * k), pygame.SRCALPHA)
        big.fill((*line, 0))
        ax, bx, ay, by = (ax - x0) * k, (bx - x0) * k, (ay - y0) * k, (by - y0) * k
        rim = max(2.0, 0.011 * cam.ppm * k)
        fill = (r * k, r2 * k, self._shape(ax, ay, bx, by, r * k, r2 * k))
        edge = (r * k + rim, r2 * k + rim, self._shape(ax, ay, bx, by, r * k + rim, r2 * k + rim))
        for layer in sorted(set(pc["layer"])):
            here = [i for i, v in enumerate(pc["layer"]) if v == layer]
            for (ra, rb, quad), flat in ((edge, line), (fill, None)):
                for i in here:
                    col = flat or cols[i]
                    pygame.draw.polygon(big, col, quad[i].tolist())
                    pygame.draw.circle(big, col, (ax[i], ay[i]), ra[i])
                    pygame.draw.circle(big, col, (bx[i], by[i]), rb[i])
        surf.blit(pygame.transform.smoothscale(big, (w, h)), (x0, y0))
        for i, p in enumerate(self.plan.parts):           # göz: yüzün önünde, burnun üstünde
            if p.kind == "head":
                b = world.bodies[c][i]
                ca, sa = math.cos(b.angle), math.sin(b.angle)
                lx, ly = p.a[0] + 0.048 - p.origin[0], p.a[1] - 0.014 - p.origin[1]
                sx, sy = cam.to(b.position.x + ca * lx - sa * ly, b.position.y + sa * lx + ca * ly)
                self._eye(surf, sx, sy, 0.052 * cam.ppm, b.angle, style)

    def _many_dressed(self, surf, world, cs, cam, hues, alive):
        pc = self._pieces()
        r, r2 = np.maximum(pc["r"] * cam.ppm, 1.2), np.maximum(pc["r2"] * cam.ppm, 1.2)
        ax, ay, bx, by = self._screen([b for c in cs for b in world.bodies[c]], cam)
        quads = self._shape(ax, ay, bx, by, r, r2).tolist()
        A, B = np.stack([ax, ay], -1).tolist(), np.stack([bx, by], -1).tolist()
        rl, rl2 = r.tolist(), r2.tolist()
        poly, circ = pygame.draw.polygon, pygame.draw.circle
        for k, c in enumerate(cs):
            cols, q, a, b = self._tones(hues[c], "ghost" if alive[c] else "dead"), quads[k], A[k], B[k]
            for i, start, end in pc["ghost"]:
                col = cols[i]
                poly(surf, col, q[i])
                if start:
                    circ(surf, col, a[i], rl[i])
                if end:
                    circ(surf, col, b[i], rl2[i])

    def draw(self, surf, world, c, cam, hue, style="ghost"):
        if self.dressed:
            return self._draw_dressed(surf, world, c, cam, hue, style)
        geo = self.geometry(world, c, cam)
        cols, edges = self._colors(hue, style)
        hero = style == "hero"
        for i in self.order:
            a, b, r, r2, ex, ang = geo[i]
            col = cols[i]
            edge = edges[i] if hero else None
            self._capsule(surf, a, b, max(r, 1.5), max(r2, 1.5), col, aa=hero, edge=edge)
            for k, ((cx, cy), er) in enumerate(ex):
                if hero:
                    gfxdraw.filled_circle(surf, int(cx), int(cy), int(er), col)
                    gfxdraw.aacircle(surf, int(cx), int(cy), int(er), edge)
                else:
                    pygame.draw.circle(surf, col, (cx, cy), er)
            if i == self.eye_part and ex:
                (cx, cy), er = ex[0] if len(ex) == 1 or self.plan.parts[i].kind != "torso" else \
                    max(ex, key=lambda e: e[1])
                if er > 3:
                    self._eye(surf, cx, cy, er, ang, style)
        return geo

    def draw_many(self, surf, world, cs, cam, hues, alive):
        """Hayalet yaratıkları toplu çizer: geometri tüm yaratıklar için tek numpy geçişinde."""
        if not cs:
            return
        if self.dressed:
            return self._many_dressed(surf, world, cs, cam, hues, alive)
        loc = self._local(world)
        if not hasattr(self, "_LA"):
            self._LA = np.array([l[0] for l in loc])
            self._LB = np.array([l[1] for l in loc])
            self._R, self._R2 = np.array([l[2] for l in loc]), np.array([l[3] for l in loc])
            self._EX = [(i, np.array(e[0]), e[1]) for i, l in enumerate(loc) for e in l[4]]
        nb = len(loc)
        bodies = [b for c in cs for b in world.bodies[c]]
        pos = np.array([tuple(b.position) for b in bodies]).reshape(len(cs), nb, 2)
        ang = np.fromiter((b.angle for b in bodies), float, len(bodies)).reshape(len(cs), nb)
        ca, sa = np.cos(ang) * cam.ppm, np.sin(ang) * cam.ppm
        ox = cam.ax + (pos[..., 0] - cam.x) * cam.ppm
        oy = cam.ay - (pos[..., 1] - cam.y) * cam.ppm

        def tf(L):
            return ox + ca * L[:, 0] - sa * L[:, 1], oy - (sa * L[:, 0] + ca * L[:, 1])

        axs, ays = tf(self._LA)
        bxs, bys = tf(self._LB)
        r, r2 = np.maximum(self._R * cam.ppm, 1.5), np.maximum(self._R2 * cam.ppm, 1.5)
        quads = self._shape(axs, ays, bxs, bys, r, r2).tolist()
        A = np.stack([axs, ays], -1).tolist()
        B = np.stack([bxs, bys], -1).tolist()
        rl, rl2 = r.tolist(), r2.tolist()
        ex = []
        for i, off, er in self._EX:
            exx = ox[:, i] + ca[:, i] * off[0] - sa[:, i] * off[1]
            eyy = oy[:, i] - (sa[:, i] * off[0] + ca[:, i] * off[1])
            ex.append((i, np.stack([exx, eyy], -1).tolist(), er * cam.ppm))
        poly, circ = pygame.draw.polygon, pygame.draw.circle
        for k, c in enumerate(cs):
            cols, _ = self._colors(hues[c], "ghost" if alive[c] else "dead")
            q, a, b = quads[k], A[k], B[k]
            for i in self.order:
                col = cols[i]
                poly(surf, col, q[i])
                circ(surf, col, a[i], rl[i])
                circ(surf, col, b[i], rl2[i])
            for i, pts, er in ex:
                circ(surf, cols[i], pts[k], er)

    @staticmethod
    def _eye(surf, cx, cy, r, ang, style):
        ca, sa = math.cos(ang), math.sin(ang)
        ox, oy = 0.38 * r, 0.22 * r
        ex, ey = cx + ca * ox - sa * oy, cy - (sa * ox + ca * oy)
        if style == "dead":
            d = r * 0.18
            pygame.draw.line(surf, (20, 20, 30), (ex - d, ey - d), (ex + d, ey + d), 2)
            pygame.draw.line(surf, (20, 20, 30), (ex - d, ey + d), (ex + d, ey - d), 2)
            return
        pygame.draw.circle(surf, (250, 250, 255), (ex, ey), max(1.5, r * 0.30))
        pygame.draw.circle(surf, (15, 15, 25), (ex + ca * r * 0.10, ey - sa * r * 0.10), max(1, r * 0.15))

    def joint_points(self, world, c, cam):
        pts = []
        for pi, (lx, ly) in world.joint_local:
            body = world.bodies[c][pi]
            x, y = body.position
            ca, sa = math.cos(body.angle), math.sin(body.angle)
            pts.append(cam.to(x + ca * lx - sa * ly, y + sa * lx + ca * ly))
        return pts

    def effort_glow(self, screen, world, c, cam, fired=None):
        """Eklem ışığı kas zorlanması; `fired` (eklem, 0–1): motor spike sıklığı, halkanın çapı ve parlaklığı."""
        pts = self.joint_points(world, c, cam)
        for (sx, sy), f in zip(pts, fired if fired is not None else ()):
            if f > 0.05:
                pygame.draw.circle(screen, lerp((120, 90, 60), (255, 225, 130), f), (sx, sy), px(7 + 13 * f), 2)
        for (sx, sy), e in zip(pts, np.abs(world.effort[c])):
            e = float(min(1.0, e))
            lvl = int(e * 7)
            g = self.glows.get(lvl)
            if g is None:
                col = lerp((60, 200, 255), (255, 150, 40), lvl / 7) if lvl < 6 else (255, 70, 50)
                g = self.glows[lvl] = glow_sprite(px(8 + lvl * 2), col, 2.0)
            r = g.get_width() // 2
            screen.blit(g, (sx - r, sy - r), special_flags=pygame.BLEND_ADD)
            pygame.draw.circle(screen, (255, 255, 255), (sx, sy), px(2))


# ───────────────────────────────── parçacıklar ─────────────────────────────────
class Particles:
    MAX = 700

    def __init__(self):
        self.p = np.zeros((0, 2))
        self.v = np.zeros((0, 2))
        self.life = np.zeros(0)
        self.maxlife = np.zeros(0)
        self.col = np.zeros((0, 3))
        self.size = np.zeros(0)

    def spawn(self, x, y, n, color, speed=1.0, up=1.0, life=0.8, size=2.5, rng=np.random):
        ang = rng.uniform(0.15 * math.pi, 0.85 * math.pi, n) if up else rng.uniform(0, 2 * math.pi, n)
        spd = rng.uniform(0.2, 1.0, n) * speed
        v = np.column_stack([np.cos(ang) * spd, np.sin(ang) * spd])
        if up and up != 1.0:
            v[:, 1] *= up
        p = np.column_stack([np.full(n, x) + rng.normal(0, 0.03, n), np.full(n, y) + 0.02])
        lf = rng.uniform(0.5, 1.0, n) * life
        self.p = np.vstack([self.p, p])[-self.MAX:]
        self.v = np.vstack([self.v, v])[-self.MAX:]
        self.life = np.concatenate([self.life, lf])[-self.MAX:]
        self.maxlife = np.concatenate([self.maxlife, lf])[-self.MAX:]
        self.col = np.vstack([self.col, np.tile(color, (n, 1))])[-self.MAX:]
        self.size = np.concatenate([self.size, rng.uniform(0.6, 1.3, n) * size])[-self.MAX:]

    def update(self, dt, gravity=-2.5):
        if not len(self.life):
            return
        self.v[:, 1] += gravity * dt
        self.v *= (1 - 1.8 * dt)
        self.p += self.v * dt
        self.life -= dt
        k = self.life > 0
        self.p, self.v, self.life, self.maxlife, self.col, self.size = (
            self.p[k], self.v[k], self.life[k], self.maxlife[k], self.col[k], self.size[k])

    def draw(self, layer, cam):
        if not len(self.life):
            return
        k = self.life / self.maxlife
        at = np.column_stack(cam.to(self.p[:, 0], self.p[:, 1])).tolist()
        col = np.column_stack([self.col, 200 * k]).astype(int).tolist()
        for c, p, r in zip(col, at, np.maximum(1.0, (self.size * k + 0.5) * S).tolist()):
            pygame.draw.circle(layer, c, p, r)


class Trail:
    def __init__(self, n=140):
        self.pts = deque(maxlen=n)

    def push(self, x, y):
        if not self.pts or abs(self.pts[-1][0] - x) + abs(self.pts[-1][1] - y) > 0.02:
            self.pts.append((x, y))

    def clear(self):
        self.pts.clear()

    def draw(self, layer, cam, color):
        n = len(self.pts)
        if n < 2:
            return
        prev = cam.to(*self.pts[0])
        for i in range(1, n):
            cur = cam.to(*self.pts[i])
            t = i / n
            pygame.draw.line(layer, (*color, int(160 * t * t)), prev, cur, max(1, int(5 * S * t)))
            prev = cur
