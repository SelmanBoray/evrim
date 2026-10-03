"""Arayüz kartları: ilerleme grafiği, canlı beyin, liderler, soy havuzu, kronik.

Tüm sabit koordinatlar 1600×900 tasarım birimindedir ve px() ile ölçeklenir.
"""
import math

import numpy as np
import pygame

from .render import hsv, lerp, spaced, text
from .ui import px

BG = (12, 15, 30)
EDGE = (60, 70, 110)
DIM = (120, 130, 165)
MINT = (110, 255, 200)
LAV = (150, 140, 255)
GOLD = (255, 205, 90)
WARM = (255, 160, 70)
COOL = (70, 170, 255)


def card(screen, rect, title, accent=MINT, alpha=215):
    x, y, w, h = rect
    s = pygame.Surface((w, h), pygame.SRCALPHA)
    pygame.draw.rect(s, (*BG, alpha), (0, 0, w, h), border_radius=px(14))
    pygame.draw.rect(s, (*EDGE, 160), (0, 0, w, h), 1, border_radius=px(14))
    pygame.draw.line(s, (*accent, 200), (px(16), 0), (px(60), 0), 2)
    screen.blit(s, (x, y))
    if title:
        screen.blit(spaced(title, 12, DIM, True, 2), (x + px(16), y + px(11)))


def pill(screen, x, y, label, col, fill_alpha=50, size=13):
    t = text(label, size, col, True)
    w, h = t.get_width() + px(20), t.get_height() + px(6)
    s = pygame.Surface((w, h), pygame.SRCALPHA)
    pygame.draw.rect(s, (*col, fill_alpha), (0, 0, w, h), border_radius=h // 2)
    pygame.draw.rect(s, (*col, 160), (0, 0, w, h), 1, border_radius=h // 2)
    screen.blit(s, (x, y))
    screen.blit(t, (x + px(10), y + px(3)))
    return w


# ─────────────────────────────── ilerleme grafiği ───────────────────────────────
class Graph:
    def __init__(self, w, h):
        self.w, self.h = w, h
        self.cache_key = None
        self.surf = None

    def draw(self, screen, x, y, history, record):
        key = (len(history), record)
        if key != self.cache_key:
            self.cache_key = key
            self.surf = self._render(history, record)
        card(screen, (x, y, self.w, self.h), "İLERLEME")
        screen.blit(self.surf, (x, y))

    def _render(self, H, record):
        w, h = self.w, self.h
        s = pygame.Surface((w, h), pygame.SRCALPHA)
        L, R, T, B = px(44), px(14), px(40), px(26)
        pw, ph = w - L - R, h - T - B
        # açıklama
        lx = w - px(16)
        for lab, col in (("ortalama", LAV), ("en iyi", MINT)):
            t = text(lab, 12, col)
            lx -= t.get_width()
            s.blit(t, (lx, px(10)))
            pygame.draw.circle(s, col, (lx - px(8), px(18)), px(4))
            lx -= px(22)
        if len(H) < 2:
            msg = text("ilk nesiller değerlendiriliyor…", 13, DIM)
            s.blit(msg, (L + pw / 2 - msg.get_width() / 2, T + ph / 2 - px(8)))
            return s
        best = np.array([e["best"] for e in H])
        mean = np.array([e["mean"] for e in H])
        top = max(1.0, record or 0, best.max()) * 1.12
        bot = min(0.0, mean.min())
        n = len(H)

        def pt(i, v):
            return L + pw * i / (n - 1), T + ph * (1 - (v - bot) / (top - bot))

        # ızgara
        for k in range(5):
            v = bot + (top - bot) * k / 4
            _, yy = pt(0, v)
            pygame.draw.line(s, (40, 46, 75, 255), (L, yy), (L + pw, yy), 1)
            lab = text(f"{v:.0f}", 11, (95, 105, 140))
            s.blit(lab, (L - px(8) - lab.get_width(), yy - px(7)))
        g0, g1 = text(f"nesil {H[0]['gen']}", 11, (95, 105, 140)), text(f"{H[-1]['gen']}", 11, (95, 105, 140))
        s.blit(g0, (L, h - B + px(6)))
        s.blit(g1, (L + pw - g1.get_width(), h - B + px(6)))
        # rekor çizgisi
        if record:
            _, ry = pt(0, record)
            for xx in range(L, L + pw, px(8)):
                pygame.draw.line(s, (*GOLD, 180), (xx, ry), (xx + px(4), ry), 1)
        bp = [pt(i, v) for i, v in enumerate(best)]
        mp = [pt(i, v) for i, v in enumerate(mean)]
        _, y0 = pt(0, max(bot, 0))
        area = pygame.Surface((w, h), pygame.SRCALPHA)
        pygame.draw.polygon(area, (*MINT, 38), bp + [(bp[-1][0], y0), (bp[0][0], y0)])
        s.blit(area, (0, 0))
        pygame.draw.lines(s, LAV, False, mp, 2)
        pygame.draw.lines(s, MINT, False, bp, 2)
        pygame.draw.circle(s, MINT, bp[-1], px(4))
        lab = text(f"{best[-1]:.1f} m", 12, MINT, True)
        s.blit(lab, (min(bp[-1][0] - lab.get_width() - px(6), w - lab.get_width() - px(6)), bp[-1][1] - px(20)))
        return s


# ──────────────────────────────── canlı beyin ────────────────────────────────
class BrainView:
    def __init__(self, w, h, plan, groups):
        self.w, self.h = w, h
        self.plan = plan
        self.groups = groups
        self.key = None
        self.lines1 = self.lines2 = None
        labels = []
        for j in plan.joints:
            n = j.name
            side = ""
            if n[-1] in "YU" and n[:-1]:
                side = n[-1]
                n = n[:-1]
            labels.append((n, side))
        self.out_labels = labels

    def draw(self, screen, x, y, world, c, name, hue):
        """Kart 30 Hz'de yeniden çizilir; aktivasyonlar yumuşak değiştiği için fark edilmez."""
        self.tick = getattr(self, "tick", 0) + 1
        key = (id(world), c, name)
        if getattr(self, "cache", None) is None or self.tick % 2 == 0 or key != self.cache_key:
            self.cache_key = key
            self.cache = pygame.Surface((self.w, self.h), pygame.SRCALPHA)
            self._render(self.cache, 0, 0, world, c, name, hue)
        screen.blit(self.cache, (x, y))

    def _render(self, screen, x, y, world, c, name, hue):
        card(screen, (x, y, self.w, self.h), "BEYİN", hsv(hue, 0.5, 1.0))
        nm = text(name, 13, hsv(hue, 0.35, 1.0), True)
        screen.blit(nm, (x + self.w - nm.get_width() - px(16), y + px(9)))
        br = world.brains
        if br.hidden is None or not hasattr(world, "last_x"):
            return
        W1, W2 = br.W1[c], br.W2[c]
        xin, hid, out = world.last_x[c], br.hidden[c], br.out[c]
        n_in, H, n_out = W1.shape[1], W1.shape[0], W2.shape[0]
        top, bottom = y + px(40), y + self.h - px(30)
        xi, xh, xo = x + px(92), x + px(190), x + px(262)

        def col_y(n, i):
            if n == 1:
                return (top + bottom) / 2
            return top + (bottom - top) * i / (n - 1)

        pin = [(xi, col_y(n_in, i)) for i in range(n_in)]
        ph = [(xh, col_y(H, i)) for i in range(H)]
        po = [(xo, col_y(n_out, i)) for i in range(n_out)]

        if self.key != (id(world), c):
            self.key = (id(world), c)
            flat = np.abs(W1).ravel()
            idx = np.argsort(-flat)[:150]
            self.lines1 = [(k % n_in, k // n_in, W1.flat[k]) for k in idx]
            self.lines2 = [(hh, o, W2[o, hh]) for o in range(n_out) for hh in range(H)]
            self.wmax1 = max(1e-6, flat[idx[0]])
            self.wmax2 = max(1e-6, np.abs(W2).max())

        layer = pygame.Surface((self.w, self.h), pygame.SRCALPHA)
        ox, oy = x, y

        def line(a, b, w, act, wmax):
            k = min(1.0, abs(w) / wmax) * min(1.0, 0.15 + abs(act))
            col = WARM if w * act >= 0 else COOL
            pygame.draw.aaline(layer, (*col, int(25 + 200 * k * k)), (a[0] - ox, a[1] - oy), (b[0] - ox, b[1] - oy))

        for i, hh, w in self.lines1:
            line(pin[i], ph[hh], w, xin[i], self.wmax1)
        for hh, o, w in self.lines2:
            line(ph[hh], po[o], w, hid[hh], self.wmax2)
        screen.blit(layer, (x, y))

        def node(p, a, r):
            a = float(np.clip(a, -1, 1))
            c0 = lerp((30, 36, 60), WARM if a > 0 else COOL, abs(a))
            pygame.draw.circle(screen, c0, p, r)
            pygame.draw.circle(screen, lerp(c0, (255, 255, 255), 0.4), p, r, 1)

        for p, a in zip(pin, xin):
            node(p, a, px(3))
        for p, a in zip(ph, hid):
            node(p, a, px(4))
        for (nx, ny), a, (lab, side) in zip(po, out, self.out_labels):
            node((nx, ny), a, px(5))
            # çıktı çubuğu: hedef açı
            bx = nx + px(12)
            pygame.draw.rect(screen, (35, 40, 65), (bx, ny - px(3), px(30), px(6)), border_radius=px(3))
            mid = bx + px(15)
            ww = int(px(15) * float(a))
            pygame.draw.rect(screen, WARM if a > 0 else COOL, (min(mid, mid + ww), ny - px(3), abs(ww), px(6)),
                             border_radius=px(3))
            t = text(lab, 11, (200, 205, 225) if side != "U" else (130, 135, 160))
            screen.blit(t, (bx + px(36), ny - px(8)))
        # girdi grup etiketleri
        i = 0
        for lab, n in self.groups:
            if n == 0:
                continue
            ya, yb = pin[i][1], pin[i + n - 1][1]
            pygame.draw.line(screen, (70, 80, 115), (xi - px(10), ya), (xi - px(10), yb), 1)
            t = text(lab, 11, DIM)
            screen.blit(t, (xi - px(16) - t.get_width(), (ya + yb) / 2 - px(8)))
            i += n
        f = float(br.freq[c])
        t = text(f"iç ritim  {f:.2f} Hz", 11, DIM)
        screen.blit(t, (x + px(16), y + self.h - px(22)))
        t2 = text("sıcak: uyarıcı · soğuk: baskılayıcı", 11, (90, 100, 135))
        screen.blit(t2, (x + self.w - t2.get_width() - px(16), y + self.h - px(22)))


# ─────────────────────────────────── liderler ───────────────────────────────────
def leaderboard(screen, x, y, w, h, rows, title="LİDERLER"):
    """rows: [(isim, ton, mesafe, hayatta)]"""
    card(screen, (x, y, w, h), title)
    if not rows:
        return
    m = max(1.0, max(r[2] for r in rows))
    yy = y + px(38)
    rh = (h - px(46)) / max(len(rows), 1)
    for k, (nm, hue, d, alive) in enumerate(rows):
        c = hsv(hue, 0.6, 1.0) if alive else hsv(hue, 0.2, 0.55)
        screen.blit(text(f"{k + 1}", 13, GOLD if k == 0 else DIM, True), (x + px(16), yy))
        pygame.draw.circle(screen, c, (x + px(42), yy + px(10)), px(6))
        nt = text(nm, 13, (225, 230, 245) if alive else (140, 145, 165))
        screen.blit(nt, (x + px(56), yy + px(1)))
        if not alive:
            screen.blit(text("düştü", 10, (255, 110, 110)), (x + px(62) + nt.get_width(), yy + px(4)))
        bx, bw = x + px(214), w - px(214 + 74)
        pygame.draw.rect(screen, (30, 34, 58), (bx, yy + px(7), bw, px(6)), border_radius=px(3))
        pygame.draw.rect(screen, c, (bx, yy + px(7), max(2, int(bw * max(0, d) / m)), px(6)), border_radius=px(3))
        lab = text(f"{d:5.1f} m", 13, (235, 240, 250), True)
        screen.blit(lab, (x + w - px(16) - lab.get_width(), yy + px(1)))
        yy += rh


# ─────────────────────────────────── soy havuzu ───────────────────────────────────
def lineage_bar(screen, x, y, w, pop):
    shares = pop.lineage_shares()
    total = sum(n for _, n in shares)
    screen.blit(spaced("SOY HAVUZU", 12, DIM, True, 2), (x, y))
    info = text(f"{len(shares)} aile hayatta", 12, (110, 120, 155))
    screen.blit(info, (x + w - info.get_width(), y))
    by, bh = y + px(22), px(16)
    xx = x
    # her birey ayrı dilim: aile içinde renk sapmaları görünsün
    counts = dict(shares)
    order = sorted(range(len(pop.lineage)),
                   key=lambda i: (-counts[pop.lineage[i]], pop.lineage[i], pop.drift[i]))
    seg = w / len(order)
    for i in order:
        pygame.draw.rect(screen, hsv(pop.hue(i), 0.62, 0.95), (int(xx), by, int(seg) + 1, bh))
        xx += seg
    pygame.draw.rect(screen, (20, 22, 40), (x, by, w, bh), 1, border_radius=3)
    lx = x
    for lid, n in shares[:3]:
        pct = 100 * n / total
        if pct < 6:
            break
        t = text(f"{pop.surnames[lid]} %{pct:.0f}", 12, hsv(pop.base_hue[lid], 0.45, 1.0), True)
        screen.blit(t, (lx, by + bh + px(4)))
        lx += w * n / total


# ─────────────────────────────────── kronik ───────────────────────────────────
class Chronicle:
    def __init__(self):
        self.items = []     # (nesil, metin, renk)
        self.seen = set()

    def add(self, gen, msg, col=(210, 215, 235), key=None):
        if key is not None:
            if key in self.seen:
                return
            self.seen.add(key)
        self.items.append((gen, msg, col))
        self.items = self.items[-40:]

    def draw(self, screen, x, y, w, h):
        card(screen, (x, y, w, h), "KRONİK", GOLD)
        yy = y + px(36)
        n = int((h - px(44)) / px(21))
        for gen, msg, col in self.items[-n:][::-1]:
            screen.blit(text(f"N{gen}", 11, (100, 110, 145), True), (x + px(16), yy + px(2)))
            screen.blit(text(msg, 12, col), (x + px(56), yy))
            yy += px(21)


# ─────────────────────────────────── bildirim ───────────────────────────────────
class Banners:
    def __init__(self):
        self.q = []

    def push(self, title, sub, col, dur=2.8):
        self.q.append([title, sub, col, dur, dur])
        self.q = self.q[-3:]

    def draw(self, screen, dt, cx, y):
        for b in self.q:
            b[3] -= dt
        self.q = [b for b in self.q if b[3] > 0]
        for title, sub, col, t, dur in self.q[-1:]:
            age = dur - t
            a = min(1.0, age * 5, t * 2.5)
            dy = (1 - min(1.0, age * 5)) * -px(30)
            t1 = text(title, 34, col, True)
            t2 = text(sub, 16, (225, 230, 245))
            w = max(t1.get_width(), t2.get_width()) + px(60)
            h = px(86)
            s = pygame.Surface((w, h), pygame.SRCALPHA)
            pygame.draw.rect(s, (*BG, 225), (0, 0, w, h), border_radius=px(18))
            pygame.draw.rect(s, (*col, 200), (0, 0, w, h), 2, border_radius=px(18))
            s.blit(t1, (w / 2 - t1.get_width() / 2, px(8)))
            s.blit(t2, (w / 2 - t2.get_width() / 2, px(54)))
            s.set_alpha(int(255 * a))
            screen.blit(s, (cx - w / 2, y + dy))


def progress_bar(screen, x, y, w, frac, col=MINT):
    pygame.draw.rect(screen, (30, 34, 60), (x, y, w, px(6)), border_radius=px(3))
    fw = int(w * max(0.0, min(1.0, frac)))
    if fw > 0:
        pygame.draw.rect(screen, col, (x, y, fw, px(6)), border_radius=px(3))
        pygame.draw.circle(screen, lerp(col, (255, 255, 255), 0.5), (x + fw, y + px(3)), px(4))


def pulse(t, speed=3.0):
    return 0.5 + 0.5 * math.sin(t * speed)
