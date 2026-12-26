"""Kural kimliği: bir kaydın hangi kurallarla evrildiğini gösteren kısa özet.

Şampiyon, rekorunu ancak onu doğuran kurallarla yineler: beyin sabitleri, algı, servo,
fizik ya da gövde değişince aynı genom başka yürür. Elle artırılan bir sürüm numarası
unutulabilir; bu yüzden kimlik kuralların kendisinden hesaplanır:

* gövde planının görünüm dışındaki bütün alanları,
* brain ve sim modüllerinin büyük harfli bütün sabitleri; tek dışlama listesi FREE'dir,
  listeye yazılmayan yeni bir sabit kendiliğinden kimliğe girer,
* gövdenin görevi (sim.Task): evrimin huyu (TASK_FREE) dışındaki bütün alanları. Puanlama da
  girer: metreyi değiştirmez ama kayıttaki şampiyonun puanı yeni puanlarla karşılaştırılır,
* sabit bir beynin gerçek dünyadaki kısa koşusu: sabit olmayan kod değişikliğini de yakalar.
  Kendi görevi olan gövde o görevle, desteksiz ve destekli koşar; itmeler ve sonuç da özete girer,
* kendi görevinin kodu (task_code). Kısa koşu, yalnız geç işleyen bir puan kuralını göremez.
  Açıklama ve boşluk değişikliği kimliği değiştirmez, kodun yeniden yazılması değiştirir.

Başka bir gövdenin görevi ya da kimsenin kullanmadığı bir poz kimliğe girmez: yeni bir beceri
eklemek eski kayıtları geçersiz kılmaz. Plana ya da Task'a yeni bir alan eklenirse etkisiz değeri
NEUTRAL'e yazılır; yazılmazsa bütün kimlikler değişir.

Koşudaki kesirli sayılar yuvarlanır; işlemciler arasındaki son basamak farkı kimliği değiştirmez.
"""
import ast
import dataclasses
import hashlib
import inspect
import io
import tokenize

import numpy as np

from . import brain, sim

STEPS = 40                        # kısa koşu (kontrol adımı)
# Gövde planının yalnız görünen alanları. Pozlar da burada: koşuyu başlatan poz görevle birlikte girer.
LOOKS = {"title", "blurb", "accent", "side", "lane", "tone", "decor", "poses"}
# Sonradan eklenen alanların etkisiz değeri: alan bu değerdeyse kural eskisiyle aynıdır, kimliğe girmez.
NEUTRAL = {"r2": None, "cm": None, "gyr": 0.0, "torque_lo": None, "spring": 0.0, "damp": 0.0,
           "springs": [], "muscle": False, "tight": 0.0, "solid": [],
           "lethal": None, "min_h": None, "pose": None, "lag": 0.0, "by_score": False}
# Şampiyonun koşusunu etkilemeyen sabitler: rastgele doğum ve mutasyon ayarı, seçim bedeli,
# çipteki yer ve enerji hesabı. Bunlar değişince eski kayıt evrilmeyi sürdürebilir.
FREE = {"SPREAD", "DENSITY", "GAIN_SPREAD", "P_MUT", "P_JUMP", "P_GROW", "P_PRUNE", "STEP", "JUMP",
        "SPIKE_PRICE", "CHIP", "CORE_NEURONS", "CORE_SYN_BYTES", "CORE_AXONS", "SYN_BYTES", "ENERGY_J",
        "TASKS", "PLAN_TASK"}     # görev tablosu: gövdenin kendi görevi task_rules ile girer
# Görevin evrimi yöneten, tek bir koşuyu etkilemeyen ayarları. Şampiyonun koştuğu destek payı kayıttadır.
TASK_FREE = {"support", "GOOD", "FADE", "islands", "merge", "memory", "tournament", "elite", "cross", "mutation"}


def constants():
    """Kimliğe giren sabitler: (modül, ad, değer)."""
    out = [(m.__name__.rpartition(".")[2], k, v) for m in (brain, sim)
           for k, v in sorted(vars(m).items()) if k.isupper() and k not in FREE]
    # öngerilimin yalnız sınırları kuraldır; üçüncü değer rastgele doğum ve mutasyonun yayılımıdır
    return [(m, k, repr({g: b[:2] for g, b in v.items()} if k == "BIAS" else v)) for m, k, v in out]


def _body(x):
    if dataclasses.is_dataclass(x):
        return [(f.name, _body(getattr(x, f.name))) for f in dataclasses.fields(x)
                if f.name not in LOOKS and not _neutral(f.name, getattr(x, f.name))]
    return [_body(v) for v in x] if isinstance(x, (list, tuple)) else x


def _neutral(name, value):
    return name in NEUTRAL and value == NEUTRAL[name]


def task_rules(plan, task):
    """Görevin kimliğe giren kuralları: [(ad, değer)]. Temel görevinki boştur."""
    out = []
    for k in dir(task):
        v = getattr(task, k)
        if k[0] == "_" or callable(v) or k in TASK_FREE or _neutral(k, v):
            continue
        out.append((k, _body(plan.poses[v] if k == "pose" and isinstance(v, str) else v)))
    if task.by_score:             # şampiyonu puan seçiyorsa atım bedeli de puanın parçasıdır
        out.append(("SPIKE_PRICE", sim.SPIKE_PRICE))
    return out


def task_code(task):
    """Görevin yöntemleri: [(ad, sözcükleri)]. Yorum, açıklama ve boşluklar atılır; evrimin huyu olan
    next_support girmez. Sözcüklere bakılır, çünkü derlenmiş kod Python sürümüne göre değişir."""
    out = {}
    for cls in reversed(type(task).__mro__[:-1]):
        src = inspect.cleandoc("\n" + inspect.getsource(cls))
        for f in ast.parse(src).body[0].body:
            if isinstance(f, ast.FunctionDef) and f.name != "next_support":
                out[f.name] = _words(ast.get_source_segment(src, f))
    return sorted(out.items())


def _words(src):
    skip = {tokenize.COMMENT, tokenize.NL, tokenize.ENDMARKER}
    out, last = [], None
    for t in tokenize.generate_tokens(io.StringIO(src).readline):
        if t.type in skip:
            continue
        note = t.type == tokenize.STRING and last in (tokenize.NEWLINE, tokenize.INDENT)
        if not note:                  # satır başındaki dizgi açıklamadır
            out.append(tokenize.tok_name[t.type] if not t.string.strip() else t.string)
        last = t.type
    return out


def _effective(plan, task):
    """Koşuda geçerli olan plan: görevin kendi düşme kuralı planınkinin yerine geçer (World gibi)."""
    if task.min_h is not None:
        plan = dataclasses.replace(plan, min_h=task.min_h)
    if task.lethal is not None:
        plan = dataclasses.replace(plan, parts=[dataclasses.replace(p, lethal=p.name in task.lethal)
                                                for p in plan.parts])
    return plan


def _probe(layout):
    """İki sabit beyin: biri taşkın, öteki sessiz (sinapsı yok, olabildiğince ayakta kalır).
    Rastgele doğum ayarına bağlı olmasın diye ham bitlerden kurulur."""
    raw = np.random.PCG64(1).random_raw(2 * layout.size).reshape(2, -1)
    g = layout.lo + (raw[0] % (layout.hi - layout.lo + 1).astype(np.uint64)).astype(int)
    g[layout.is_w & (raw[1] % 2 == 1)] = 0
    return np.stack([g, np.where(layout.is_w, 0, np.clip(0, layout.lo, layout.hi))]).astype(np.int16)


def _rounded(x):
    return (np.round(x, 4) + 0.0).tobytes()          # + 0.0: "-0" ile "0" aynı sayılsın


def fingerprint(plan, task=None):
    """task: Task ya da sim.TASKS'taki adı; None gövdenin kendi görevi."""
    task = sim.task_of(plan, task)
    h = hashlib.sha256(repr((_body(_effective(plan, task)), constants())).encode())
    for land in (sim.Terrain(), sim.Terrain(True, 1)):
        h.update(_rounded(np.append(land.xs, land.ys)))
    g = _probe(sim.brain_layout(plan, task))
    _run(h, sim.World(plan, g, task=task), STEPS)
    if type(task) is not sim.Task:
        h.update(repr((task_rules(plan, task), task_code(task))).encode())
        for support in (0.0, 1.0):
            w = sim.World(plan, g, task=task, support=support)
            _run(h, w, 2 * STEPS if support else STEPS)
            h.update(_rounded(w.result()))
            w.t = sim.EPISODE - STEPS * sim.CTRL_DT  # saat sona alınır: zamanı gelince olanlar (itme) da koşuya girer
            _run(h, w, STEPS // 2)
            h.update(_rounded(w.result()))
    return h.hexdigest()[:16]


def _run(h, w, steps):
    for _ in range(steps):
        w.step()
        h.update(np.packbits(w.brains.spikes).tobytes())
        h.update(_rounded(np.array([(*b.position, b.angle) for b in w.flat_bodies])))
        h.update(_rounded(np.append(w.brains.out, w.dist)))


def rules_id(layout):
    """brain_layout() düzeninin kural kimliği; düzen başına bir kez hesaplanır."""
    if layout.rules is None:
        layout.rules = fingerprint(layout.plan, layout.task)
    return layout.rules
