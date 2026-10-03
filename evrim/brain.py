"""Sinir ağı beyin: girdi -> gizli (tanh) -> çıktı (tanh), tüm popülasyon için toplu.

Genom düzeni nöron bloklarıdır; böylece çaprazlama bir nöronu (gelen ağırlıkları
ve eşiğiyle birlikte) bütün olarak taşır:
    [gizli_0: w(girdi) b] ... [gizli_H-1] [çıktı_0: w(H) b] ... [frekans]
Son gen, içsel ritim üretecinin (CPG saati) frekansıdır.
"""
import numpy as np

HIDDEN = 20


class Layout:
    def __init__(self, n_in, n_out, hidden=HIDDEN):
        self.n_in, self.n_out, self.h = n_in, n_out, hidden
        self.s1 = hidden * (n_in + 1)
        self.s2 = n_out * (hidden + 1)
        self.size = self.s1 + self.s2 + 1
        # çaprazlama blokları (başlangıç, bitiş)
        blocks = [(i * (n_in + 1), (i + 1) * (n_in + 1)) for i in range(hidden)]
        blocks += [(self.s1 + i * (hidden + 1), self.s1 + (i + 1) * (hidden + 1)) for i in range(n_out)]
        blocks.append((self.size - 1, self.size))
        self.blocks = blocks

    def random(self, n, rng):
        g = np.empty((n, self.size))
        g[:, :self.s1] = rng.normal(0, 1.0 / np.sqrt(self.n_in + 1), (n, self.s1))
        g[:, self.s1:self.s1 + self.s2] = rng.normal(0, 1.0 / np.sqrt(self.h + 1), (n, self.s2))
        g[:, -1] = rng.normal(0, 1.0, n)
        return g

    def unpack(self, g):
        P = g.shape[0]
        a = g[:, :self.s1].reshape(P, self.h, self.n_in + 1)
        b = g[:, self.s1:self.s1 + self.s2].reshape(P, self.n_out, self.h + 1)
        return a[:, :, :-1], a[:, :, -1], b[:, :, :-1], b[:, :, -1], g[:, -1]

    @staticmethod
    def freq(gene):
        """CPG frekansı (Hz), 0.4–3.0 aralığına sıkıştırılmış."""
        return 0.4 + 2.6 / (1.0 + np.exp(-gene))


class Brains:
    def __init__(self, layout, genomes):
        self.layout = layout
        self.W1, self.b1, self.W2, self.b2, fg = layout.unpack(genomes)
        self.freq = Layout.freq(fg)
        self.hidden = None   # son aktivasyonlar (görselleştirme için)
        self.out = None

    def __call__(self, x):
        h = np.tanh(np.einsum("phi,pi->ph", self.W1, x) + self.b1)
        o = np.tanh(np.einsum("poh,ph->po", self.W2, h) + self.b2)
        self.hidden, self.out = h, o
        return o
