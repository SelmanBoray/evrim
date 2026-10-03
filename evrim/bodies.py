"""Gövde planları.

Bütün ölçüler SI birimindedir (metre, kilogram, N·m). Yaratık +x yönüne bakar,
y yukarıdır. Her uzuv bir kapsüldür (yarıçaplı doğru parçası); bu hem fizik
şekli hem de çizim şekli olduğu için ekranda gördüğün şey çarpışan şeyin
kendisidir.

Eklem açı sınırları "doğuş pozuna" göredir: çocuk.açı - ebeveyn.açı = 0 iken
yaratık aşağıda tanımlanan duruştadır. Pozitif açı saat yönünün tersidir; aşağı
sarkan bir bacak için pozitif dönüş ayağı öne (+x) götürür.
"""
from dataclasses import dataclass, field


@dataclass
class Part:
    name: str
    a: tuple
    b: tuple
    r: float                  # kapsül yarıçapı
    mass: float
    kind: str = "limb"        # torso | limb | foot | tail
    side: str = "mid"         # far | mid | near  (çizim derinliği)
    sensor: bool = False      # zemin teması beyne girdi olarak verilir
    lethal: bool = False      # zemine değerse yaratık "düşmüş" sayılır
    friction: float = 0.8
    extras: list = field(default_factory=list)   # [(merkez, yarıçap, kütle)] ek daireler (kafa vb.)


@dataclass
class Joint:
    name: str
    parent: str
    child: str
    at: tuple
    lo: float
    hi: float
    torque: float             # N·m, kas gücü sınırı
    speed: float = 9.0        # rad/s, en yüksek eklem hızı


@dataclass
class Plan:
    key: str
    title: str
    blurb: str
    parts: list
    joints: list
    track: str                # mesafesi ölçülen parça
    accent: tuple             # menüde kullanılan renk
    min_h: float = 0.0        # gövde merkezi bu yüksekliğin altına çökerse "düştü" (sürünmeyi engeller)


def _leg_pair(make):
    """make(side) -> (parts, joints); uzak ve yakın bacağı üretir."""
    parts, joints = [], []
    for side in ("far", "near"):
        p, j = make(side)
        parts += p
        joints += j
    return parts, joints


# ─────────────────────────────── İNSANSI ────────────────────────────────
def _biped():
    torso = Part("gövde", (0, 0.95), (0, 1.45), 0.13, 30, kind="torso", lethal=True,
                 extras=[((0.02, 1.70), 0.11, 5.0)])

    def leg(s):
        t = "Y" if s == "near" else "U"
        return ([
            Part(f"uyluk{t}", (0, 0.93), (0.02, 0.52), 0.065, 7.0, side=s),
            Part(f"baldır{t}", (0.02, 0.52), (0, 0.13), 0.05, 3.5, side=s),
            Part(f"ayak{t}", (-0.05, 0.038), (0.17, 0.038), 0.035, 1.1, kind="foot",
                 side=s, sensor=True, friction=1.0),
        ], [
            Joint(f"kalça{t}", "gövde", f"uyluk{t}", (0, 0.93), -0.5, 1.7, 220),
            Joint(f"diz{t}", f"uyluk{t}", f"baldır{t}", (0.02, 0.52), -2.3, 0.0, 180),
            Joint(f"bilek{t}", f"baldır{t}", f"ayak{t}", (0, 0.09), -0.8, 0.8, 90),
        ])

    p, j = _leg_pair(leg)
    return Plan("insansi", "İnsansı", "İki bacak, dik gövde. Denge en zoru.",
                [torso] + p, j, "gövde", (255, 170, 90), min_h=0.75)


# ─────────────────────────────── RAPTOR ─────────────────────────────────
def _raptor():
    torso = Part("gövde", (-0.35, 1.0), (0.30, 1.06), 0.14, 24, kind="torso", lethal=True,
                 extras=[((0.48, 1.24), 0.08, 1.5), ((0.64, 1.36), 0.105, 2.5)])
    tail = Part("kuyruk", (-0.42, 1.0), (-1.15, 1.08), 0.06, 3.0, kind="tail")

    def leg(s):
        t = "Y" if s == "near" else "U"
        return ([
            Part(f"uyluk{t}", (0, 0.95), (0.18, 0.60), 0.07, 5.0, side=s),
            Part(f"baldır{t}", (0.18, 0.60), (-0.05, 0.25), 0.05, 2.5, side=s),
            Part(f"tarsus{t}", (-0.05, 0.25), (0.06, 0.07), 0.04, 0.8, side=s),
            Part(f"pençe{t}", (-0.09, 0.032), (0.17, 0.032), 0.03, 0.4, kind="foot",
                 side=s, sensor=True, friction=1.0),
        ], [
            Joint(f"kalça{t}", "gövde", f"uyluk{t}", (0, 0.95), -1.0, 1.2, 170),
            Joint(f"diz{t}", f"uyluk{t}", f"baldır{t}", (0.18, 0.60), -1.6, 0.6, 130),
            Joint(f"bilek{t}", f"baldır{t}", f"tarsus{t}", (-0.05, 0.25), -0.6, 1.6, 80),
            Joint(f"parmak{t}", f"tarsus{t}", f"pençe{t}", (0.06, 0.06), -0.8, 0.8, 30),
        ])

    p, j = _leg_pair(leg)
    joints = [Joint("kuyruk", "gövde", "kuyruk", (-0.40, 1.0), -0.6, 0.6, 80)] + j
    return Plan("raptor", "Raptor", "Kuyruklu iki ayaklı. Kuyruk denge ağırlığı.",
                [torso, tail] + p, joints, "gövde", (120, 230, 140), min_h=0.62)


# ───────────────────────────── DÖRT AYAKLI ──────────────────────────────
def _quadruped():
    torso = Part("gövde", (-0.45, 0.72), (0.45, 0.72), 0.13, 20, kind="torso", lethal=True,
                 extras=[((0.60, 0.86), 0.07, 1.0), ((0.73, 0.97), 0.11, 2.0)])

    def legs(s):
        t = "Y" if s == "near" else "U"
        return ([
            Part(f"önkol{t}", (0.38, 0.68), (0.40, 0.38), 0.05, 1.5, side=s),
            Part(f"önayak{t}", (0.40, 0.38), (0.36, 0.06), 0.04, 0.7, kind="foot",
                 side=s, sensor=True, friction=1.0),
            Part(f"arkauyluk{t}", (-0.38, 0.68), (-0.30, 0.40), 0.055, 2.0, side=s),
            Part(f"arkaayak{t}", (-0.30, 0.40), (-0.40, 0.06), 0.04, 0.8, kind="foot",
                 side=s, sensor=True, friction=1.0),
        ], [
            Joint(f"omuz{t}", "gövde", f"önkol{t}", (0.38, 0.68), -1.1, 1.1, 70),
            Joint(f"dirsek{t}", f"önkol{t}", f"önayak{t}", (0.40, 0.38), -1.6, 0.4, 50),
            Joint(f"kalça{t}", "gövde", f"arkauyluk{t}", (-0.38, 0.68), -1.1, 1.1, 80),
            Joint(f"diz{t}", f"arkauyluk{t}", f"arkaayak{t}", (-0.30, 0.40), -1.0, 1.0, 55),
        ])

    p, j = _leg_pair(legs)
    return Plan("dortayakli", "Dört Ayaklı", "Köpek benzeri. Dört ayak, çok seçenek.",
                [torso] + p, j, "gövde", (110, 180, 255), min_h=0.42)


# ─────────────────────────────── KANGURU ────────────────────────────────
def _kangaroo():
    torso = Part("gövde", (-0.05, 0.78), (0.25, 1.25), 0.15, 28, kind="torso", lethal=True,
                 extras=[((0.40, 1.47), 0.10, 3.0), ((0.36, 1.00), 0.045, 0.5)])
    tail = Part("kuyruk", (-0.10, 0.72), (-0.90, 0.14), 0.06, 4.0, kind="tail",
                sensor=True, friction=0.9)
    parts = [
        torso, tail,
        Part("uyluk", (0.0, 0.78), (0.25, 0.50), 0.085, 6.0),
        Part("baldır", (0.25, 0.50), (-0.05, 0.13), 0.055, 3.0),
        Part("ayak", (-0.08, 0.038), (0.36, 0.038), 0.035, 1.2, kind="foot",
             sensor=True, friction=1.0),
    ]
    joints = [
        Joint("kuyruk", "gövde", "kuyruk", (-0.08, 0.74), -0.5, 0.7, 130),
        Joint("kalça", "gövde", "uyluk", (0.0, 0.78), -1.0, 1.2, 320),
        Joint("diz", "uyluk", "baldır", (0.25, 0.50), -1.4, 1.0, 260),
        Joint("bilek", "baldır", "ayak", (-0.05, 0.09), -1.0, 1.0, 160),
    ]
    return Plan("kanguru", "Kanguru", "Tek güçlü bacak ve kuyruk. Zıplamaya meyilli.",
                parts, joints, "gövde", (255, 120, 170), min_h=0.62)


# ─────────────────────────────── TIRTIL ─────────────────────────────────
def _worm():
    n, L, y = 6, 0.25, 0.065
    x0 = -n * L / 2
    parts, joints = [], []
    for i in range(n):
        a = (x0 + i * L, y)
        b = (x0 + (i + 1) * L, y)
        extras = [((b[0] + 0.03, y + 0.02), 0.08, 0.2)] if i == n - 1 else []
        parts.append(Part(f"halka{i + 1}", a, b, 0.06, 0.6, kind="foot" if i in (0, n - 1) else "limb",
                          sensor=True, friction=0.9, extras=extras))
        if i:
            joints.append(Joint(f"eklem{i}", f"halka{i}", f"halka{i + 1}", a, -1.0, 1.0, 8, 5.0))
    return Plan("tirtil", "Tırtıl", "Altı halka, bacak yok. Sürünmeyi kendi bulmalı.",
                parts, joints, f"halka{n // 2}", (255, 225, 90))


PLANS = {p.key: p for p in (_biped(), _raptor(), _quadruped(), _kangaroo(), _worm())}
ORDER = ["insansi", "raptor", "dortayakli", "kanguru", "tirtil"]
