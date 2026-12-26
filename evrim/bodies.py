"""Gövde planları.

Bütün ölçüler SI birimindedir (metre, kilogram, N·m). Yaratık +x yönüne bakar,
y yukarıdır. Her uzuv bir kapsüldür (yarıçaplı doğru parçası); bu hem fizik
şekli hem de çizim şekli olduğu için ekranda gördüğün şey çarpışan şeyin
kendisidir.

Eklem açı sınırları "doğuş pozuna" göredir: çocuk.açı - ebeveyn.açı = 0 iken
yaratık aşağıda tanımlanan duruştadır. Pozitif açı saat yönünün tersidir; aşağı
sarkan bir bacak için pozitif dönüş ayağı öne (+x) götürür.

Dünya iki boyutludur: yalnız bükme ve germe vardır. Bacağı yana açma, gövdeyi
burma, bileği içe basma gibi hareketlerin burada karşılığı yoktur, eklenmediler.
"""
import math
from dataclasses import dataclass, field

import pymunk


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
    lane: str = ""            # spike akışında teması gösteren şerit; aynı adlılar bir şeridi paylaşır
    extras: list = field(default_factory=list)   # [(merkez, yarıçap, kütle)] ek daireler (kafa vb.)
    # Aşağıdakiler isteğe bağlıdır. gyr verilirse kütle merkezi ve eylemsizlik şekilden değil
    # buradan gelir ve kapsül konik olabilir (a ucunda r, b ucunda r2).
    r2: float = None          # b ucundaki yarıçap
    cm: tuple = None          # kütle merkezi
    gyr: float = 0.0          # jirasyon yarıçapı (m): eylemsizlik = mass · gyr²
    # Giysili çizim: tone parçanın rengi (ten | saç | üst | alt | ayakkabı); decor yalnız çizilen,
    # çarpışmayan konik kapsüllerdir: [(a, b, ra, rb, tone)]. Çarpışma sınırından en çok 1-2 cm taşar.
    tone: str = ""
    decor: list = field(default_factory=list)

    @property
    def rb(self):
        return self.r if self.r2 is None else self.r2

    @property
    def origin(self):
        """Fizik gövdesinin yerel sıfır noktası."""
        return self.cm if self.gyr else ((self.a[0] + self.b[0]) / 2, (self.a[1] + self.b[1]) / 2)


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
    torque_lo: float = None   # lo yönüne kas gücü; boşsa torque ile aynı (yalnız Plan.muscle)
    spring: float = 0.0       # N·m/rad, yalnız Plan.springs: doğuş pozuna çeken yay (torque = 0)
    damp: float = 0.0         # N·m·s/rad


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
    springs: list = field(default_factory=list)  # kassız, yaylı eklemler (boyun, ayak parmağı); beyin görmez
    muscle: bool = False      # True: tork yöne göre değişir ve kasılma hızıyla doğrusal azalır
    tight: float = 0.0        # eklem ayrılmasının alt adım başına kapatılan payı; 0: Chipmunk'ınki (0.1)
    solid: list = field(default_factory=list)    # [(parça, parça)] birbirinin içinden geçemeyenler
    poses: dict = field(default_factory=dict)    # ad -> Pose: başlangıç durumları

    @property
    def hinges(self):
        """Bütün menteşeler. joints beynin yönettiği kaslı eklemlerdir, springs kassız olanlar."""
        if not self.springs:
            return self.joints
        order = [p.name for p in self.parts]
        return sorted(self.joints + self.springs, key=lambda j: order.index(j.child))


@dataclass
class Pose:
    root: float               # kök parçanın açısı (rad)
    joints: dict              # eklem adı -> göreli açı (rad); yazılmayan 0
    height: float = 0.0       # en alçak noktanın yerden yüksekliği (m)


def rigid(part, lift):
    """Kütlesi, kütle merkezi ve eylemsizliği elle verilmiş konik kapsül: (gövde, [şekil])."""
    (cx, cy), thin = part.cm, min(part.r, part.rb)
    body = pymunk.Body(part.mass, part.mass * part.gyr ** 2)
    body.position = (cx, cy + lift)
    pts = []                  # ince uç yarıçapı kadar şişirilince konik kapsülü veren çokgen
    for (x, y), r in ((part.a, part.r), (part.b, part.rb)):
        n = 12 if r > thin else 1
        pts += [(x - cx + (r - thin) * math.cos(2 * math.pi * k / n),
                 y - cy + (r - thin) * math.sin(2 * math.pi * k / n)) for k in range(n)]
    if part.r == part.rb:
        return body, [pymunk.Segment(body, pts[0], pts[1], thin)]
    return body, [pymunk.Poly(body, pts, radius=thin)]


def place(plan, pose, lift=0.0):
    """Pozdaki her parçanın (x, y, açı) değeri. Kök parça x'te doğuş yerinde kalır; en alçak
    nokta y = lift + pose.height olur. Parçalar listede ebeveynden sonra gelmelidir."""
    by = {j.child: j for j in plan.hinges}
    parts = {p.name: p for p in plan.parts}
    out = {}

    def at(name, q):
        """Doğuş duruşundaki q noktasının pozdaki yeri."""
        (ox, oy), (x, y, t) = parts[name].origin, out[name]
        dx, dy, c, s = q[0] - ox, q[1] - oy, math.cos(t), math.sin(t)
        return x + c * dx - s * dy, y + s * dx + c * dy

    for p in plan.parts:
        if p.name not in by:
            out[p.name] = (*p.origin, pose.root)
            continue
        j = by[p.name]
        t = out[j.parent][2] + min(max(pose.joints.get(j.name, 0.0), j.lo), j.hi)
        px, py = at(j.parent, j.at)
        dx, dy, c, s = p.origin[0] - j.at[0], p.origin[1] - j.at[1], math.cos(t), math.sin(t)
        out[p.name] = (px + c * dx - s * dy, py + s * dx + c * dy, t)
    low = min(at(p.name, q)[1] - r for p in plan.parts
              for q, r in [(p.a, p.r), (p.b, p.rb)] + [(e[0], e[1]) for e in p.extras])
    return [(x, y - low + lift + pose.height, t) for x, y, t in out.values()]


def _leg_pair(make):
    """make(side) -> (parts, joints); uzak ve yakın bacağı üretir."""
    parts, joints = [], []
    for side in ("far", "near"):
        p, j = make(side)
        parts += p
        joints += j
    return parts, joints


# ─────────────────────────────── İNSANSI ────────────────────────────────
# Bütün insan ölçüleri bu bölümdedir. 1.75 m, 73 kg yetişkin erkek.
# Değerler aşağıdaki eserlerde yayımlanan tipik insan değerlerine uyar, ancak yayınlarla tek
# tek karşılaştırılmadı.
#
# Uzunluklar  Winter, "Biomechanics and Motor Control of Human Movement" (Drillis ve Contini
#             oranları × boy): ayak bileği 0.039, diz 0.285, kalça 0.530, omuz 0.818, dirsek
#             0.630, el bileği 0.485, ayak boyu 0.152. Omuz ekseni omuz ucundan 2 cm aşağıdadır.
# Kütleler    de Leva 1996 (J. Biomech. 29:1223), erkek: vücut ağırlığının oranı, kütle
#             merkezinin üst uçtan yeri, enine eksene göre jirasyon yarıçapı.
# Açılar      AAOS / Norkin ve White gonyometri değerleri, derece.
# Torklar     Genç erkeklerde yayımlanmış izometrik/izokinetik tepe değerlerinin yuvarlağı;
#             kişiden kişiye ±%30 oynar. Eklem listesinin çıkış noktası cleoanka/echospike
#             (MIT) docs/body.js human(); oranlar ve değerler için yukarıdaki eserler esas alındı.
#
# EMİN OLUNMAYANLAR: boyun ve parmak yayı (canlıda kasla değişir), kasılmasız en yüksek hızlar
# (izokinetik eğrinin doğrusal uzatması), bel açısı (bel ve sırt omurları tek menteşede toplandı).
BOY, KUTLE = 1.75, 73.0

# parça: (kütle oranı, kütle merkezi üst uçtan oran, jirasyon / parça boyu)
_INSAN_KUTLE = {
    "baş": (0.0694, None, None),          # yeri aşağıda: tepe ile C7 arasında 0.50
    "gövde": (0.3229, None, None),        # üst + orta gövde birleşik
    "leğen": (0.1117, None, None),
    "üstkol": (0.0271, 0.577, 0.269),
    "önkol": (0.0223, None, None),        # önkol 0.0162 + el 0.0061, el gevşek ve bileğe sabit
    "uyluk": (0.1416, 0.410, 0.329),
    "baldır": (0.0433, 0.446, 0.249),
    "ayak": (0.0102, None, None),         # ayak 0.0137; dörtte biri parmaklar ve ayak topu
    "parmak": (0.0035, None, None),
}

# eklem: (anatomik en az°, en çok°, + yön, tork +, tork -, kasılmasız hız rad/s)
# "+" sütunu anatomik açıyı artıran kasların torkudur (bükme; bel ve boyunda da öne bükme).
_INSAN_EKLEM = {
    "bel":    (-28, 70, -1, 190, 300, 10),      # karın 190, sırt 300
    "omuz":   (-60, 175, 1, 80, 100, 14),       # kolu öne-yukarı kaldırma 80
    "dirsek": (0, 145, 1, 75, 60, 15),
    "kalça":  (-25, 120, 1, 150, 260, 14),      # öne çekme 150, kalça kasları 260
    "diz":    (0, 145, -1, 130, 240, 15),       # arka bacak 130, ön bacak 240
    "bilek":  (-50, 35, 1, 45, 180, 14),        # ayak ucunu kaldırma 45, baldır 180
}
# yaylı eklem: (en az°, en çok°, + yön, yay N·m/rad, sönüm N·m·s/rad)
_INSAN_YAY = {
    "boyun":  (-50, 50, -1, 60, 3.0),           # başı taşıyan kas gerginliği
    "parmak": (-20, 65, 1, 30, 1.0),            # yürüyüşte itiş için yaylanan ayak topu
}


def _egim(a, b):
    """a'dan b'ye giden, aşağı sarkan uzvun düşeyle açısı; öne doğru artı."""
    return math.atan2(b[0] - a[0], a[1] - b[1])


def _human():
    kalca, diz, bilek = (0.0, 0.93), (0.025, 0.50), (-0.02, 0.07)
    omuz, dirsek = (0.0, 1.41), (-0.02, 1.10)
    e = math.radians(14)                                    # önkol dururken biraz öne sarkar
    el = (dirsek[0] + 0.345 * math.sin(e), dirsek[1] - 0.345 * math.cos(e))
    top = (0.108, 0.025)
    # doğuş duruşunun anatomik açıları: eklem sınırları bunlara göre kaydırılır
    rest = {"kalça": _egim(kalca, diz), "diz": _egim(kalca, diz) - _egim(diz, bilek),
            "bilek": -_egim(diz, bilek), "omuz": _egim(omuz, dirsek),
            "dirsek": e - _egim(omuz, dirsek)}

    def rel(name, deg):
        """Anatomik açı (derece) -> doğuş duruşuna göre açı (rad)."""
        sign = (_INSAN_EKLEM.get(name) or _INSAN_YAY[name])[2]
        return sign * (math.radians(deg) - rest.get(name, 0.0))

    def joint(name, parent, child, at, t=""):
        if name in _INSAN_YAY:
            a, b, _, k, d = _INSAN_YAY[name]
            lo, hi = sorted((rel(name, a), rel(name, b)))
            return Joint(name + t, parent, child, at, lo, hi, 0.0, spring=k, damp=d)
        a, b, sign, up, down, speed = _INSAN_EKLEM[name]
        lo, hi = sorted((rel(name, a), rel(name, b)))
        pos, neg = (up, down) if sign > 0 else (down, up)
        return Joint(name + t, parent, child, at, lo, hi, pos, speed, torque_lo=neg)

    def part(name, a, b, r, r2, t="", cm=None, gyr=None, **kw):
        m, frac, k = _INSAN_KUTLE[name]
        cm = cm or tuple(p + frac * (q - p) for p, q in zip(a, b))
        return Part(name + t, a, b, r, m * KUTLE, r2=r2, cm=cm, gyr=gyr or k * math.dist(a, b), **kw)

    trunk = [
        part("leğen", (-0.012, 0.955), (0.0, 1.05), 0.110, 0.098, cm=(-0.005, 0.982), gyr=0.080,
             kind="torso", sensor=True, lethal=True, friction=0.7, lane="gövde", tone="alt",
             decor=[((-0.030, 0.935), (-0.022, 1.00), 0.090, 0.085, "alt")]),
        part("gövde", (0.0, 1.15), (0.0, 1.355), 0.097, 0.118, cm=(0.0, 1.300), gyr=0.129,
             kind="torso", sensor=True, lethal=True, friction=0.7, lane="gövde", tone="üst"),
        part("baş", (0.005, 1.655), (0.036, 1.578), 0.095, 0.058, cm=(0.012, 1.628), gyr=0.077,
             kind="head", lethal=True, friction=0.7, tone="ten",
             decor=[((-0.006, 1.46), (0.002, 1.57), 0.057, 0.050, "ten"),            # boyun
                    ((0.088, 1.640), (0.104, 1.612), 0.010, 0.014, "ten"),           # burun
                    ((-0.034, 1.628), (-0.022, 1.674), 0.060, 0.070, "saç"),
                    ((-0.022, 1.674), (0.000, 1.698), 0.070, 0.056, "saç"),
                    ((0.000, 1.698), (0.044, 1.710), 0.056, 0.038, "saç")]),
    ]
    tj = [joint("bel", "leğen", "gövde", (0.0, 1.07)), joint("boyun", "gövde", "baş", (0.0, 1.50))]

    def limbs(s):
        t = "Y" if s == "near" else "U"
        return ([
            part("uyluk", kalca, diz, 0.080, 0.056, t, side=s, friction=0.7, tone="ten",
                 decor=[(kalca, (0.016, 0.655), 0.083, 0.071, "alt")]),
            part("baldır", diz, bilek, 0.054, 0.038, t, side=s, sensor=True, friction=0.7, lane="dizler", tone="ten",
                 decor=[((0.012, 0.440), (-0.006, 0.345), 0.053, 0.050, "ten"),         # baldır kası
                        ((-0.006, 0.345), (-0.014, 0.200), 0.050, 0.037, "ten")]),
            part("ayak", (-0.060, 0.034), (0.092, 0.025), 0.034, 0.025, t, cm=(0.012, 0.035), gyr=0.060,
                 kind="foot", side=s, sensor=True, friction=1.0, lane=f"ayak{t}", tone="ayakkabı",
                 decor=[((-0.024, 0.066), (0.080, 0.034), 0.039, 0.026, "ayakkabı")]),
            part("parmak", top, (0.164, 0.016), 0.022, 0.016, t, cm=(0.132, 0.022), gyr=0.040,
                 kind="foot", side=s, sensor=True, friction=1.0, lane=f"ayak{t}", tone="ayakkabı"),
            part("üstkol", omuz, dirsek, 0.052, 0.041, t, kind="arm", side=s, tone="ten",
                 decor=[(omuz, (-0.011, 1.245), 0.058, 0.055, "üst")]),
            part("önkol", dirsek, el, 0.041, 0.030, t, cm=(0.022, 0.930), gyr=0.105, kind="arm", side=s,
                 sensor=True, lethal=True, friction=0.9, lane="eller", tone="ten",
                 decor=[((el[0] - 0.012, el[1] + 0.045), (el[0] + 0.004, el[1] - 0.006), 0.031, 0.033, "ten")]),
        ], [
            joint("kalça", "leğen", f"uyluk{t}", kalca, t),
            joint("diz", f"uyluk{t}", f"baldır{t}", diz, t),
            joint("bilek", f"baldır{t}", f"ayak{t}", bilek, t),
            joint("parmak", f"ayak{t}", f"parmak{t}", top, t),
            joint("omuz", "gövde", f"üstkol{t}", omuz, t),
            joint("dirsek", f"üstkol{t}", f"önkol{t}", dirsek, t),
        ])

    def pose(root, height=0.0, **deg):
        """Anatomik dereceyle poz; yan harfi olmayan ad iki yana birden uygulanır."""
        names = [n for n in _INSAN_EKLEM] + list(_INSAN_YAY)
        q = {}
        for k, v in deg.items():
            base = k if k in names else k[:-1]
            for n in ((k,) if k not in names or k in ("bel", "boyun") else (k + "U", k + "Y")):
                q[n] = rel(base, v)
        return Pose(math.radians(root), q, height)

    p, j = _leg_pair(limbs)
    return Plan("insansi", "İnsansı", "Omurgası, kolları ve ayak parmaklarıyla insan. Denge en zoru.",
                trunk + p, [k for k in tj + j if k.torque], "leğen", (255, 170, 90), min_h=0.62, muscle=True, tight=0.3,
                springs=[k for k in tj + j if not k.torque],
                solid=[("gövde", "uylukU"), ("gövde", "uylukY")],
                poses={
                    # Eklemler bu açılarda tutulursa takla dışındakiler yerçekiminde yerinde kalır.
                    # sandalye: üst yüzü 0.44 m olan, ön kenarı x = 0.12'de biten bir kutu ister.
                    "ayakta": Pose(0.0, {}),
                    "çömelme": pose(-20, bel=30, kalça=114, diz=128, bilek=34, omuz=80, dirsek=15),
                    "oturma": pose(2, bel=10, kalça=90, diz=6, bilek=-5, omuz=35, dirsek=20),       # bacaklar uzatılmış
                    "sandalye": pose(0, bel=0, kalça=90, diz=90, bilek=0, omuz=20, dirsek=45),
                    "sırtüstü": pose(90, bel=0, kalça=0, diz=4, bilek=-25, omuz=0, dirsek=8),
                    "yüzüstü": pose(-90, bel=0, kalça=0, diz=4, bilek=-45, omuz=170, dirsek=10),
                    "takla": pose(0, 0.6, bel=50, boyun=35, kalça=112, diz=140, bilek=-10, omuz=50, dirsek=70),
                    "kollarhavada": pose(0, bel=-5, kalça=3, diz=9, bilek=6, omuz=172, dirsek=5),
                })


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


PLANS = {p.key: p for p in (_human(), _raptor(), _quadruped(), _kangaroo(), _worm())}
ORDER = ["insansi", "raptor", "dortayakli", "kanguru", "tirtil"]
