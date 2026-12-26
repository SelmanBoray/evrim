"""Çip kartı: seçili yaratığın beyni, bir nöromorfik çipin üstten görünüşü gibi.

Solda duyu bacakları (girdi nöronları), ortada ritim halkası ile ara nöron hücreleri,
sağda motor bacakları vardır. Hücredeki dolgu zar potansiyelinin eşiğe oranıdır; hücre
ateşleyince parlar. Teller en güçlü sinapslardır. Tel boyunca ilerleyen ışık,
telin başındaki nöronun gerçek spike dizisidir: telin d pikselindeki parlaklık,
o nöronun d·MS_PER_PX milisaniye önceki durumudur (gecikme hattı). Çipte bir spike
hedefine tek tikte varır; burada göz görsün diye yavaşlatılmıştır.
"""
import numpy as np
import pygame

from . import hud
from .chip_raster import HID_COL, IN_COL, INTER_COL, OUT_COL
from .render import hsv, lerp, spaced, text
from .ui import px

MAX_WIRES = 260               # çizilen tel; sinaps daha çoksa en güçlüleri
MS_PER_PX = 1.1               # telde 1 piksel = bu kadar simülasyon süresi
GLOW_MS = 70.0                # ateşleyen hücrenin sönme süresi
PIN_MS = 30.0                 # duyu bacağının sönme süresi (duyular sık ateşler)
MOTOR_MS = 48.0               # motor bacağı: bu süredeki spike / olabilecek en çok spike
TAIL = np.array([0.4, 0.85, 1.0, 0.9, 0.75, 0.62, 0.5, 0.4, 0.32, 0.25, 0.19, 0.14, 0.1, 0.06])


def si(v, unit=""):
    """Kısa sayı: 12400 -> '12.4 k'; birim verilirse SI önekiyle (µJ, nJ …)."""
    if v == 0:
        return f"0 {unit}".strip()
    table = ((1e6, "M"), (1e3, "k"), (1, ""), (1e-3, "m"), (1e-6, "µ"), (1e-9, "n"), (1e-12, "p"))
    for f, p in table:
        if abs(v) >= f * 0.9995:
            break
    x = v / f
    s = f"{x:.0f}" if (f == 1 and not unit) or x >= 99.95 else (f"{x:.1f}" if x >= 9.995 else f"{x:.2f}")
    return f"{s} {p}{unit}".strip()


class Die:
    def __init__(self, w, h, plan, world, groups, tick_ms):
        self.w, self.h, self.plan, self.groups, self.tick_ms = w, h, plan, groups, tick_ms
        br = world.brains
        self.n_in, self.n_hid, self.n_out = br.n_in, br.n_hid, br.n_out
        self.usage = br.chip_usage()
        # kalıp (die) ve içindeki tel alanı
        self.die = pygame.Rect(px(92), px(56), w - px(92 + 104), h - px(56 + 62))
        d = self.die
        self.fw, self.fh = d.w, d.h
        self._place(world.layout)
        self._paths = {}              # (kaynak, hedef) -> telin pikselleri
        n = self.n_in + self.n_hid
        for b in range(self.n_in, n + self.n_out):      # baştan hesaplanır ki yaratık değişince kare takılmasın
            for a in range(n):
                if not (a in self.ring_ids and b in self.ring_ids) and (a == self.n_in or b not in self.ring_ids):
                    self._path(a, b)
        self.key = None

    def _place(self, layout):
        """Hücrelerin ve bacakların yeri (kalıp koordinatında). Hücre: (x, y, kenar, kanal y'si, renk)."""
        fw, fh = self.fw, self.fh
        self.bus = px(22)
        ring = getattr(layout, "ring", None)
        self.cells, top = [], px(8)
        self.ring_ids = range(0)
        if ring is not None:                  # tempo ortada, halka nöronları çevresinde saat yönünde
            k = ring.stop - ring.start
            self.ring_ids = range(ring.start, ring.stop)
            R = min(fw / 2 - self.bus - px(14), fh * 0.29)
            side = int(min(px(20), 2 * np.pi * R / k * 0.72))
            cx, cy = fw / 2, px(10) + side / 2 + R
            top = int(cy + R + side / 2)
            a = 2 * np.pi * np.arange(k) / k - np.pi / 2
            big = int(side * 1.5)
            self.cells = [(int(cx - big / 2), int(cy - big / 2), big, top + px(3), HID_COL)]
            self.cells += [(int(cx + R * np.cos(t) - side / 2), int(cy + R * np.sin(t) - side / 2), side,
                            top + px(3) + (i * 5) % px(10), HID_COL) for i, t in enumerate(a)]
            top += px(15)
        n = self.n_hid - len(self.cells)      # kalan gizli nöronlar ızgarada
        if n:
            gw, gh = fw - 2 * self.bus, fh - top - px(4)
            pitch, cols = max((min(gw / k, gh / -(-n // k), px(36)), -k) for k in range(1, n + 1))
            pitch, cols = int(pitch), -cols
            gap = max(3, int(pitch * 0.32))
            gx, gy = (fw - cols * pitch) // 2, top + (gh - -(-n // cols) * pitch) // 2
            for i in range(n):
                y = gy + (i // cols) * pitch
                self.cells.append((gx + gap // 2 + (i % cols) * pitch, y, pitch - gap,
                                   y + pitch - gap + 1 + (i * 5) % max(1, gap - 1), INTER_COL))
        ys = np.linspace(px(8), fh - px(8), self.n_in)
        self.pin_in = [int(v) for v in ys]
        nj = len(self.plan.joints)
        self.per = max(1, self.n_out // nj)               # eklem başına motor nöronu
        slot = (fh - px(6)) / nj
        self.joint_y = [px(3) + slot * (j + 0.5) for j in range(nj)]
        sub = min(px(9), slot / (self.per + 0.4))
        self.pin_out = [int(self.joint_y[min(o // self.per, nj - 1)] + (o % self.per - (self.per - 1) / 2) * sub)
                        for o in range(self.n_out)]
        self.pin_r = max(2, min(px(3), int(sub / 2)))

    # ── tel yerleşimi ──
    def _end(self, k, pre):
        """Nöronun kalıptaki bağlantı ucu: (x, y, yatay kanalının y'si)."""
        if k < self.n_in:
            return 0, self.pin_in[k], None
        if k >= self.n_in + self.n_hid:
            return self.fw - 1, self.pin_out[k - self.n_in - self.n_hid], None
        x, y, s, ch, _ = self.cells[k - self.n_in]
        return x + s // 2, y + s // 2, min(self.fh - 2, ch + pre % 2)

    def _route(self, a, b):
        """Dik açılı yol: hücrelerin arasındaki kanallardan geçer, hücre üstüne binmez."""
        xa, ya, cha = self._end(a, a)
        xb, yb, chb = self._end(b, a)
        lane = (a * 7) % (self.bus - px(4)) + px(2)
        left, right = lane, self.fw - 1 - lane
        if a == self.n_in and b in self.ring_ids:         # tempo halkayı ışınsal iter
            return [(xa, ya), (xb, yb)]
        if cha is None and chb is None:                   # duyudan doğrudan motora
            mid = self.fh - 2 - a % 5
            return [(xa, ya), (left, ya), (left, mid), (right, mid), (right, yb), (xb, yb)]
        if cha is None:
            return [(xa, ya), (left, ya), (left, chb), (xb, chb), (xb, yb)]
        if chb is None:
            return [(xa, ya), (xa, cha), (right, cha), (right, yb), (xb, yb)]
        side = left if a % 2 else right                    # ara nörondan ara nörona
        if cha == chb:
            return [(xa, ya), (xa, cha), (xb, chb), (xb, yb)]
        return [(xa, ya), (xa, cha), (side, cha), (side, chb), (xb, chb), (xb, yb)]

    def _path(self, a, b):
        if (a, b) not in self._paths:
            pts, xs, ys = self._route(a, b), [], []
            for (x0, y0), (x1, y1) in zip(pts, pts[1:]):
                n = max(abs(x1 - x0), abs(y1 - y0))
                xs.append(np.linspace(x0, x1, n, endpoint=False))
                ys.append(np.linspace(y0, y1, n, endpoint=False))
            x = np.clip(np.rint(np.concatenate(xs)).astype(int), 0, self.fw - 1)
            y = np.clip(np.rint(np.concatenate(ys)).astype(int), 0, self.fh - 1)
            self._paths[a, b] = x * self.fh + y
        return self._paths[a, b]

    def _wire(self, br, c):
        pre, post, w = (np.asarray(v) for v in br.synapses(c))
        self.n_syn = len(w)
        # halkanın kendi içindeki sabit baskılama sinapsları (hepsi hepsine) çizilmez
        r0, r1 = (self.ring_ids[0], self.ring_ids[-1]) if self.ring_ids else (-1, -2)
        keep = (w != 0) & ~((pre >= r0) & (pre <= r1) & (post >= r0) & (post <= r1))
        pre, post, w = pre[keep], post[keep], w[keep].astype(float)
        order = np.argsort(-np.abs(w), kind="stable")
        _, first = np.unique(pre[order], return_index=True)     # her nöronun en güçlü teli mutlaka çizilir
        pick = np.concatenate([np.sort(first), np.setdiff1d(np.arange(len(order)), first)])[:MAX_WIRES]
        P, D, N, G = [], [], [], []
        top = np.abs(w).max() if len(w) else 1.0
        for i in order[pick]:
            path = self._path(int(pre[i]), int(post[i]))
            P.append(path)
            D.append(np.arange(len(path)))
            N.append(pre[i])
            G.append(np.sign(w[i]) * (0.35 + 0.65 * abs(w[i]) / top))
        size = [len(p) for p in P]
        pix = np.concatenate(P) if P else np.zeros(0, int)
        self.w_delay = np.concatenate(D) if P else pix
        self.w_pre, gain = np.repeat(np.array(N, int), size), np.repeat(np.array(G, float), size)
        where = np.zeros(self.fw * self.fh, int)
        where[pix] = 1
        self.px_lit = np.flatnonzero(where)
        where[self.px_lit] = np.arange(len(self.px_lit))
        self.w_pix = where[pix]
        self.w_exc, self.w_inh = np.maximum(gain, 0), np.maximum(-gain, 0)
        self.max_delay = int(self.w_delay.max()) + 1 if len(pix) else 1
        m = len(self.px_lit)
        exc, inh = (np.minimum(np.bincount(self.w_pix, g, m), 2.0) for g in (self.w_exc, self.w_inh))
        self.wire_base = 17 + 24 * (exc[:, None] * np.array(hud.WARM) + inh[:, None] * np.array(hud.COOL)) / 255
        self.row = self.max_delay + len(TAIL)
        self.idx = self.w_pre * self.row + self.w_delay

    # ── çizim ──
    def _motor(self, tape, c):
        k = max(2, int(MOTOR_MS / self.tick_ms))
        return np.minimum(tape.last_ticks(c, k)[:, self.n_in + self.n_hid:].sum(0) / (k / 2), 1.0)

    def joint_flash(self, tape, c):
        """Eklem başına motor spike parlaması (0-1); yaratığın üstündeki halkalar için."""
        m = self._motor(tape, c)
        return [float(m[j * self.per:(j + 1) * self.per].max()) for j in range(len(self.joint_y))]

    def draw(self, screen, x, y, world, tape, c, name, hue):
        br = world.brains
        key = (world, c)              # dünyanın kendisi: id() silinen dünyanınkiyle aynı çıkabilir
        if key != self.key:
            self.key = key
            self._wire(br, c)
            self._back = self._static(name, hue)
            self._stat_t = -1
        screen.blit(self._back, (x, y))
        if br.spikes is None or not tape.count:
            return
        dx, dy = x + self.die.x, y + self.die.y
        # son tikler: gecikme hattı ve parlamalar aynı kayıttan okunur
        ms = self.tick_ms
        n_t = int(max(self.max_delay * MS_PER_PX, 4 * GLOW_MS) / ms) + 2
        recent = tape.last_ticks(c, n_t)[::-1]                    # [0] = en yeni tik
        self._light(screen, dx, dy, recent)
        fired = recent.argmax(0)
        flash = np.where(recent.any(0), np.exp(-fired * ms / GLOW_MS), 0.0)
        flash[:self.n_in] **= GLOW_MS / PIN_MS
        # motor nöronu dinlenirken de ateşler (komut 0), bilgi sıklığındadır: iki tikte bir spike = tam parlak
        flash[self.n_in + self.n_hid:] = self._motor(tape, c)
        self._cells(screen, dx, dy, br.v[c], flash)
        self._pins(screen, dx, dy, flash, br.out[c])
        self._stats(screen, x, y, world, c, tape)

    def _light(self, screen, dx, dy, recent):
        if not len(self.px_lit):
            return
        # her spike, nöronunun telinde yaşına denk gelen pikselde kuyruklu tek bir darbedir
        age, who = np.divmod(np.flatnonzero(recent), recent.shape[1])
        at = np.rint(age * self.tick_ms / MS_PER_PX).astype(int)
        at = (who * self.row + at)[at < self.max_delay]
        glow = np.zeros(recent.shape[1] * self.row, np.float32)
        for d, k in enumerate(TAIL):
            glow[at + d] = np.maximum(glow[at + d], k)
        lit = glow[self.idx]
        on = np.flatnonzero(lit > 0)                              # yalnız ışık geçen tel pikselleri
        lit, at, m = lit[on], self.w_pix[on], len(self.px_lit)
        exc, inh = np.bincount(at, lit * self.w_exc[on], m), np.bincount(at, lit * self.w_inh[on], m)
        over = np.maximum(exc + inh, 1.0)                         # çok tel üst üste binince beyaza patlamasın
        rgb = self.wire_base + np.column_stack([exc / over, inh / over]) @ np.array([hud.WARM, hud.COOL], float)
        frame = self.field.copy()
        frame.reshape(-1, 3)[self.px_lit] = np.minimum(rgb, 255)
        pygame.surfarray.blit_array(self.surf, frame)
        screen.blit(self.surf, (dx, dy))

    def _cells(self, screen, dx, dy, v, flash):
        lev = np.clip(v[:self.n_hid], 0, 1).tolist()
        rect = pygame.draw.rect
        for (cx, cy, s, _, base), k, f in zip(self.cells, lev, flash[self.n_in:].tolist()):
            X, Y, r = dx + cx, dy + cy, max(1, s // 5)
            rect(screen, lerp((22, 25, 48), base, 0.45 * f), (X, Y, s, s), border_radius=r)
            k = int(round((s - 2) * k))
            if k > 0:
                rect(screen, lerp(lerp(hud.BG, base, 0.55), (255, 255, 255), f), (X + 1, Y + s - 1 - k, s - 2, k),
                     border_radius=min(r, k // 2))
            rect(screen, lerp(lerp(hud.BG, base, 0.5), (255, 255, 255), f), (X, Y, s, s), 2 if f > 0.6 else 1,
                 border_radius=r)

    def _pins(self, screen, dx, dy, flash, out):
        def col(base, f):
            return tuple(int(b * (0.28 + 0.72 * f)) for b in base)
        h = max(1, min(px(4), (self.fh - px(16)) // max(self.n_in, 1) - 1))
        for y, f in zip(self.pin_in, flash):
            pygame.draw.rect(screen, col(IN_COL, float(f)), (dx - px(9), dy + y - h // 2, px(9), h))
        r = self.pin_r
        for y, f in zip(self.pin_out, flash[self.n_in + self.n_hid:]):
            pygame.draw.rect(screen, col(OUT_COL, float(f)), (dx + self.fw, dy + y - r, px(9), 2 * r - 1))
        bx, bw = dx + self.fw + px(15), px(32)
        for y, a in zip(self.joint_y, out):
            a = float(np.clip(a, -1, 1))
            yy, mid, ww = int(dy + y), bx + bw // 2, int(abs(a) * bw / 2)
            pygame.draw.rect(screen, (35, 40, 65), (bx, yy - px(3), bw, px(6)), border_radius=px(3))
            pygame.draw.rect(screen, OUT_COL, (mid if a > 0 else mid - ww, yy - px(3), max(ww, 1), px(6)))
            pygame.draw.line(screen, (120, 130, 165), (mid, yy - px(3)), (mid, yy + px(2)))

    def _stats(self, screen, x, y, world, c, tape):
        """Sayaçlar saniyede ~10 kez yenilenir; daha hızlısı okunmaz."""
        if self._stat_t < 0 or abs(tape.count - self._stat_t) >= 6:
            self._stat_t = tape.count
            st, price = world.brains.stats(c), float(world.result()[c, 2])
            vals = ((si(st["spikes"]), "spike"), (si(st["synops"]), "sinaps olayı"),
                    (si(st["energy_j"], "J"), "tahmini enerji"), (f"{st['rate_hz']:.0f} Hz", f"{'kesinti' if world.task.by_score else 'bedeli'} {price:.2f} m"))
            s = self._stat_img = pygame.Surface((self.w, px(44)), pygame.SRCALPHA)
            cw = (self.w - px(24)) / 4
            for i, (v, lab) in enumerate(vals):
                a, b = text(v, 15, (238, 242, 255), True), text(lab, 11, hud.DIM)
                cx = px(12) + cw * (i + 0.5)
                s.blit(a, (cx - a.get_width() / 2, 0))
                s.blit(b, (cx - b.get_width() / 2, px(21)))
        screen.blit(self._stat_img, (x, y + self.h - px(46)))

    def _static(self, name, hue):
        s = pygame.Surface((self.w, self.h), pygame.SRCALPHA)
        acc = hsv(hue, 0.5, 1.0)
        hud.card(s, (0, 0, self.w, self.h), "ÇİP", acc, 243)      # zemin çizgisi sayaçların arkasından geçmesin
        u = self.usage
        t = spaced("ÇİP", 12, hud.DIM, True, 2)
        nm = text(name, 13, hsv(hue, 0.35, 1.0), True)
        s.blit(nm, (self.w - nm.get_width() - px(16), px(9)))
        s.blit(text(str(u["chip"]), 12, (200, 206, 226)), (px(24) + t.get_width(), px(10)))
        own = u["neurons"] == self.n_hid + self.n_out          # duyular ayrı sayılıyorsa ayrı yazılır
        info = (f"{u['neurons']} nöron{f' + {self.n_in} duyu' if own else ''}  ·  {self.n_syn} sinaps  ·  {u['cores']} çekirdek  ·  "
                f"{u['weight_bits']} bit  ·  {u['tick_ms']:g} ms tik")
        s.blit(text(info, 11, hud.DIM), (px(16), px(31)))
        d = self.die
        pygame.draw.rect(s, (7, 9, 20), d.inflate(px(6), px(6)), border_radius=px(5))
        pygame.draw.rect(s, (74, 84, 128), d.inflate(px(6), px(6)), 1, border_radius=px(5))
        self.field = np.empty((self.fw, self.fh, 3), np.uint8)
        self.field[:] = (9, 11, 24)
        self.surf = pygame.Surface((self.fw, self.fh))
        frame = self.field.copy()
        frame.reshape(-1, 3)[self.px_lit] = np.minimum(self.wire_base, 255)
        pygame.surfarray.blit_array(self.surf, frame)
        s.blit(self.surf, d.topleft)
        self._cells(s, d.x, d.y, np.zeros(self.n_hid), np.zeros(self.n_in + self.n_hid))
        # girdi grupları ve eklem adları
        i, last = 0, -99
        for lab, n in self.groups:
            if n == 0:
                continue
            ya, yb = d.y + self.pin_in[i], d.y + self.pin_in[i + n - 1]
            pygame.draw.line(s, (84, 94, 134), (d.x - px(13), ya), (d.x - px(13), yb), 1)
            t = text(lab, 11, (160, 170, 200))
            ty = max((ya + yb) / 2 - t.get_height() / 2, last + t.get_height() - px(3))
            s.blit(t, (d.x - px(18) - t.get_width(), ty))
            last = ty
            i += n
        for j, y in zip(self.plan.joints, self.joint_y):
            far = j.name[-1] == "U"
            lab = j.name[:-1] if j.name[-1] in "YU" else j.name
            t = text(lab, 11, (130, 137, 165) if far else (212, 217, 235))
            s.blit(t, (d.right + px(51), d.y + y - t.get_height() / 2))
        return s
