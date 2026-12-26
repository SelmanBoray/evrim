"""Kural kimliği: bir kaydın hangi kurallarla evrildiğini gösteren kısa özet.

Şampiyon, rekorunu ancak onu doğuran kurallarla yineler: beyin sabitleri, algı, servo,
fizik ya da gövde değişince aynı genom başka yürür. Elle artırılan bir sürüm numarası
unutulabilir; bu yüzden kimlik kuralların kendisinden hesaplanır:

* gövde planının görünüm dışındaki bütün alanları,
* brain ve sim modüllerinin büyük harfli bütün sabitleri; tek dışlama listesi FREE'dir,
  listeye yazılmayan yeni bir sabit kendiliğinden kimliğe girer,
* sabit bir beynin gerçek dünyadaki kısa koşusu: sabit olmayan kod değişikliğini de yakalar.

Koşudaki kesirli sayılar yuvarlanır; işlemciler arasındaki son basamak farkı kimliği değiştirmez.
"""
import dataclasses
import hashlib

import numpy as np

from . import brain, sim

STEPS = 40                        # kısa koşu (kontrol adımı)
LOOKS = {"title", "blurb", "accent", "side"}        # gövde planının yalnız görünen alanları
# Şampiyonun koşusunu etkilemeyen sabitler: rastgele doğum ve mutasyon ayarı, seçim bedeli,
# çipteki yer ve enerji hesabı. Bunlar değişince eski kayıt evrilmeyi sürdürebilir.
FREE = {"SPREAD", "DENSITY", "GAIN_SPREAD", "P_MUT", "P_JUMP", "P_GROW", "P_PRUNE", "STEP", "JUMP",
        "SPIKE_PRICE", "CHIP", "CORE_NEURONS", "CORE_SYN_BYTES", "CORE_AXONS", "SYN_BYTES", "ENERGY_J"}


def constants():
    """Kimliğe giren sabitler: (modül, ad, değer)."""
    return [(m.__name__.rpartition(".")[2], k, repr(v)) for m in (brain, sim)
            for k, v in sorted(vars(m).items()) if k.isupper() and k not in FREE]


def _body(x):
    if dataclasses.is_dataclass(x):
        return [(f.name, _body(getattr(x, f.name))) for f in dataclasses.fields(x) if f.name not in LOOKS]
    return [_body(v) for v in x] if isinstance(x, (list, tuple)) else x


def _probe(layout):
    """Sabit beyin; rastgele doğum ayarına bağlı olmasın diye ham bitlerden kurulur."""
    raw = np.random.PCG64(1).random_raw(2 * layout.size).reshape(2, -1)
    g = layout.lo + (raw[0] % (layout.hi - layout.lo + 1).astype(np.uint64)).astype(int)
    g[layout.is_w & (raw[1] % 2 == 1)] = 0
    return g.astype(np.int16)


def _rounded(x):
    return (np.round(x, 4) + 0.0).tobytes()          # + 0.0: "-0" ile "0" aynı sayılsın


def fingerprint(plan):
    h = hashlib.sha256(repr((_body(plan), constants())).encode())
    h.update(_rounded(sim.Terrain(True, 1).ys))
    w = sim.World(plan, _probe(sim.brain_layout(plan)))
    for _ in range(STEPS):
        w.step()
        h.update(np.packbits(w.brains.spikes).tobytes())
        h.update(_rounded(np.array([(*b.position, b.angle) for b in w.bodies[0]])))
        h.update(_rounded(np.append(w.brains.out, w.dist)))
    return h.hexdigest()[:16]


def rules_id(layout):
    """brain_layout() düzeninin kural kimliği; düzen başına bir kez hesaplanır."""
    if layout.rules is None:
        layout.rules = fingerprint(layout.plan)
    return layout.rules
