"""Klasik genetik algoritma + soy takibi.

Seçim:      turnuva (k=4)
Elitizm:    en iyi 3 birey değişmeden geçer
Çaprazlama: nöron bloklu tekdüze çaprazlama (olasılık 0.75)
Mutasyon:   gen başına %6 olasılıkla Gauss gürültüsü (σ=0.2), nadiren büyük sıçrama

Her kurucu birey bir soyadı ve renk alır. Çocuk, turnuvadan çıkan daha iyi
ebeveynin soyadını taşır; böylece hangi ailenin popülasyonu ele geçirdiği
ekranda görünür.
"""
import json
import os

import numpy as np

POP = 96
ELITE = 3
TOURNAMENT = 3
P_CROSS = 0.75
P_MUT = 0.06
SIGMA = 0.20
P_BIG = 0.003
SIGMA_BIG = 1.0

_PRE = ["Kara", "Ak", "Gök", "Yel", "Taş", "Demir", "Çevik", "Uzun", "Sek", "Al", "Boz",
        "Er", "Kut", "Tan", "Yıl", "Ay", "Gün", "Kor", "Çakır", "Toy", "Alp", "Öz", "Sarı",
        "Kır", "Bay", "Deli", "Yağız", "Bulut", "Şimşek", "Ilgın", "Tunç", "Kızıl"]
_SUF = ["bacak", "adım", "ayak", "oğlu", "han", "tekin", "yürek", "kanat", "dağ", "kaya",
        "tay", "sekmen", "doğan", "koşar", "atlar", "pençe", "toynak", "er", "baş", "can"]


def _surnames(rng, n):
    combos = [p + s for p in _PRE for s in _SUF]
    idx = rng.choice(len(combos), n, replace=False)
    return [combos[i] for i in idx]


class Population:
    def __init__(self, layout, seed=None):
        self.layout = layout
        self.rng = np.random.default_rng(seed)
        self.gen = 1
        self.genomes = layout.random(POP, self.rng)
        self.surnames = _surnames(self.rng, POP)
        golden = 0.61803398875
        self.base_hue = np.array([(i * golden) % 1.0 for i in range(POP)])
        self.lineage = np.arange(POP)
        self.drift = np.zeros(POP)
        self.uid = np.arange(1, POP + 1)
        self.next_uid = POP + 1
        self.history = []          # nesil başına istatistik
        self.best_ever = None      # {"genome", "fit", "gen", "name", "hue"}

    # ── kimlik ──
    def hue(self, i):
        return (self.base_hue[self.lineage[i]] + self.drift[i]) % 1.0

    def name(self, i):
        return f"{self.surnames[self.lineage[i]]} #{self.uid[i]}"

    def lineage_shares(self):
        ids, counts = np.unique(self.lineage, return_counts=True)
        order = np.argsort(-counts)
        return [(int(ids[k]), int(counts[k])) for k in order]

    # ── evrim ──
    def evolve(self, fitness, alive=None):
        fit = np.nan_to_num(np.asarray(fitness, dtype=float), nan=-1e9)
        survivors = int(np.sum(alive)) if alive is not None else -1
        order = np.argsort(-fit)
        b = order[0]
        self.history.append({
            "gen": self.gen, "best": float(fit[b]), "mean": float(np.mean(fit)),
            "median": float(np.median(fit)), "q90": float(np.quantile(fit, 0.9)),
            "lineages": len(np.unique(self.lineage)), "survivors": survivors,
            "top_name": self.name(b), "top_hue": float(self.hue(b)),
        })
        if self.best_ever is None or fit[b] > self.best_ever["fit"]:
            self.best_ever = {"genome": self.genomes[b].copy(), "fit": float(fit[b]),
                              "gen": self.gen, "name": self.name(b), "hue": float(self.hue(b))}

        rng, G = self.rng, self.genomes
        new_g = np.empty_like(G)
        new_lin = np.empty_like(self.lineage)
        new_drift = np.empty_like(self.drift)
        new_uid = np.empty_like(self.uid)

        for k in range(ELITE):                       # elitler
            e = order[k]
            new_g[k], new_lin[k], new_drift[k], new_uid[k] = G[e], self.lineage[e], self.drift[e], self.uid[e]

        def pick():
            c = rng.choice(POP, TOURNAMENT, replace=False)
            return c[np.argmax(fit[c])]

        blocks = self.layout.blocks
        for k in range(ELITE, POP):
            p1, p2 = pick(), pick()
            if fit[p2] > fit[p1]:
                p1, p2 = p2, p1
            child = G[p1].copy()
            if rng.random() < P_CROSS:
                take = rng.random(len(blocks)) < 0.5
                for (s, e), t in zip(blocks, take):
                    if t:
                        child[s:e] = G[p2, s:e]
            mask = rng.random(child.size) < P_MUT
            child[mask] += rng.normal(0, SIGMA, mask.sum())
            big = rng.random(child.size) < P_BIG
            child[big] += rng.normal(0, SIGMA_BIG, big.sum())
            new_g[k] = child
            new_lin[k] = self.lineage[p1]
            new_drift[k] = np.clip(self.drift[p1] + rng.normal(0, 0.012), -0.15, 0.15)
            new_uid[k] = self.next_uid
            self.next_uid += 1

        self.genomes, self.lineage, self.drift, self.uid = new_g, new_lin, new_drift, new_uid
        self.gen += 1

    # ── kayıt ──
    def save(self, path):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        meta = {"gen": self.gen, "surnames": self.surnames, "history": self.history,
                "next_uid": self.next_uid,
                "best_ever": None if self.best_ever is None else
                {k: v for k, v in self.best_ever.items() if k != "genome"}}
        be = self.best_ever["genome"] if self.best_ever else np.zeros(0)
        tmp = path + ".tmp.npz"
        np.savez(tmp, genomes=self.genomes, lineage=self.lineage, drift=self.drift,
                 uid=self.uid, base_hue=self.base_hue, best_genome=be,
                 meta=np.array(json.dumps(meta, ensure_ascii=False)))
        os.replace(tmp, path)

    @classmethod
    def load(cls, layout, path):
        d = np.load(path, allow_pickle=False)
        if d["genomes"].shape[1] != layout.size or d["genomes"].shape[0] != POP:
            raise ValueError("kayıt bu beyin düzeniyle uyumsuz")
        meta = json.loads(str(d["meta"]))
        p = cls(layout)
        p.genomes, p.lineage, p.drift, p.uid = d["genomes"], d["lineage"], d["drift"], d["uid"]
        p.base_hue = d["base_hue"]
        p.gen, p.surnames, p.history, p.next_uid = meta["gen"], meta["surnames"], meta["history"], meta["next_uid"]
        if meta["best_ever"]:
            p.best_ever = dict(meta["best_ever"], genome=d["best_genome"])
        return p


def peek(path):
    """Menü için: kayıtlı ilerlemenin özeti."""
    try:
        d = np.load(path, allow_pickle=False)
        meta = json.loads(str(d["meta"]))
        rec = meta["best_ever"]["fit"] if meta["best_ever"] else 0.0
        return {"gen": meta["gen"], "record": rec}
    except Exception:
        return None
