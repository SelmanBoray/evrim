"""Genetik algoritma + soy takibi. Genler çipin tamsayı parametreleridir.

Seçim:      turnuva (k = 3); puan = mesafe - atım bedeli
Elitizm:    en yüksek puanlı 3 birey değişmeden geçer
Çaprazlama: nöron bloklu tekdüze çaprazlama (olasılık 0.75)
Mutasyon:   Layout.mutate (ağırlık/öngerilim adımı, sıçrama, yeni sinaps, budama);
            adım büyüklüğü bireyle taşınır ve kendisi de mutasyona uğrar

Şampiyon (best_ever) en uzağa gidendir, eşitlikte ucuz olan. Görevi by_score olan gövdede ise en
yüksek puanlıdır ("en iyi yürüyen"); gösterilen uzunluk yine onun gerçekten gittiği metredir. Dış
destekle yürüyen, desteksiz bir yürüyüş çıkınca şampiyonluğu yitirir.

Yukarıdaki sayılar temel görevindir. Görev (sim.Task) bunları destek azaldıkça değiştirebilir;
dış desteği ve adaları da o belirler.

Her kurucu birey bir soyadı ve renk alır. Çocuk, turnuvadan çıkan daha iyi
ebeveynin soyadını taşır; böylece hangi ailenin popülasyonu ele geçirdiği
ekranda görünür.
"""
import json
import os

import numpy as np

from .brain import GENOME_VERSION
from .rules import rules_id

POP = 96
SIGMA_RANGE = (0.3, 3.0)      # kendini uyarlayan mutasyon adımının sınırları
SIGMA_DRIFT = 0.25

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
        self.task = layout.task
        self.support = self.task.support      # sıradaki neslin dış desteği
        self.rng = np.random.default_rng(seed)
        self.gen = 1
        self.genomes = layout.random(POP, self.rng)
        self.sigma = np.ones(POP)
        self.surnames = _surnames(self.rng, POP)
        golden = 0.61803398875
        self.base_hue = np.array([(i * golden) % 1.0 for i in range(POP)])
        self.lineage = np.arange(POP)
        self.drift = np.zeros(POP)
        self.uid = np.arange(1, POP + 1)
        self.next_uid = POP + 1
        self.merit = None          # soydan gelen puan: (POP,), yalnız Task.memory > 0 iken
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
    def evolve(self, dist, alive=None, price=None, rate=None):
        """Neslin sonucunu işler ve sonrakini üretir. Seçim dist - price ile yapılır;
        geçmişteki ve şampiyondaki uzunluklar bedelsiz metredir. Sonuç, self.support kadar
        destekle koşulmuş olmalıdır."""
        dist = np.nan_to_num(np.asarray(dist, dtype=float), nan=-1e9)
        price = np.zeros(POP) if price is None else np.asarray(price, dtype=float)
        rate = np.zeros(POP) if rate is None else np.asarray(rate, dtype=float)
        fit = dist - price
        survivors = int(np.sum(alive)) if alive is not None else -1
        # Seçimin baktığı değer: puan ve istenirse ebeveynden kalanı. Şampiyon yalnız puanla belirlenir
        old, memory = self.merit, self.task.memory
        merit = fit if old is None or not memory else memory * old + (1.0 - memory) * fit
        order = np.argsort(-merit, kind="stable")
        by_score = self.task.by_score
        far = np.lexsort((price, -dist))[0]          # en uzağa giden; by_score ise şampiyon başkası olabilir
        b = int(np.argmax(fit)) if by_score else far
        self.history.append({
            "gen": self.gen, "best": float(dist[b]), "mean": float(np.mean(dist)),
            "median": float(np.median(dist)), "q90": float(np.quantile(dist, 0.9)),
            "rate": float(np.mean(rate)), "price": float(np.mean(price)),
            "lineages": len(np.unique(self.lineage)), "survivors": survivors,
            "top_name": self.name(b), "top_hue": float(self.hue(b)), "support": self.support,
            "far": float(dist[far]), "far_name": self.name(far),
        })
        be = self.best_ever
        if by_score:
            # desteksiz olan önce gelir; destekliler kendi aralarında puanla yarışır
            better = be is None or (self.support == 0, fit[b]) > (be["support"] == 0, be["fit"] - be["price"])
        else:
            better = be is None or (dist[b], -price[b]) > (be["fit"], -be.get("price", 0.0))
        if better:
            self.best_ever = {"genome": self.genomes[b].copy(), "fit": float(dist[b]),
                              "price": float(price[b]), "rate": float(rate[b]), "support": self.support,
                              "gen": self.gen, "name": self.name(b), "hue": float(self.hue(b))}

        rng, G = self.rng, self.genomes
        new_g = np.empty_like(G)
        new_lin = np.empty_like(self.lineage)
        new_drift = np.empty_like(self.drift)
        new_uid = np.empty_like(self.uid)
        new_sigma = np.empty_like(self.sigma)
        new_merit = np.empty_like(merit)

        def between(pair):
            """Görevin (desteksiz, tam destekli) ayarı, bu neslin desteğine göre."""
            return pair[0] + (pair[1] - pair[0]) * self.support

        elites, rivals = round(between(self.task.elite)), round(between(self.task.tournament))
        p_cross, keep = between(self.task.cross), between(self.task.mutation)

        # Adalar: ilk nesillerde popülasyon birbirine karışmayan parçalardır, her birinin kendi elitleri olur
        n = self.task.islands if self.gen < self.task.merge else 1
        home = np.arange(POP) * n // POP
        elite, slots = [], []
        for i in range(n):
            mine = np.flatnonzero(home == i)
            best = order[home[order] == i][:max(1, elites // n)]
            elite += zip(mine, best)
            slots += list(mine[len(best):])

        for k, e in elite:
            new_g[k], new_lin[k], new_drift[k], new_uid[k] = G[e], self.lineage[e], self.drift[e], self.uid[e]
            new_sigma[k], new_merit[k] = self.sigma[e], merit[e]

        def pick(i):
            c = rng.choice(POP // n, rivals, replace=False) + i * (POP // n)
            return c[np.argmax(merit[c])]

        blocks = self.layout.blocks
        for k in slots:
            p1, p2 = pick(home[k]), pick(home[k])
            if merit[p2] > merit[p1]:
                p1, p2 = p2, p1
            child = G[p1].copy()
            if rng.random() < p_cross:
                take = rng.random(len(blocks)) < 0.5
                for (s, e), t in zip(blocks, take):
                    if t:
                        child[s:e] = G[p2, s:e]
            new_sigma[k] = np.clip(self.sigma[p1] * np.exp(SIGMA_DRIFT * rng.normal()), *SIGMA_RANGE)
            new_g[k] = child
            mutant = self.layout.mutate(child, rng, new_sigma[k])
            if keep < 1.0:
                mutant = np.where(rng.random(mutant.size) < keep, mutant, new_g[k])
            new_g[k] = mutant
            new_lin[k], new_merit[k] = self.lineage[p1], merit[p1]
            new_drift[k] = np.clip(self.drift[p1] + rng.normal(0, 0.012), -0.15, 0.15)
            new_uid[k] = self.next_uid
            self.next_uid += 1

        self.genomes, self.lineage, self.drift, self.uid = new_g, new_lin, new_drift, new_uid
        self.sigma, self.merit = new_sigma, new_merit if memory else None
        self.support = self.task.next_support(self.support, fit)
        self.gen += 1

    # ── kayıt ──
    def save(self, path):
        os.makedirs(os.path.dirname(path), exist_ok=True)
        meta = {"gen": self.gen, "surnames": self.surnames, "history": self.history,
                "next_uid": self.next_uid, "support": self.support,
                "best_ever": None if self.best_ever is None else
                {k: v for k, v in self.best_ever.items() if k != "genome"}}
        be = self.best_ever["genome"] if self.best_ever else np.zeros(0)
        tmp = path + ".tmp.npz"
        merit = np.zeros(0) if self.merit is None else self.merit
        np.savez(tmp, brain=np.array(GENOME_VERSION), rules=np.array(rules_id(self.layout)), genomes=self.genomes, sigma=self.sigma, lineage=self.lineage, drift=self.drift,
                 uid=self.uid, base_hue=self.base_hue, best_genome=be, merit=merit,
                 meta=np.array(json.dumps(meta, ensure_ascii=False)))
        os.replace(tmp, path)

    @classmethod
    def load(cls, layout, path):
        with np.load(path, allow_pickle=False) as f:      # dosya açık kalırsa Windows'ta adı değişemez
            d = dict(f)
        _check(layout, d)
        be = d["best_genome"]
        if d["genomes"].shape[0] != POP or not layout.valid(d["genomes"]) or (be.size and not layout.valid(be)):
            raise ValueError("kayıt bu beyin düzeniyle uyumsuz")
        meta = json.loads(str(d["meta"]))
        if any(d[k].shape != (POP,) for k in ("sigma", "lineage", "drift", "uid", "base_hue")) \
                or len(meta["surnames"]) != POP or (meta["best_ever"] and not be.size):
            raise ValueError("kayıt eksik")
        p = cls(layout)
        p.genomes, p.lineage, p.drift, p.uid = d["genomes"], d["lineage"], d["drift"], d["uid"]
        p.base_hue, p.sigma = d["base_hue"], d["sigma"]
        p.merit = d["merit"] if "merit" in d and d["merit"].size else None
        p.gen, p.surnames, p.history, p.next_uid = meta["gen"], meta["surnames"], meta["history"], meta["next_uid"]
        p.support = meta.get("support", 0.0)
        if meta["best_ever"]:
            p.best_ever = dict(meta["best_ever"], genome=d["best_genome"])
        return p


def _check(layout, d):
    if "brain" not in d or int(d["brain"]) != GENOME_VERSION:
        raise ValueError("kayıt atımlı beyin kaydı değil")
    if "rules" not in d or str(d["rules"]) != rules_id(layout):
        raise ValueError("kayıt başka beyin, fizik ya da gövde kurallarıyla evrilmiş")


def set_aside(path):
    """Kullanılamayan kaydı silmeden boş bir ada taşır; yeni yolu döner.

    Aynı anda başka bir oyun da kayıt ayırıyor olabilir. Ad bu yüzden önce boş bir dosyayla tutulur
    (O_EXCL: iki süreçten yalnız biri açabilir), kayıt sonra onun yerine konur; başkasının yedeği
    hiçbir sistemde ezilmez."""
    root, ext = os.path.splitext(path)
    k = 1
    while True:
        new = f"{root}-eski-{k}{ext}"
        try:
            os.close(os.open(new, os.O_CREAT | os.O_EXCL | os.O_WRONLY))
            break
        except FileExistsError:
            k += 1
    try:
        os.replace(path, new)
    except OSError:
        os.unlink(new)
        raise
    return new


def peek(layout, path):
    """Menü için: kayıtlı ilerlemenin özeti. Kayıt yoksa ya da bu kurallarla sürdürülemezse None."""
    try:
        with np.load(path, allow_pickle=False) as d:
            _check(layout, d)
            meta = json.loads(str(d["meta"]))
        rec = meta["best_ever"]["fit"] if meta["best_ever"] else 0.0
        return {"gen": meta["gen"], "record": rec}
    except Exception:
        return None
