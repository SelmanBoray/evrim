"""Arayüz kartları: ilerleme grafiği, liderler, soy havuzu, kronik (çip kartları: chip_*.py).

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


_CARDS = {}


def card(screen, rect, title, accent=MINT, alpha=215):
    """Kart zemini; aynı boy ve renkteki kart bir kez çizilir, sonra kopyalanır."""
    x, y, w, h = rect
    key = (w, h, title, accent, alpha)
    if key not in _CARDS:
        if len(_CARDS) > 60:
            _CARDS.clear()
        _CARDS[key] = _card(w, h, title, accent, alpha)
    screen.blit(_CARDS[key], (x, y))


def _card(w, h, title, accent, alpha):
    s = pygame.Surface((w, h), pygame.SRCALPHA)
    pygame.draw.rect(s, (*BG, alpha), (0, 0, w, h), border_radius=px(14))
    pygame.draw.rect(s, (*EDGE, 160), (0, 0, w, h), 1, border_radius=px(14))
    pygame.draw.line(s, (*accent, 200), (px(16), 0), (px(60), 0), 2)
    if title:
        s.blit(spaced(title, 12, DIM, True, 2), (px(16), px(11)))
    return s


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
        L, R, T, B = px(44), px(14), px(36), px(24)
        rates = [e.get("rate") for e in H]
        strip = px(40) if any(r is not None for r in rates) else 0
        pw, ph = w - L - R, h - T - B - strip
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
            digits = 0 if top - bot > 4 else 1
            lab = text(f"{round(v, digits) + 0.0:.{digits}f}", 11, (95, 105, 140))      # + 0.0: "-0" yazmasın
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
        s.blit(lab, (min(bp[-1][0] - lab.get_width() - px(6), w - lab.get_width() - px(6)), bp[-1][1] + (px(4) if bp[-1][1] < T + px(16) else -px(20))))
        if strip:
            self._rate_strip(s, L, h - B - strip + px(6), pw, strip - px(8), rates)
        return s

    @staticmethod
    def _rate_strip(s, x, y, w, h, rates):
        """Nesiller boyunca nöron başına ortalama ateşleme hızı: evrim beyni susturuyor mu?"""
        pts = [(i, r) for i, r in enumerate(rates) if r is not None]
        top = max(1.0, max(r for _, r in pts)) * 1.1
        q = [(x + w * i / (len(rates) - 1), y + h * (1 - r / top)) for i, r in pts]
        pygame.draw.line(s, (40, 46, 75), (x, y + h), (x + w, y + h), 1)
        if len(q) > 1:
            pygame.draw.lines(s, WARM, False, q, 2)
        pygame.draw.circle(s, WARM, q[-1], px(3))
        t = text("Hz", 11, (95, 105, 140))
        s.blit(t, (x - px(8) - t.get_width(), y + h / 2 - t.get_height() / 2))
        t = text(f"nöron başına {pts[-1][1]:.0f} spike/sn", 11, WARM, True)
        # yazı eğrinin boş tarafına: eğri yukarıdaysa alta, aşağıdaysa üste
        low = np.mean([r for _, r in pts[-max(1, len(pts) // 2):]]) < 0.5 * top
        s.blit(t, (x + w - t.get_width() - px(8), y - px(3) if low else y + h - t.get_height() + px(2)))


# ─────────────────────────────────── liderler ───────────────────────────────────
def leaderboard(screen, x, y, w, h, rows, pop):
    """rows: [(isim, ton, mesafe, hayatta)]; kartın altında popülasyonun soy havuzu."""
    card(screen, (x, y, w, h), "LİDERLER")
    lineage_bar(screen, x + px(16), y + h - px(41), w - px(32), pop)
    if not rows:
        return
    m = max(1.0, max(r[2] for r in rows))
    yy, rh = y + px(32), px(21)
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
        lab = text(f"{d if abs(d) >= 0.05 else 0:5.1f} m", 13, (235, 240, 250), True)
        screen.blit(lab, (x + w - px(16) - lab.get_width(), yy + px(1)))
        yy += rh


# ─────────────────────────────────── soy havuzu ───────────────────────────────────
_BAR = {}


def lineage_bar(screen, x, y, w, pop):
    """Şerit nesil boyunca değişmez: nesil başına bir kez çizilir."""
    key = (pop, pop.gen, w)
    if key not in _BAR:
        _BAR.clear()
        _BAR[key] = pygame.Surface((w, px(38)), pygame.SRCALPHA)
        _lineage_bar(_BAR[key], 0, 0, w, pop)
    screen.blit(_BAR[key], (x, y))


def _lineage_bar(screen, x, y, w, pop):
    shares = pop.lineage_shares()
    total = sum(n for _, n in shares)
    by, bh = y, px(12)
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
    info = text(f"{len(shares)} aile", 12, DIM)
    screen.blit(info, (x + w - info.get_width(), by + bh + px(5)))
    lx, end = x, x + w - info.get_width() - px(12)
    for lid, n in shares[:3]:
        pct = 100 * n / total
        t = text(f"{pop.surnames[lid]} %{pct:.0f}", 12, hsv(pop.base_hue[lid], 0.45, 1.0), True)
        if pct < 6 or lx + t.get_width() > end:
            break
        screen.blit(t, (lx, by + bh + px(5)))
        lx += t.get_width() + px(14)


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
