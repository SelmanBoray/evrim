"""Spike kaydı: simülasyonun ürettiği her spike'ı ekrana kadar kayıpsız taşır.

Beyin, her kontrol adımında birkaç çip tiki koşar ve yalnızca son adımın rasterini
tutar. Hızlı oynatmada bir karede birçok adım geçtiği için kayıt kare başına değil
adım başına yapılır. Kayıt tüm popülasyonu kapsar; böylece başka bir yaratık
seçildiğinde onun geçmişi de hazırdır. Spike'lar bit olarak paketlenir (8 nöron = 1 bayt).
"""
from collections import deque

import numpy as np

KEEP_STEPS = 420        # saklanan kontrol adımı (60 Hz'de 7 s)


class SpikeTape:
    def __init__(self, world, keep=KEEP_STEPS):
        self.n_in = world.brains.n_in
        self.n = self.n_in + world.brains.n_hid + world.brains.n_out
        self.steps = deque(maxlen=keep)     # (ilk tik, tik sayısı, paketli raster, temas)
        self.ticks = 0                      # bölüm başından beri kaydedilen tik
        self.count = 0                      # bölüm başından beri kaydedilen adım
        self.t = world.t

    def record(self, world):
        """world.step() çağrısından hemen sonra çağrılır. Adım atılmadıysa bir şey eklemez.

        Temas, beynin o adımın başında duyduğudur (son girdiler). Fizik beyinden sonra
        ilerlediği için world.contacts bir adım ilerisini gösterir. Düşenin beyni artık duymaz; onun
        için yere çarptığı andaki temas yazılır."""
        s = world.brains.spikes
        if s is None or world.t == self.t:
            return
        self.t = world.t
        touch = np.where(world.alive[:, None], world.last_x[:, self.n_in - world.ns:], world.contacts[:, :world.ns])
        self.steps.append((self.ticks, len(s), np.packbits(s, axis=2), touch > 0))
        self.ticks += len(s)
        self.count += 1

    def first_step(self, n):
        """Son n tiki eksiksiz kapsayan en geç adımın numarası; kayıt kısaysa kayıttaki ilk adım."""
        k = len(self.steps) - 1
        while k > 0 and self.steps[k][0] > self.ticks - n:
            k -= 1
        return self.count - len(self.steps) + max(k, 0)

    def step_slice(self, c, first):
        """`first` numaralı adımdan bugüne (adım başına tik, spike (tik, nöron), temas (adım, sensör))."""
        have = self.count - len(self.steps)
        sel = [self.steps[i] for i in range(max(0, first - have), len(self.steps))]
        if not sel:
            return np.zeros(0, int), np.zeros((0, self.n), np.uint8), np.zeros((0, 0), bool)
        packed = np.concatenate([s[2][:, c] for s in sel])
        return (np.array([s[1] for s in sel]), np.unpackbits(packed, axis=1, count=self.n),
                np.array([s[3][c] for s in sel]))

    def last_ticks(self, c, n):
        """Son n tikin rasteri (n, nöron); en yenisi sonda, kayıt kısaysa başı sıfırla dolu."""
        out, parts, have = np.zeros((n, self.n), np.uint8), [], 0
        for _, T, bits, _ in reversed(self.steps):
            if have >= n:
                break
            parts.append(bits[:, c])
            have += T
        if parts:
            block = np.unpackbits(np.concatenate(parts[::-1])[-n:], axis=1, count=self.n)
            out[n - len(block):] = block
        return out


def touchdowns(contact, min_air=4):
    """Bir ayağın yere bastığı adımlar; `min_air` adımdan kısa kopuşlar titreme sayılır."""
    on = np.flatnonzero(contact)
    if not len(on):
        return np.zeros(0, int)
    gap = np.diff(on) > min_air
    first = [on[0]] if on[0] >= min_air else []
    return np.concatenate([first, on[1:][gap]]).astype(int)


def phase_lock(per_step, contact, min_strides=2):
    """Nöronların adım döngüsüne kilitlenmesi.

    per_step: (adım, nöron) spike sayısı; contact: (adım,) referans ayağın teması.
    Bir basıştan sonraki basışa kadar geçen süre 0–1 fazına yayılır ve her nöron için
    ortalama faz vektörü alınır (vektör gücü: 1 = hep aynı anda, 0 = adımdan bağımsız).
    Dönen: (adım sayısı, faz [0,1), güç [0,1], spike sayısı, 24 dilimde basma oranı) ya da None.
    """
    td = touchdowns(contact)
    if len(td) < min_strides + 1:
        return None
    k = np.arange(td[0], td[-1])
    stride = np.searchsorted(td, k, side="right") - 1
    phase = (k - td[stride] + 0.5) / (td[stride + 1] - td[stride])
    s = per_step[k].astype(float)
    n = s.sum(0)
    z = np.exp(2j * np.pi * phase) @ s / np.maximum(n, 1)
    b = (phase * 24).astype(int)
    stance = np.bincount(b, contact[k], 24) / np.maximum(np.bincount(b, minlength=24), 1)
    return len(td) - 1, np.angle(z) / (2 * np.pi) % 1.0, np.abs(z), n, stance
