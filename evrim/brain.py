"""Atımlı (spiking) beyin: Intel Loihi 1 nöron modelinin tamsayı benzetimi.

Gerçek çipte çalışmaz; çipin kurallarına uyar (Davies ve ark. 2018, IEEE Micro,
doi 10.1109/MM.2018.112130359; güncelleme kuralı Lava ve Brian2Loihi'den):

* Zaman ayrıktır. t tikinde çıkan atım hedefe t+1'de ulaşır. Loihi'de tik süresi
  değişkendir; TICK_MS çipin değil bizim seçimimizdir.
* Akım u ve zar v işaretli 24 bit tamsayıdır (u taşınca başa sarar, v doyar):
      u ← u·(4096-δu)/4096 + Σ J·atım        v ← v·(4096-δv)/4096 + u + öngerilim
  Kalan değer sıfıra doğru yuvarlanır. v > eşik olunca nöron atar, v sıfırlanır ve
  dinlenme boyunca sıfırda kalır (bu sırada u işlemeye devam eder).
* Sinaps ağırlığı w işaretli 8 bittir. Karışık işaretli sinapsta çipin mantisi çifttir:
  mantis = 2w, J = mantis · 2^(6+e); e kaynak ve hedef öbeğine ortaktır. Ağırlığı 0 olan
  sinaps çipte yer tutmaz.
* Nöronlar arasında yalnız 0/1 atım dolaşır; her nöron yalnız kendi durumunu görür.
* Sürekli sayılar yalnız sınırda, çipin dışındadır: algılar atım dizisine kodlanır,
  motor atımları alçak geçiren bir izle eklem komutuna çözülür.

Basitleştirmeler: öğrenme (STDP), sinaps gecikmesi, dal bölmeleri ve gürültü yok.

Nöron sırası her yerde: girdi | tempo, halka, ara (gizli) | motor (çıktı).

* Girdi: kodlayıcının atım kanalları. Atım sıklığı algının büyüklüğüyle orantılıdır.
  Çipe dışarıdan atım olarak girerler, çipte nöron yeri tutmazlar.
* Tempo + halka: ritmin kaynağı. Tempo nöronu sabit öngerilimle dolar; her atımı
  halkadaki jetonu bir ileri taşır, 16 atım bir tam devirdir. Öngerilim bir gendir;
  algılar da tempoya bağlanıp ritmi hızlandırabilir ya da durdurabilir.
* Ara: sızıntılı topla-ve-ateşle (LIF), kendi aralarında yinelemeli.
* Motor: dinlenmede 1/OUT_DIV sıklığında atar. Bu sıklık 0 komutudur (doğuş pozu);
  susma -1, iki katı +1.
"""
import numpy as np

# ── zaman ──
TICK_MS = 2.0
_TICKS = (25, 3)                    # kontrol adımı başına 25/3 tik (60 Hz × 2 ms): 8, 8, 9, ...

# ── çip (Loihi 1) ──
CHIP = "Loihi 1 (benzetim)"
WEIGHT_BITS = 8
W_LO, W_HI = -128, 127              # mantis -256..254, hep çift
DECAY_ONE = 4096                    # 12 bit sönüm birimi
V_MAX = 2 ** 23 - 1                 # 24 bit işaretli durum
BIAS_MAX = 4095                     # 13 bit işaretli öngerilim mantisi
CORE_NEURONS = 1024                 # çekirdek başına nöron
CORE_SYN_BYTES = 128 * 1024         # çekirdek başına sinaps belleği
CORE_AXONS = 4096                   # çekirdek başına gelen akson
SYN_BYTES = 2                       # varsayım: 8 bit ağırlık + 8 bit hedef dizini

# Loihi 1 enerji değerleri. Kaynak olarak Davies ve ark. 2018 gösterilir, ama rakamlar
# makalenin kendisinden doğrulanmadı. Sonuç bir tahmindir: sızıntı akımı, gömülü
# işlemciler ve giriş/çıkış dahil değildir; beyin tek çekirdeğe sığdığından karolar
# arası taşıma (3.0-4.0 pJ/sıçrama) da yoktur.
ENERGY_J = {
    "synop": 23.6e-12,              # bir atımın bir sinapsta işlenmesi (en az)
    "update": 81e-12,               # etkin nöronun bir tik güncellenmesi. Edilgeni 52 pJ;
}                                   # burada her nöron etkin sayılır (üst sınır)

# ── nöron öbekleri ──
RING = 16                           # halka nöronu; 16 tempo atımı bir devir
INTER = 12                          # ara nöron
THETA = 1024 << 6                   # girdi atımları dahilın eşiği (mantis 1024)
IN_DIV = 2                          # tam algı: 2 tikte bir atım (250 Hz)
OUT_DIV = 8                         # motor dinlenmesi: 8 tikte bir atım (62.5 Hz)
# (δu, δv), 1/4096 biriminde: 4096 = bellek yok, 0 = sızıntısız
DECAY = {"tempo": (4096, 32), "ring": (4096, 0), "inter": (512, 256), "out": (512, 256)}
REFRACTORY = {"tempo": 1, "ring": 1, "inter": 2, "out": 1}   # atımdan sonra susulan tik
OUT_REST = 1500                     # motoru 8 tikte bir attıran öngerilim mantisi
BIAS_SHIFT = 3                      # öngerilim = mantis · 2^3
# üsler: J = w · 2^üs, [kaynak][hedef]. Çipteki karşılığı e = üs - 7.
EXP = {"in": {"tempo": 5, "inter": 4, "out": 6},
       "ring": {"inter": 8, "out": 9},
       "inter": {"inter": 6, "out": 7}}
RING_EXP = 9                        # halkanın kendi sabit sinapsları
W_STEP = 77                         # tempo -> halka itmesi: biri eşiğe yetmez, ikisi yeter
TRACE = 0.5                         # çözücü izinin kontrol adımı başına yenilenme payı (~24 ms)

# ── genler ──
TEMPO_HZ = (0.4, 4.0)               # algısız devir sıklığının sınırları
GENOME_VERSION = 1


def tempo_gene(hz):
    """Halkayı saniyede hz kez döndüren tempo öngerilimi mantisi."""
    n = 1000 / (np.asarray(hz) * RING * TICK_MS) - REFRACTORY["tempo"]
    leak = DECAY["tempo"][1] / DECAY_ONE
    return THETA * leak / (1 - (1 - leak) ** n) / (1 << BIAS_SHIFT)


def ticks_between(step):
    """step numaralı kontrol adımına düşen tik sayısı."""
    a, b = _TICKS
    return (step + 1) * a // b - step * a // b


class Layout:
    """Genomun çip ağına açılımı. Bütün genler tamsayıdır.

    twin_in, twin_out: karşı taraftaki eş girdinin/çıktının dizini (orta hatta kendisi).
    Eşi olan gövdelerde beynin yalnız bir yarısı genomdadır, öteki yarı onun aynasıdır:
    halkada ayna yarım devir ileridir, böylece iki yan aynı işi ters evrede yapar.

    Çaprazlama blokları bir nöronun gelen sinapsları ve öngerilimidir.
    """

    def __init__(self, n_in, n_out, twin_in=None, twin_out=None):
        self.n_in, self.n_out = n_in, n_out
        twin_in = np.arange(n_in) if twin_in is None else np.asarray(twin_in)
        twin_out = np.arange(n_out) if twin_out is None else np.asarray(twin_out)
        self.mirrored = bool((twin_out != np.arange(n_out)).any())
        self.n_hid = nh = 1 + RING + INTER
        self.n = n_in + nh + n_out
        self.tempo = n_in
        self.ring = slice(n_in + 1, n_in + 1 + RING)
        self.inter = slice(n_in + 1 + RING, n_in + nh)
        self.outs = slice(n_in + nh, self.n)

        idx = np.arange(self.n)
        twin = idx.copy()
        if self.mirrored:
            twin[:n_in] = twin_in
            twin[self.ring] = self.ring.start + (np.arange(RING) + RING // 2) % RING
            twin[self.inter] = self.inter.start + (np.arange(INTER) + INTER // 2) % INTER
            twin[self.outs] = self.outs.start + twin_out
        self.twin = twin

        # gen haritası: gmap[hedef, kaynak] ve bmap[hedef] -> gen dizini (-1: yok)
        n_post = nh + n_out
        self.gmap = np.full((n_post, n_in + nh), -1)
        self.bmap = np.full(n_post, -1)
        self.kind, self.blocks = [], []       # kind: genin türü (KINDS dizini)
        sources = {"tempo": [("in", idx[:n_in])],
                   "inter": [("in", idx[:n_in]), ("ring", idx[self.ring]), ("inter", idx[self.inter])]}
        sources["out"] = sources["inter"]
        for group, posts in (("tempo", [self.tempo]), ("inter", idx[self.inter]), ("out", idx[self.outs])):
            for post in posts:
                if twin[post] < post:
                    continue                  # aynası zaten yazıldı
                start = len(self.kind)
                for src, pres in sources[group]:
                    for pre in pres:
                        if twin[post] == post and twin[pre] < pre:
                            continue          # orta hat nöronu iki yanı eşit dinler
                        g = len(self.kind)
                        self.kind.append(KINDS.index((src, group)))
                        self.gmap[post - n_in, pre] = self.gmap[twin[post] - n_in, twin[pre]] = g
                self.bmap[post - n_in] = self.bmap[twin[post] - n_in] = len(self.kind)
                self.kind.append(KINDS.index(("bias", group)))
                self.blocks.append((start, len(self.kind)))
        self.kind = np.array(self.kind)
        self.size = len(self.kind)
        self.is_w = np.array([k[0] != "bias" for k in KINDS])[self.kind]
        self.lo = np.array([BIAS[k[1]][0] if k[0] == "bias" else W_LO for k in KINDS])[self.kind]
        self.hi = np.array([BIAS[k[1]][1] if k[0] == "bias" else W_HI for k in KINDS])[self.kind]
        self.density = np.array([DENSITY.get(k, 1.0) for k in KINDS])[self.kind]
        self.spread = np.array([BIAS[k[1]][2] if k[0] == "bias" else SPREAD[k] for k in KINDS])[self.kind]

    def random(self, n, rng):
        """n rastgele seyrek beyin; beyin başına bir kazanç, sakinden taşkına çeşitlilik verir."""
        gain = np.exp(GAIN_SPREAD * rng.normal(size=(n, 1)))
        g = rng.normal(0, 1, (n, self.size)) * self.spread * np.where(self.is_w, gain, 1.0)
        g[rng.random(g.shape) >= self.density] = 0
        t = self.bmap[0]
        g[:, t] = tempo_gene(np.exp(rng.uniform(np.log(0.7), np.log(3.0), n)))
        return self.clip(g)

    def clip(self, g):
        return np.clip(np.rint(g), self.lo, self.hi).astype(np.int16)

    def mutate(self, g, rng, sigma=1.0):
        """Genomu yerinde değiştirir. Adım, genin rastgele beyinlerdeki yayılımı cinsindendir."""
        size = g.size
        on = ~self.is_w | (g != 0)
        x = g.astype(float)
        step = self.spread * rng.normal(size=size)
        dice = rng.random(size)
        change = on & (dice < P_MUT)
        jump = on & (dice >= P_MUT) & (dice < P_MUT + P_JUMP)
        grow = ~on & (dice < P_GROW)                     # yeni sinaps
        prune = on & self.is_w & (rng.random(size) < P_PRUNE)
        x[change] += sigma * STEP * step[change]
        x[jump] += JUMP * step[jump]
        x[grow] = step[grow]
        x[prune] = 0
        g[:] = self.clip(x)
        return g

    def valid(self, g):
        """Genom(lar) bu düzende çipe yüklenebilir mi?"""
        g = np.asarray(g)
        return (g.shape[-1] == self.size and np.issubdtype(g.dtype, np.integer)
                and bool(((g >= self.lo) & (g <= self.hi)).all()))


KINDS = [("in", "tempo"), ("in", "inter"), ("ring", "inter"), ("inter", "inter"),
         ("in", "out"), ("ring", "out"), ("inter", "out"),
         ("bias", "tempo"), ("bias", "inter"), ("bias", "out")]
# öngerilim genleri (mantis): (alt, üst, yayılım)
BIAS = {"tempo": (int(tempo_gene(TEMPO_HZ[0])), int(tempo_gene(TEMPO_HZ[1])), 100),
        "inter": (-2000, 2000, 400), "out": (-2500, 2500, 250)}
SPREAD = {("in", "tempo"): 20, ("in", "inter"): 40, ("ring", "inter"): 40, ("inter", "inter"): 40,
          ("in", "out"): 30, ("ring", "out"): 40, ("inter", "out"): 30}
DENSITY = {("in", "tempo"): 0.1, ("in", "inter"): 0.25, ("inter", "inter"): 0.25,
           ("in", "out"): 0.25, ("inter", "out"): 0.5}
GAIN_SPREAD = 0.4
P_MUT, P_JUMP, P_GROW, P_PRUNE = 0.03, 0.003, 0.01, 0.005
STEP, JUMP = 0.35, 1.5


_TRUE = np.array([True])


def _decay(x, keep):
    """x · keep / 4096, sıfıra doğru yuvarlanmış."""
    x = x * keep
    x += (x >> 63) & (DECAY_ONE - 1)
    x >>= 12
    return x


class Brains:
    """P beynin aynı anda adımlanması. Atım, sinaps işlemi ve enerji sayaçlarını tutar."""

    def __init__(self, layout, genomes):
        g = np.atleast_2d(genomes)
        if not layout.valid(g):
            raise ValueError("genom bu beynin sınırlarına uymuyor")
        self.layout = L = layout
        self.P = P = g.shape[0]
        self.n_in, self.n_hid, self.n_out = L.n_in, L.n_hid, L.n_out
        n_post, n_pre = L.gmap.shape
        ni, ns = L.n_in, L.n_hid + L.n_out

        pad = np.concatenate([g.astype(np.int32), np.zeros((P, 1), np.int32)], axis=1)
        self.W = W = pad[:, L.gmap]                      # (P, hedef, kaynak), 8 bit değerler
        ring = np.arange(1, 1 + RING)
        W[:, ring, L.tempo] = W_STEP
        # Atan halka nöronu, ardılı dışındakilerin tempodan aldığı yükü tam olarak geri alır;
        # yük yalnız ardılda kalır ve sıradaki tempo atımı onu eşikten geçirir.
        clear = np.full((RING, RING), -W_STEP)
        np.fill_diagonal(clear, 0)
        clear[(np.arange(RING) + 1) % RING, np.arange(RING)] = 0
        W[:, 1:1 + RING, L.ring] = clear

        # üsler ve öbek sabitleri
        post = [("tempo", slice(0, 1)), ("ring", slice(1, 1 + RING)),
                ("inter", slice(1 + RING, L.n_hid)), ("out", slice(L.n_hid, n_post))]
        pre = [("in", slice(0, ni)), ("ring", L.ring), ("inter", L.inter)]
        exp = np.zeros((n_post, n_pre), int)
        exp[1:1 + RING, ni:ni + 1 + RING] = RING_EXP
        self.keep_u = np.zeros(n_post, np.int64)
        self.keep_v = np.zeros(n_post, np.int64)
        self.ref_len = np.empty(n_post, np.int64)
        for name, sl in post:
            du, dv = DECAY[name]
            self.keep_u[sl], self.keep_v[sl] = DECAY_ONE - du, DECAY_ONE - dv
            self.ref_len[sl] = REFRACTORY[name]
            for src, ps in pre:
                exp[sl, ps] = EXP[src].get(name, exp[sl, ps]) if src in EXP else 0
        self.exp = exp                                   # J = w · 2^exp; çipteki e = exp - 7
        self._charge = (W << exp).transpose(0, 2, 1).astype(np.int32)   # J: (P, kaynak, hedef)

        mant = np.where(L.bmap >= 0, pad[:, L.bmap], 0).astype(np.int64)
        mant[:, L.n_hid:] += OUT_REST
        self.bias = np.clip(mant, -BIAS_MAX, BIAS_MAX) << BIAS_SHIFT

        nz = W != 0
        self.fan_out = np.zeros((P, L.n), np.int64)
        self.fan_out[:, :n_pre] = nz.sum(axis=1)
        self.n_syn = nz.sum(axis=(1, 2))

        self.v_in = np.zeros((P, ni), np.int64)           # kodlayıcı toplayıcıları (çip dışı)
        self.u = np.zeros((P, n_post), np.int64)
        self.v_int = np.zeros((P, n_post), np.int64)
        self.v_int[:, 1] = W_STEP << RING_EXP            # jeton ilk halka nöronunda
        self.ref = np.zeros((P, n_post), np.int64)
        self._events = np.zeros((2, 0), np.intp)         # önceki tikin atımları: (beyin, kaynak)
        self.trace = np.ones((P, L.n_out))
        self.out = np.zeros((P, L.n_out))
        self.spikes = None
        self.step_no = 0
        self.n_spikes = np.zeros(P, np.int64)            # bütün nöronlar
        self.n_body = np.zeros(P, np.int64)              # gizli + çıktı
        self.n_synops = np.zeros(P, np.int64)            # hedefe ulaşan atımların sinapsları
        self._due = np.zeros(P, np.int64)                # son tikte çıkan, henüz ulaşmamış atımlarınki
        self.n_ticks = np.zeros(P, np.int64)

    def __call__(self, x, alive=None):
        """x: (P, n_in) algı şiddetleri, 0..1. Bir kontrol adımı kadar tik koşar.

        alive: (P,) maskesi. Ölenin bütün durumu son yaşadığı adımdaki hâliyle donar: hesaba yalnız
        yaşayanların satırları girer."""
        ni, nh = self.n_in, self.n_hid
        T = ticks_between(self.step_no)
        self.step_no += 1
        live = np.ones(self.P, bool) if alive is None else np.asarray(alive, bool)
        full = bool(live.all())
        rows = slice(None) if full else np.flatnonzero(live)
        v_in, u, v, ref, bias = (a[rows] for a in (self.v_in, self.u, self.v_int, self.ref, self.bias))
        drive = np.rint(np.clip(x[rows], 0.0, 1.0) * (THETA // IN_DIV)).astype(np.int64)
        raster = np.zeros((T, len(u), self.layout.n), np.uint8)
        n_pre = ni + nh
        c, pre = self._events
        if not full:                                     # ölenin yoldaki atımları düşer, kalanlar yeni satırına
            on = live[c]
            c, pre = (np.cumsum(live) - 1)[c[on]], pre[on]
        for t in range(T):
            # kodlayıcı: algı birikir, eşiği her aşışında bir atım (artan saklanır)
            v_in += drive
            f_in = v_in >= THETA
            v_in -= f_in * THETA

            u = _decay(u, self.keep_u)
            if c.size:                                   # yalnız atan nöronların sinapsları işlenir
                first = np.flatnonzero(np.concatenate([_TRUE, c[1:] != c[:-1]]))
                u[c[first]] += np.add.reduceat(self._charge[c if full else rows[c], pre], first, axis=0)
            u = ((u + 2 ** 23) & (2 ** 24 - 1)) - 2 ** 23        # 24 bitte başa sarar
            v = _decay(v, self.keep_v)
            v += u
            v += bias
            np.minimum(v, V_MAX, out=v)
            np.maximum(v, -V_MAX, out=v)
            v *= ref == 0                           # dinlenen nöron sıfırda tutulur
            f = v > THETA
            v *= ~f
            ref = np.maximum(ref - 1, 0) + f * self.ref_len

            s = raster[t]
            s[:, :ni], s[:, ni:] = f_in, f
            c, pre = np.nonzero(s[:, :n_pre])
        self.v_in[rows], self.u[rows], self.v_int[rows], self.ref[rows] = v_in, u, v, ref
        self._events = (c if full else rows[c], pre)
        if not full:                                     # ölenlerin satırları dökümde boştur
            packed, raster = raster, np.zeros((T, self.P, self.layout.n), np.uint8)
            raster[:, rows] = packed
        self.spikes = raster
        count = raster.sum(axis=0, dtype=np.int64)
        self.n_spikes += count.sum(axis=1)
        self.n_body += count[:, ni:].sum(axis=1)
        # Atım hedefine sonraki tikte ulaşır; sinaps işlemi o tik yaşanırsa sayılır.
        self.n_synops += live * self._due
        self._due = (raster[-1] * self.fan_out).sum(axis=1)
        self.n_synops += (count * self.fan_out).sum(axis=1) - self._due
        self.n_ticks += T * live
        # çözücü: motor atım sıklığı / F0 izi, 1 = dinlenme
        self.trace[rows] += TRACE * (count[rows, n_pre:] * (OUT_DIV / T) - self.trace[rows])
        self.out = np.clip(self.trace - 1.0, -1.0, 1.0)
        return self.out

    # ── gözlem ──
    @property
    def v(self):
        """Zar gerilimi / eşik: (P, gizli + çıktı)."""
        return self.v_int / THETA

    def synapses(self, c):
        """(kaynak, hedef, w): genel nöron dizinleri ve -128..127 ağırlıklar (mantis = 2w)."""
        post, pre = np.nonzero(self.W[c])
        return pre, post + self.n_in, self.W[c][post, pre]

    @property
    def rate_hz(self):
        """Gizli ve çıktı nöronlarının yaşam boyu ortalama atım sıklığı: (P,)."""
        sec = np.maximum(self.n_ticks, 1) * (TICK_MS / 1000)
        return self.n_body / (sec * (self.n_hid + self.n_out))

    @property
    def energy_j(self):
        return (self.n_synops * ENERGY_J["synop"]
                + self.n_ticks * (self.n_hid + self.n_out) * ENERGY_J["update"])

    def stats(self, c):
        return {"spikes": int(self.n_spikes[c]), "synops": int(self.n_synops[c]),
                "energy_j": float(self.energy_j[c]), "rate_hz": float(self.rate_hz[c]),
                "ticks": int(self.n_ticks[c])}

    def chip_usage(self):
        """Bir beynin çipteki yeri. Girdi kanalları nöron değil aksondur; sinaps sayısı
        popülasyondaki en büyük beynindir."""
        n, syn, axons = self.n_hid + self.n_out, int(self.n_syn.max()), self.n_in + self.n_hid
        cores = max(-(-n // CORE_NEURONS), -(-syn * SYN_BYTES // CORE_SYN_BYTES), -(-axons // CORE_AXONS))
        return {"neurons": n, "synapses": syn, "cores": cores, "weight_bits": WEIGHT_BITS,
                "tick_ms": TICK_MS, "chip": CHIP}
