"""Spike akışı: beynin canlı rasteri ile ayak temaslarını aynı zaman ekseninde gösterir.

Her işaret simülasyondaki bir spike'tır. Yeni tikler kayan bir yüzeye adım adım
eklenir, tüm resim her karede baştan çizilmez. Bir piksele birden çok spike düşerse
(çok nöron ya da çok kısa tik) işaret parlaklaşır, kaybolmaz.
"""
import math

import numpy as np
import pygame

from . import hud
from .render import hsv, lerp, text
from .chip_tape import phase_lock, touchdowns
from .ui import px

IN_COL, HID_COL, INTER_COL, OUT_COL = hud.MINT, (178, 160, 255), (255, 135, 205), hud.GOLD
FIELD = np.array((10, 12, 25))
WINDOW_S = 2.0                # ekranda görünen en kısa süre
WARM = 4                      # pencereden önce işlenen adım: hız ortalaması ve basış algısı (AIR) otursun
AIR = 4                       # bu kadar adım havada kalmadan gelen temas basış sayılmaz
RATE_BIN = 3                  # hız eğrisi kaç adımın ortalaması (3 adım = 50 ms)


def foot_label(name):
    side = {"Y": " yakın", "U": " uzak"}.get(name[-1], "")
    base = name[:-1] if side else name
    if base[-1].isdigit():
        base = base[:-1] + " " + base[-1]
    return base.replace("önayak", "ön ayak").replace("arkaayak", "arka ayak") + side


def contact_lanes(parts):
    """Temas şeritleri: (ad, sensör dizinleri, basışı dikey çizgiyle işaretlensin mi)."""
    lanes = {}
    for k, p in enumerate(parts):
        lanes.setdefault(p.lane or p.name, []).append(k)
    rows = [(foot_label(n), ks, not parts[ks[0]].lane or parts[ks[0]].kind == "foot") for n, ks in lanes.items()]
    return sorted(rows, key=lambda r: not r[2])       # adlı şeritlerde ayaklar üstte


def layers(world):
    """Beynin katmanları sırayla: (ad, nöron sayısı, renk). Gizli bölge halka ve ara diye ayrılır."""
    br, L = world.brains, world.layout
    ring = getattr(L, "ring", None)
    if ring is None:
        hid = [("ara", br.n_hid, HID_COL)]
    else:                                       # tempo nöronu halkanın sürücüsüdür, onunla gösterilir
        n = ring.stop - br.n_in
        hid = [("halka", n, HID_COL), ("ara", br.n_hid - n, INTER_COL)]
    return [("duyu", br.n_in, IN_COL), *hid, ("motor", br.n_out, OUT_COL)]


class RowMap:
    """Nöronları piksel satırlarına yerleştirir.

    Yer kaldıkça satırlar kalınlaşır (önce duyu dışındaki katmanlar); yer yetmezse en
    kalabalık katmanda komşu nöronlar aynı satırı paylaşır ve sayıları toplanır, hiçbiri atılmaz."""

    def __init__(self, sizes, height, gap):
        height -= gap * (len(sizes) - 1)
        zoom, fold = [1] * len(sizes), [1] * len(sizes)

        def rows():
            return [-(-n // f) * z for n, f, z in zip(sizes, fold, zoom)]

        def need():
            return sum(rows())
        while need() > height:
            fold[int(np.argmax(rows()))] += 1
        for k in [*range(len(sizes) - 1, 0, -1)] * 3 + [0] * 2:
            zoom[k] += 1
            if need() > height:
                zoom[k] -= 1
        self.fold = np.repeat(fold, [-(-n // f) for n, f in zip(sizes, fold)])      # satırı paylaşan nöron
        self.row = np.zeros(sum(sizes), int)  # nöronun mantıksal satırı
        self.bands, src = [], []              # (üst, alt) piksel; piksel satırı -> mantıksal satır (-1: boş)
        i = k = 0
        for n, z, f in zip(sizes, zoom, fold):
            m = -(-n // f)
            self.row[i:i + n] = k + np.arange(n) // f
            self.bands.append((len(src), len(src) + m * z))
            for j in range(m):
                src += [k + j] * (z - (z >= 3)) + [-1] * (z >= 3)
            src += [-1] * gap
            i, k = i + n, k + m
        self.n_rows, self.src = k, np.array(src[:len(src) - gap])
        self.h = len(self.src)


class Raster:
    def __init__(self, w, h, plan, world, groups, tick_ms):
        self.w, self.h, self.plan, self.groups, self.tick_ms = w, h, plan, groups, tick_ms
        br = world.brains
        self.sizes = (br.n_in, br.n_hid, br.n_out)
        self.layers = layers(world)
        feet = [plan.parts[i] for i in world.sensor_parts]
        self.lanes = contact_lanes(feet)
        self.is_foot = [feet[ks[0]].kind == "foot" for _, ks, _ in self.lanes]
        self.gut, self.side = px(98), px(150)
        self.pw = w - self.gut - self.side - px(20)
        self.named = len(self.lanes) <= 4 or any(p.lane for p in feet)      # her şeridin adı sığar
        lane = px(13) if len(self.lanes) <= 4 else px(12) if self.named else px(8)
        self.lane_h, self.lane_gap = lane - 2, lane
        self.top = px(36)
        lanes_h = lane * len(self.lanes)
        self.rate_h = px(24)
        self.rows = RowMap([n for _, n, _ in self.layers], h - self.top - lanes_h - self.rate_h - px(20), px(4))
        self.y_rate = self.rows.h + px(6)
        self.y_lane = self.y_rate + self.rate_h + px(5)
        self.ph = self.y_lane + lanes_h
        # tik başına piksel ya da piksel başına tik: pencere WINDOW_S'den kısa olmasın
        px_tick = self.pw * tick_ms / (WINDOW_S * 1000)
        self.zoom_t = max(1, int(px_tick))
        self.fold_t = max(1, math.ceil(1 / px_tick))
        self.cols = self.pw // self.zoom_t
        self.pw = self.cols * self.zoom_t
        self.span = self.cols * self.fold_t           # penceredeki tik
        self.ring = pygame.Surface((self.pw, self.ph))
        self.col = np.concatenate([np.tile(np.array(c, float), (n, 1)) for _, n, c in self.layers])
        i = 0
        for k, (_, n) in enumerate(groups):           # komşu girdi grupları ton farkıyla ayrılır
            if k % 2:
                self.col[i:i + n] = (90, 205, 235)
            i += n
        self.tail = 0.4 if self.zoom_t == 1 else 0.0  # tek piksellik işaret, sağındaki boş piksele hafifçe taşar
        logical = np.zeros((self.rows.n_rows + 1, 3))
        logical[self.rows.row] = self.col
        self.row_col = logical[self.rows.src]
        # hız eğrisi ara nöronlarındır: halka sabit tempoda döner, ara nöronlar adıma göre susar ve coşar
        names = [n for n, _, _ in self.layers]
        k = names.index("ara")
        a = sum(n for _, n, _ in self.layers[:k])
        self.ara = slice(a, a + self.layers[k][1])
        self.rate_top, self.rate_now = 40.0, 0.0      # hız eğrisinin tavanı ve son değeri (Hz)
        self.key = None
        self.static = None
        self.compass = None

    # ── veri → yüzey ──
    def _sync(self, tape, c, hue):
        key = (tape, c)                      # kaydın kendisi: id() silinen kaydınkiyle aynı çıkabilir
        if key != self.key:
            self.key = key
            self.next = tape.count - len(tape.steps)
            self.ring.fill(FIELD)
            self.head = 0                    # yazılan toplam tik (bu görünümde)
            self.col_buf = np.zeros(self.rows.n_rows + 1)
            self.hist, self.rate_now = [], 0.0
            self.air = [0] * len(self.lanes)
            self.compass, self.strides = None, -1
        if self.next == tape.count:
            return
        # pencereden zaten çıkmış olanlar atlanır; ısınma adımlarının üstüne pencere yazılır
        self.next = max(self.next, tape.first_step(self.span) - WARM)
        ticks, spikes, contact = tape.step_slice(c, self.next)
        if len(ticks) < tape.count - self.next:       # görünüm uzun süre çizilmediyse arası kayıttan düşmüştür
            self.key = None
            return self._sync(tape, c, hue)
        self.next = tape.count
        self._append(ticks, spikes, contact, hue)
        if self.key is None:
            return self._sync(tape, c, hue)
        self._lock(tape, c)

    def _append(self, ticks, spikes, contact, hue):
        edges = np.concatenate([[0], np.cumsum(ticks)])
        n = len(spikes)
        if n == 0:
            return
        foot = np.array(hsv(hue, 0.35, 1.0))
        # tik → sütun; yarım kalan sütun bir sonraki eklemede tamamlanır
        c0 = self.head // self.fold_t
        colno = (self.head + np.arange(n)) // self.fold_t - c0
        nc = int(colno[-1]) + 1
        cnt = np.zeros((nc, self.rows.n_rows + 1))    # son sütun hep 0: boş piksel satırları
        ti, ni = np.nonzero(spikes)
        np.add.at(cnt, (colno[ti], self.rows.row[ni]), 1.0)
        if self.head % self.fold_t:
            cnt[0] += self.col_buf
        self.col_buf = cnt[-1].copy()
        full = np.append(self.fold_t * self.rows.fold, 1)
        lit = np.where(cnt > 0, np.where(full > 1, 0.72 + 0.28 * cnt / full, 1.0), 0.0)[:, self.rows.src, None]
        if self.tail:
            lit[1:] = np.maximum(lit[1:], lit[:-1] * self.tail)
        img = np.tile(FIELD.astype(float), (nc, self.ph, 1))
        # ayak temasları ve basış çizgileri
        step_col = colno[np.minimum(edges[:-1], n - 1)]
        end_col = np.append(step_col[1:], nc)
        rate = spikes[:, self.ara].sum(1)
        n_ara = max(1, self.ara.stop - self.ara.start)
        peak = 0.0
        for s in range(len(ticks)):
            a, b = step_col[s], max(step_col[s] + 1, end_col[s])
            self.hist.append((rate[edges[s]:edges[s + 1]].sum(), ticks[s]))
            self.hist = self.hist[-RATE_BIN:]
            hz = sum(h[0] for h in self.hist) / (sum(h[1] for h in self.hist) * self.tick_ms / 1000 * n_ara)
            self.rate_now = hz
            peak = max(peak, hz)
            k = int(round(self.rate_h * min(1.0, hz / self.rate_top)))
            y1 = self.y_rate + self.rate_h
            img[a:b, y1 - k:y1] = np.array(INTER_COL) * 0.45
            if k:
                img[a:b, y1 - k] = INTER_COL
            for f, (_, ks, mark) in enumerate(self.lanes):
                y0 = self.y_lane + f * self.lane_gap
                part = contact[s, ks].mean()              # ortak şeritte kaçı değiyor: tümü = tam parlak
                if part:
                    if self.air[f] >= AIR and mark:
                        img[a, :self.y_lane] = np.maximum(img[a, :self.y_lane], foot * 0.42)
                    self.air[f] = 0
                    img[a:b, y0:y0 + self.lane_h] = foot * (0.4 + 0.6 * part)
                else:
                    self.air[f] += 1
                    img[a:b, y0:y0 + self.lane_h] = (24, 28, 48)
        img[:, :self.rows.h] = img[:, :self.rows.h] * (1 - lit) + self.row_col * lit
        img = np.repeat(img, self.zoom_t, axis=0).astype(np.uint8)
        x = (c0 % self.cols) * self.zoom_t
        while len(img):
            part = img[:self.pw - x]
            pygame.surfarray.blit_array(self.ring.subsurface((x, 0, len(part), self.ph)), part)
            img, x = img[len(part):], 0
        self.head += n
        if peak > self.rate_top:                      # tavan yükseldi: pencere yeni ölçekle baştan çizilir
            self.rate_top = peak * 1.15
            self.key = None

    # ── adım pusulası ──
    def _lock(self, tape, c):
        """Yeni bir adım tamamlandıkça gizli ve motor nöronlarının adım fazını yeniden hesaplar."""
        if tape.count % 6 and self.compass is not None:
            return
        have = tape.count - len(tape.steps)
        contact = np.array([s[3][c] for s in tape.steps])
        contact = np.stack([contact[:, ks].any(1) for _, ks, _ in self.lanes], axis=1)
        tds = [touchdowns(contact[:, f]) for f in range(contact.shape[1])]
        if not tds:
            return
        ref = max(range(len(tds)), key=lambda f: (len(tds[f]) >= 3, self.is_foot[f], len(tds[f])))
        mark = (ref, have + int(tds[ref][-1]) if len(tds[ref]) else -1)
        if mark == self.strides:
            return
        self.strides = mark
        ticks, spikes, _ = tape.step_slice(c, have)
        per = np.add.reduceat(spikes[:, self.sizes[0]:].astype(int), np.cumsum(ticks) - ticks, axis=0)
        res = phase_lock(per, contact[:, ref])
        self.compass = None if res is None else (self.lanes[ref][0], *res)
        self.compass_img = None

    # ── çizim ──
    def draw(self, screen, x, y, tape, c, name, hue):
        self._sync(tape, c, hue)
        if self.static is None:
            self.static = self._static()
        screen.blit(self.static, (x, y))
        nm = text(name, 13, hsv(hue, 0.35, 1.0), True)
        screen.blit(nm, (x + self.gut + self.pw - nm.get_width(), y + px(9)))
        ox, oy = x + self.gut, y + self.top
        t = text(f"ara {self.rate_now:.0f} Hz", 11, INTER_COL)
        screen.blit(t, (ox - px(12) - t.get_width(), oy + self.y_rate + self.rate_h / 2 - t.get_height() / 2))
        head = (-(-self.head // self.fold_t) % self.cols) * self.zoom_t
        if -(-self.head // self.fold_t) < self.cols:        # pencere henüz dolmadı: sağa yaslı
            screen.fill(FIELD, (ox, oy, self.pw, self.ph))
            screen.blit(self.ring, (ox + self.pw - head, oy), area=(0, 0, head, self.ph))
        else:
            screen.blit(self.ring, (ox, oy), area=(head, 0, self.pw - head, self.ph))
            screen.blit(self.ring, (ox + self.pw - head, oy), area=(0, 0, head, self.ph))
        pygame.draw.line(screen, (235, 240, 255), (ox + self.pw, oy - px(2)), (ox + self.pw, oy + self.ph), 1)
        self._draw_compass(screen, x + self.w - self.side, y, hue)

    def _static(self):
        s = pygame.Surface((self.w, self.h), pygame.SRCALPHA)
        hud.card(s, (0, 0, self.w, self.h), "SPIKE AKIŞI", HID_COL, 225)
        sec = self.span * self.tick_ms / 1000
        full = self.rows.fold.max() * self.fold_t
        note = "her çizgi bir spike" if full == 1 else "her işaret spike; parlak olan birden çok"
        s.blit(text(f"{note}  ·  son {sec:.1f} s  ·  dikey çizgi: ayak yere bastı".strip(), 12, hud.DIM),
               (px(150), px(9)))
        for (a, b), (lab, n, col) in zip(self.rows.bands, self.layers):
            ya, yb = self.top + a, self.top + b
            pygame.draw.line(s, col, (self.gut - px(6), ya), (self.gut - px(6), yb - 1), 2)
            t = text(f"{lab}  {n}", 12, col, True)
            s.blit(t, (self.gut - px(12) - t.get_width(), (ya + yb) / 2 - t.get_height() / 2))
        labs = [(f, lane[0]) for f, lane in enumerate(self.lanes)]
        if not self.named:    # dar şeritlerde yalnız ilk ve son
            labs = [labs[0], labs[-1]]
        for f, lab in labs:
            t = text(lab, 11, (200, 206, 226))
            s.blit(t, (self.gut - px(12) - t.get_width(),
                       self.top + self.y_lane + f * self.lane_gap + self.lane_h / 2 - t.get_height() / 2))
        return s

    def _draw_compass(self, screen, x, y, hue):
        """Kutupsal faz grafiği: açı = nöronun adım döngüsünde en çok ateşlediği an, uzaklık = kilit gücü."""
        if self.compass is None:
            for i, ln in enumerate(("ADIM KİLİDİ", "", "ölçmek için", "en az iki tam", "adım gerekiyor")):
                t = text(ln, 12, hud.DIM, i == 0)
                screen.blit(t, (x + (self.side - t.get_width()) / 2, y + px(9) + px(20) * i))
            return
        if self.compass_img is None:
            self.compass_img = self._compass(hue)
        screen.blit(self.compass_img, (x, y))

    def _compass(self, hue):
        foot, strides, phase, lock, n, stance = self.compass
        s = pygame.Surface((self.side, self.h), pygame.SRCALPHA)
        t = text("ADIM KİLİDİ", 12, hud.DIM, True)
        s.blit(t, ((self.side - t.get_width()) / 2, px(9)))
        cx, cy, R = self.side // 2, px(36) + (self.h - px(82)) // 2, min(self.side, self.h - px(76)) // 2 - px(12)

        def at(ph, r):
            a = 2 * math.pi * ph - math.pi / 2
            return cx + r * math.cos(a), cy + r * math.sin(a)
        for f in (0.5, 1.0):
            pygame.draw.circle(s, (46, 53, 86), (cx, cy), int(R * f), 1)
        fc = hsv(hue, 0.35, 1.0)
        for b, on in enumerate(stance):           # dış halka: ayağın yerde olduğu fazlar
            pts = [at((b + d / 4) / 24, R + px(5)) for d in range(5)]
            pygame.draw.lines(s, lerp((30, 35, 60), fc, float(on)), False, pts, px(4))
        m = n >= 0.8 * strides                    # aşağı yukarı her adımda ateşleyenler
        for ph, r, col in zip(phase[m], lock[m], self.col[self.sizes[0]:][m]):
            p = at(ph, R * r)
            pygame.draw.line(s, lerp(hud.BG, col, 0.35), (cx, cy), p, 1)
            pygame.draw.circle(s, lerp(hud.BG, col, 0.45 + 0.55 * float(r)), p, px(3))
        for i, ln in enumerate((f"{strides} adım · {foot}", "merkezden uzak: kilitli")):
            t = text(ln, 11, (200, 206, 226) if i == 0 else hud.DIM)
            s.blit(t, ((self.side - t.get_width()) / 2, self.h - px(40) + px(16) * i))
        return s
