"""Fizik dünyası: bir popülasyonu aynı arazide, birbirine çarpmadan simüle eder.

Kontrol döngüsü 60 Hz, fizik 180 Hz (kontrol adımı başına 3 alt adım).
Her eklemde bir PD-benzeri servo var: beyin hedef açıyı söyler, motor bu açıya
kas gücü (tork) sınırı içinde ve en yüksek eklem hızını aşmadan gitmeye çalışır.

Neyin ödüllendirildiği ve neyin düşme sayıldığı Task'tadır; insansının yürüyüşü Walk'tur.
"""
import math

import numpy as np
import pymunk

from .bodies import place, rigid
from .brain import Brains, Layout

CTRL_DT = 1.0 / 60.0
SUBSTEPS = 3
EPISODE = 15.0          # saniye
KP = 14.0               # servo kazancı (1/s)
GRAVITY = -9.81
# Atımın bedeli: yaşanan tiklerdeki ortalama atım sıklığının Hz'i başına metre. Düşünce geçen
# sessiz süre ortalamaya girmez; yine de sonradan coşan bir beyin erken düşerse daha az öder.
SPIKE_PRICE = 0.01

GROUND, FOOT, LETHAL, LIMB = 1, 2, 3, 4


class Task:
    """Bir becerinin kuralları: ne ödüllendirilir, ne düşme sayılır, evrim nasıl kolaylaştırılır.

    Bu temel sınıf insansı dışındaki gövdelerin kuralıdır: puan = mesafe - atım bedeli. Yeni beceri
    bundan türer, TASKS'a yazılır ve Population(brain_layout(plan, görev)) ile evrimleşir. Görev
    nesnesi durum tutmaz, sayaçlarını w.tally'ye koyar. Yaratıklar arası toplama ya da numpy
    trigonometrisi yoktur: sonuç yaratığın hangi toplu işte koştuğuna bağlı olmamalı.
    """
    lethal = None             # zemine değmesi düşme sayılan parçalar; None: planınki
    min_h = None              # gövdenin en az yüksekliği (m); None: planınki
    pose = None               # başlangıç pozu; None: doğuş duruşu
    lag = 0.0                 # kasın komuta uyma gecikmesi, zaman sabiti (s)
    by_score = False          # şampiyon: True en yüksek puanlı, False en uzağa giden
    support = 0.0             # ilk neslin dış desteği, 0..1 (Population.support oradan sürer)
    islands, merge = 1, 0     # merge. nesle dek birbirine karışmayan parça sayısı
    memory = 0.0              # seçimde ebeveynden devralınan puanın payı; kalanı bu neslin puanı
    # Evrimin huyu, (desteksiz, tam destekli); arası desteğe göre doğrusal:
    tournament = 3, 3         # ebeveyn turnuvasına giren sayısı: büyüdükçe yalnız en iyiler çoğalır
    elite = 3, 3              # değişmeden geçen birey sayısı
    cross = 0.75, 0.75        # çaprazlama olasılığı
    mutation = 1.0, 1.0       # Layout.mutate'in değiştirdiği genlerin ne kadarı kalır

    def next_support(self, level, score):
        """Bir sonraki neslin desteği; level bu neslinki, score yaratıkların puanları."""
        return 0.0

    def start(self, w):
        """Dünya kurulunca bir kez."""

    def before(self, w):
        """Her adımdan önce: dış kuvvetler."""

    def after(self, w):
        """Her adımın fiziğinden sonra, düşenler ayrılmadan: sayaçlar. Düşenlerin (P,) maskesini ya da
        None döner."""

    def price(self, w):
        """Mesafeden düşülen metre: (P,). Seçim mesafe - bedel, yani puan ile yapılır."""
        return SPIKE_PRICE * w.brains.rate_hz


class Walk(Task):
    """İnsan gibi yürümek. Hareket verilmez, örnek yürüyüş ya da zamanlama yoktur; yalnız şunlar istenir:

    kazanç  Adımla ve dik gidilen metre + ayakta geçen saniye başına ALIVE metre.
            * Yol adım adım sayılır: geride kalan ayak ötekini geçip önde yere basınca, önceki
              adımdan beri gidilen yol yazılır. Tam sayılması için bilek geçerken ötekinden LIFT m
              yüksekte olmalı ve STRIDE m öne basmalıdır; azı oranla sayılır. İki bacak aynı
              noktadan asılı olduğundan bilek ancak bacak kısalınca, yani diz bükülünce yükselir:
              sürüyerek, düz bacakla ya da hep aynı bacak önde gidilen yol sayılmaz.
            * Adımsız gidilen yolun da BASE kadarı sayılır: ilk nesillere yön verir.
            * Gövde ya da leğen düşeyden LEAN[0]°'den fazla saptıkça yol azalır, LEAN[1]°'de sıfırdır.
            * PACE m/s'den hızlı kısım sayılmaz: istenen yürümektir.
    masraf  COST'taki bedeller. Puan = kazanç² / (kazanç + masraf): masraf kazanca oranla sayılır,
            erken düşmek hiçbir zaman kârlı olmaz.
    düşme   Yere değmenin yanında MAX_LEAN°'den fazla eğilmek ve min_h'nin altına çökmek.
    itme    Her nesilde herkese aynı anlarda gelen PUSHES küçük itme (±PUSH m/s): yalnız kıl payı
            ayakta kalan yürüyüşler ayıklanır. İtmeler nesil numarasından türer, tekrar aynıdır.
    destek  Leğeni dik tutmaya çalışan bir yay (HOLD). Ayakta durabilenler değil yürüyenler çoğalınca
            azalır: FADE[0] yaratığın puanı GOOD'u geçen her nesilde FADE[1] kadar. Geri gelmez.
            Destek azaldıkça seçim sertleşir, çaprazlama ve mutasyon seyrekleşir: önce yürüyüş
            aranır, sonra dengesi incelir. Desteksiz ilk nesillerde yürüyebilen azdır ve denge
            kırılgandır; aynı huyla sürse çocukların çoğu düşer, bulunan yürüyüş yiterdi. Seçim
            soyun geçmişine de bakar (memory): herkesin düştüğü bir nesil iyi soyları silmez.
    """
    by_score = True
    min_h = 0.70
    lag = 0.07
    support = 1.0
    islands, merge = 4, 60
    memory = 0.3
    tournament, elite = (7, 3), (8, 3)
    cross, mutation = (0.2, 0.75), (0.1, 0.5)
    ALIVE, BASE = 0.1, 0.1
    LIFT, STRIDE = 0.10, 0.3
    LEAN = (10.0, 45.0)
    MAX_LEAN = 60.0
    PACE = 1.6
    COST = {"kas": 0.3,                     # bütün eklemlerin ortalama zorlanması × saniye
            "kol": 0.3,                     # omuz ve dirseklerin toplam zorlanması × saniye: kollar sarksın
            "sınır": 0.5}                   # eklemin son 0.1 radyanında geçen açı × saniye: bağa yaslanma
    PUSH, PUSHES = 0.1, 4
    HOLD = (400.0, 40.0)                    # N·m/rad ve N·m·s/rad
    GOOD, FADE = 3.0, (10, 0.04)

    def next_support(self, level, score):
        many, step = self.FADE
        return round(max(0.0, level - step), 4) if np.sum(score >= self.GOOD) >= many else level

    def start(self, w):
        names, P = [p.name for p in w.plan.parts], w.P
        rng = np.random.default_rng(w.terrain.seed)
        when = np.sort(rng.uniform(1.5, EPISODE - 1.0, self.PUSHES))
        w.pushes = list(zip(when, rng.uniform(-self.PUSH, self.PUSH, self.PUSHES)))
        w.chest = names.index("gövde")
        w.ankles = []                       # (parça, yerel nokta): baldırların alt ucu
        for n in (names.index("baldırU"), names.index("baldırY")):
            p = w.plan.parts[n]
            w.ankles.append((n, (p.b[0] - p.origin[0], p.b[1] - p.origin[1])))
        w.touch = [[w.sensor_parts.index(names.index(k + t)) for k in ("ayak", "parmak")] for t in "UY"]
        w.arms = [i for i, j in enumerate(w.plan.joints) if j.name[:-1] in ("omuz", "dirsek")]
        w.last_x_pos = w.start_x.copy()
        w.front = np.zeros(P)               # öndeki ayak: +1 uzak, -1 yakın, 0 henüz belli değil
        w.passing = np.zeros(P)             # öndeki ayak ötekini geçerken ne kadar yüksekti (m); NaN: adımı sayıldı
        w.since = np.zeros(P)               # sayılan son adımdan beri dik gidilen yol
        w.tally = {k: np.zeros(P) for k in ("yol", "süre", "adım", *self.COST)}
        w.lean = np.zeros((P, 2))           # leğen ve gövdenin düşeyle açısı (derece)

    def before(self, w):
        s = w.support
        live = np.flatnonzero(w.alive)
        if s > 0:
            for c in live:                  # Chipmunk torku ilk alt adımdan sonra siler: SUBSTEPS katı
                b = w.torso[c]
                pull = s * (self.HOLD[0] * b.angle + self.HOLD[1] * b.angular_velocity)
                b.torque -= SUBSTEPS * pull
        while w.pushes and w.t >= w.pushes[0][0]:
            dv = w.pushes.pop(0)[1]
            for c in live:
                for b in w.bodies[c]:
                    b.velocity = (b.velocity.x + dv, b.velocity.y)

    def after(self, w):
        live, T, P = w.alive, w.tally, w.P
        w.lean = np.array([(b[0].angle, b[w.chest].angle) for b in w.bodies]) * (180.0 / math.pi)
        lean = np.abs(w.lean).max(axis=1)
        share = 1.0 - np.clip((lean - self.LEAN[0]) / (self.LEAN[1] - self.LEAN[0]), 0, 1)
        x = w.track_x()
        dx, w.last_x_pos = np.minimum(np.nan_to_num(x - w.last_x_pos), self.PACE * CTRL_DT), x
        T["yol"] += live * np.where(dx > 0, self.BASE * dx * share, dx)
        T["süre"] += live * CTRL_DT
        w.since += live * np.where(dx > 0, dx * share, 0.0)
        self.steps(w)

        load = np.clip(w.effort, 0, 2)      # sütun sütun toplanır: sonuç P'ye bağlı olmasın
        stop = np.clip(np.maximum(w.last_rel - w.hi, w.lo - w.last_rel) + 0.1, 0, 0.2)
        T["kas"] += live * sum(load[:, k] for k in range(w.nj)) / w.nj * CTRL_DT
        T["kol"] += live * sum(load[:, k] for k in w.arms) * CTRL_DT
        T["sınır"] += live * sum(stop[:, k] for k in range(w.nj)) * CTRL_DT
        return lean > self.MAX_LEAN

    def steps(self, w):
        """Biten adımlar: geçiş yüksekliği ve öne basma payıyla, adımdan beri gidilen yolu yazar."""
        gap, up = np.zeros(w.P), np.zeros(w.P)  # uzak bilek yakındakinden ne kadar önde, ne kadar yüksek (m)
        for c in np.flatnonzero(w.alive):
            far, near = (w.bodies[c][n].local_to_world(q) for n, q in w.ankles)
            gap[c], up[c] = far.x - near.x, far.y - near.y
        front = np.where(gap > 0, 1.0, -1.0)
        first, passed = w.front == 0, front != w.front
        w.passing = np.where(passed, np.where(first, 0.0, up * front), w.passing)
        w.front = front
        now = [(w.contacts[:, k] > 0).any(axis=1) for k in w.touch]
        done = w.alive & np.where(front > 0, *now) & ~np.isnan(w.passing)
        full = np.clip(np.nan_to_num(w.passing) / self.LIFT, 0, 1) * np.clip(np.abs(gap) / self.STRIDE, 0, 1)
        w.tally["yol"] += np.where(done, (1.0 - self.BASE) * full * w.since, 0.0)
        w.tally["adım"] += done
        w.since[done], w.passing[done] = 0.0, np.nan

    def price(self, w):
        T = w.tally
        gain = T["yol"] + self.ALIVE * T["süre"]
        cost = sum(self.COST[k] * T[k] for k in self.COST)
        score = np.where(gain > 0, gain * gain / np.maximum(gain + cost, 1e-9), gain)
        return w.dist - score + SPIKE_PRICE * w.brains.rate_hz


TASKS = {"mesafe": Task(), "yürüyüş": Walk()}
PLAN_TASK = {"insansi": "yürüyüş"}          # yazılmayan gövdenin görevi "mesafe"dir


def task_of(plan, task=None):
    """Görev nesnesi: verilen ad ya da nesne; None gövdenin kendi görevi."""
    if task is None:
        task = PLAN_TASK.get(plan.key, "mesafe")
    return TASKS[task] if isinstance(task, str) else task


def _twins(names):
    """Uzak (…U) ve yakın (…Y) taraftaki eşlerin dizini; orta hattaki parça kendi eşidir."""
    other = {"U": "Y", "Y": "U"}
    return [names.index(n[:-1] + other[n[-1]]) if n[-1] in other and n[:-1] + other[n[-1]] in names else i
            for i, n in enumerate(names)]


def brain_layout(plan, task=None):
    """Beynin düzeni. Gövde ve görev de üstündedir: Population şampiyonu göreve göre seçer, kural
    kimliği (rules.rules_id) ikisinden hesaplanır."""
    nj = len(plan.joints)
    tj = _twins([j.name for j in plan.joints])
    ts = _twins([p.name for p in plan.parts if p.sensor])
    # girdi sırası: açı+ açı- hız+ hız- gövde temas
    twin = [k * nj + t for k in range(4) for t in tj]
    twin += [4 * nj + k for k in range(10)] + [4 * nj + 10 + t for t in ts]
    L = Layout(len(twin), nj, twin, tj)
    L.plan, L.task, L.rules = plan, task_of(plan, task), None
    return L


def input_groups(plan):
    """Beyin görselleştirmesi için girdi grupları: (etiket, adet).

    Temas dışındaki her algının iki nöronu vardır: biri artı, biri eksi yön için."""
    nj = len(plan.joints)
    return [("eklem açısı", 2 * nj), ("eklem hızı", 2 * nj), ("gövde", 10),
            ("temas", sum(p.sensor for p in plan.parts))]


class Terrain:
    def __init__(self, rough=False, seed=0, blocks=()):
        self.rough, self.seed = rough, seed
        self.blocks = blocks          # [(x0, x1, üst y)]: üstüne oturulabilen sabit kutular
        if not rough:
            self.xs = np.array([-30.0, 2000.0])
            self.ys = np.zeros(2)
            return
        rng = np.random.default_rng(seed)
        xs = np.arange(-30.0, 220.0, 0.5)
        ys = np.zeros_like(xs)
        for _ in range(4):
            wl = rng.uniform(1.5, 9.0)
            ys += rng.uniform(0.02, 0.07) * np.sin(2 * np.pi * xs / wl + rng.uniform(0, 6.28))
        ys += np.convolve(rng.normal(0, 0.02, xs.size), np.ones(3) / 3, mode="same")
        ramp = np.clip((xs - 3.0) / 8.0, 0.0, 1.0)
        ys = ys * ramp
        ys[-8:] *= np.linspace(1, 0, 8)
        self.xs = np.append(xs, 2000.0)
        self.ys = np.append(ys, 0.0)

    def y(self, x):
        return np.interp(x, self.xs, self.ys)


class World:
    def __init__(self, plan, genomes, terrain=None, events=False, lethal=None, min_h=None, pose=None,
                 task=None, support=0.0):
        """lethal: zemine değmesi "düştü" sayılan parça adları, min_h: gövdenin en az yüksekliği;
        None planınkidir, lethal=() ve min_h=0 hiçbir duruşu düşme saymaz. pose: plan.poses'tan bir
        ad ya da bodies.Pose; None doğuş duruşu.

        task: Task ya da TASKS'taki adı. None ise gövdenin kendi görevidir; ama lethal, min_h ya da
        pose elle verildiyse temel Task'tır (kendi kurallarını koyan sınama yürüyüşle ölçülmez).
        support: görevin dış desteğinin payı, 0..1."""
        if task is None and not (lethal is None and min_h is None and pose is None):
            task = "mesafe"
        self.task, self.support = task_of(plan, task), support
        task = self.task
        lethal = task.lethal if lethal is None else lethal
        if lethal is None:
            lethal = [p.name for p in plan.parts if p.lethal]
        min_h = task.min_h if min_h is None else min_h
        self.min_h = plan.min_h if min_h is None else min_h
        pose = task.pose if pose is None else pose
        self.plan = plan
        self.terrain = terrain or Terrain()
        self.layout = brain_layout(plan, task)
        self.brains = Brains(self.layout, np.atleast_2d(genomes))
        self.P = P = self.brains.P
        self.t = 0.0
        self.events = [] if events else None

        names = [p.name for p in plan.parts]
        self.nb, self.nj = len(names), len(plan.joints)
        self.sensor_parts = [i for i, p in enumerate(plan.parts) if p.sensor]
        self.ns = len(self.sensor_parts)
        self.jp = np.array([names.index(j.parent) for j in plan.joints])
        self.jc = np.array([names.index(j.child) for j in plan.joints])
        self.lo = np.array([j.lo for j in plan.joints])
        self.hi = np.array([j.hi for j in plan.joints])
        self.reach = np.maximum(np.abs(self.lo), np.abs(self.hi))
        self.speed = np.array([j.speed for j in plan.joints])
        self.torque = np.array([j.torque for j in plan.joints])
        self.torque_lo = np.array([j.torque if j.torque_lo is None else j.torque_lo for j in plan.joints])
        self.track = names.index(plan.track)

        lift = 0.01 - min(min(p.a[1] - p.r, p.b[1] - p.rb) for p in plan.parts)
        self.bodies = []        # [creature][part]
        self.shapes = []        # [creature][part] -> [shapes]
        self.motors = []        # [creature][joint]
        self.cons = []          # [creature] -> tüm kısıtlar
        self.contacts = np.zeros((P, max(self.ns, 1)), dtype=np.int32)
        self.alive = np.ones(P, dtype=bool)
        self._pending = set()
        self.spaces = []
        own = pymunk.ShapeFilter(group=1)     # aynı yaratığın uzuvları birbirinden geçer
        # plan.solid varsa yalnız orada yazılı çiftler çarpışır: parça i -> bit i+1, bit 0 zemin
        solid = [pymunk.ShapeFilter(categories=2 << i, mask=1 | sum(
            2 << names.index(b if a == n else a) for a, b in plan.solid if n in (a, b)))
            for i, n in enumerate(names)]
        pts = list(zip(self.terrain.xs, self.terrain.ys))

        # Her yaratık kendi uzayında: birbirlerine çarpmazlar ve geniş-faz
        # çarpışma testi yaratık sayısıyla karesel büyümez.
        for c in range(P):
            sp = pymunk.Space()
            sp.gravity = (0, GRAVITY)
            sp.iterations = 20
            for p0, p1 in zip(pts, pts[1:]):
                g = pymunk.Segment(sp.static_body, p0, p1, 0.02)
                g.friction, g.collision_type = 1.0, GROUND
                sp.add(g)
            for x0, x1, top in self.terrain.blocks:
                g = pymunk.Poly(sp.static_body, [(x0, -0.5), (x1, -0.5), (x1, top), (x0, top)])
                g.friction, g.collision_type = 1.0, GROUND
                sp.add(g)
            sp.on_collision(FOOT, GROUND, begin=self._foot_on, separate=self._foot_off)
            sp.on_collision(LETHAL, GROUND, begin=self._lethal)
            self.spaces.append(sp)
            bl, shl = [], []
            for i, part in enumerate(plan.parts):
                ax, ay = part.a[0], part.a[1] + lift
                bx, by = part.b[0], part.b[1] + lift
                mx, my = (ax + bx) / 2, (ay + by) / 2
                body = pymunk.Body()
                body.position = (mx, my)
                seg = pymunk.Segment(body, (ax - mx, ay - my), (bx - mx, by - my), part.r)
                seg.mass = part.mass
                group = [seg]
                for (ex, ey), er, em in part.extras:
                    circ = pymunk.Circle(body, er, (ex - mx, ey + lift - my))
                    circ.mass = em
                    group.append(circ)
                if part.gyr:
                    body, group = rigid(part, lift)
                ctype = LETHAL if part.name in lethal else (FOOT if part.sensor else LIMB)
                for s in group:
                    s.friction, s.collision_type, s.filter = part.friction, ctype, own
                    if plan.solid:
                        s.filter = solid[i]
                    s.elasticity = 0.0
                    s.owner = (c, self.sensor_parts.index(i) if part.sensor else -1)
                sp.add(body, *group)
                bl.append(body)
                shl.append(group)
            ml, cl = [], []
            for j in plan.hinges:
                pa, ch = bl[names.index(j.parent)], bl[names.index(j.child)]
                at = (j.at[0], j.at[1] + lift)
                piv = pymunk.PivotJoint(pa, ch, at)
                lim = pymunk.RotaryLimitJoint(pa, ch, j.lo, j.hi)
                if plan.tight:
                    piv.error_bias = lim.error_bias = (1.0 - plan.tight) ** 60
                if j.torque <= 0:             # kassız eklem: doğuş pozuna çeken yay
                    mot = pymunk.DampedRotarySpring(pa, ch, 0.0, j.spring, j.damp)
                    for k in (piv, lim, mot):
                        k.collide_bodies = False
                    sp.add(piv, lim, mot)
                    cl += [piv, lim, mot]
                    continue
                mot = pymunk.SimpleMotor(pa, ch, 0.0)
                mot.max_force = j.torque
                for k in (piv, lim, mot):
                    k.collide_bodies = False
                sp.add(piv, lim, mot)
                ml.append(mot)
                cl += [piv, lim, mot]
            self.bodies.append(bl)
            self.shapes.append(shl)
            self.motors.append(ml)
            self.cons.append(cl)

        self.lift = lift
        # çizim için: eklemin ebeveyn gövdesine göre yerel konumu
        b0 = self.bodies[0]
        self.joint_local = []
        for j in plan.joints:
            pi = names.index(j.parent)
            px, py = b0[pi].position
            self.joint_local.append((pi, (j.at[0] - px, j.at[1] + lift - py)))
        self.flat_bodies = [b for bl in self.bodies for b in bl]
        self.flat_motors = [m for ml in self.motors for m in ml]
        self.torso = [bl[0] for bl in self.bodies]
        self.tracked = [bl[self.track] for bl in self.bodies]
        self.h0 = self.torso[0].position.y    # poz ne olursa olsun ayaktaki yükseklik
        if pose is not None:
            spots = place(plan, plan.poses[pose] if isinstance(pose, str) else pose, 0.02)     # zemin çizgisi 2 cm kalın
            for sp, bl in zip(self.spaces, self.bodies):
                for b, (x, y, t) in zip(bl, spots):
                    b.position, b.angle = (x, y), t
                    sp.reindex_shapes_for_body(b)
        self.start_x = np.array([b.position.x for b in self.tracked])
        self.dist = np.zeros(P)
        self.died_at = np.full(P, np.nan)
        self.effort = np.zeros((P, self.nj))
        self.tally = {}               # görevin sayaçları
        self.pull = np.zeros((P, self.nj))
        self.follow = 1.0 - math.exp(-CTRL_DT / task.lag) if task.lag else 1.0
        task.start(self)

    # ── çarpışma geri çağrıları ──
    @staticmethod
    def _body_shape(arb):
        a, b = arb.shapes
        return b if a.collision_type == GROUND else a

    def _foot_on(self, arb, space, data):
        s = self._body_shape(arb)
        c, k = s.owner
        self.contacts[c, k] += 1
        if self.events is not None and self.alive[c]:
            v = s.body.velocity
            spd = abs(v.y) + 0.3 * abs(v.x)
            if spd > 0.35:
                pts = arb.contact_point_set.points
                p = pts[0].point_b if pts else s.body.position
                self.events.append((c, p.x, p.y, spd))

    def _foot_off(self, arb, space, data):
        c, k = self._body_shape(arb).owner
        self.contacts[c, k] = max(0, self.contacts[c, k] - 1)

    def _lethal(self, arb, space, data):
        c, k = self._body_shape(arb).owner
        if self.alive[c]:
            self._pending.add(c)
            if k >= 0:                    # beyin bunu duymaz (yaratık bu adımda düşer), ekrandaki şerit gösterir
                self.contacts[c, k] += 1

    # ── durum ──
    @property
    def done(self):
        return self.t >= EPISODE - 1e-9 or not self.alive.any()

    def track_x(self):
        return np.array([b.position.x for b in self.tracked])

    def kill(self, c):
        if not self.alive[c]:
            return
        self.alive[c] = False
        self.died_at[c] = self.t
        self.spaces[c] = None      # uzay artık adımlanmaz; gövdeler son pozda donar

    # ── adım ──
    def sense(self):
        P, nb = self.P, self.nb
        ang = np.fromiter((b.angle for b in self.flat_bodies), float, P * nb).reshape(P, nb)
        av = np.fromiter((b.angular_velocity for b in self.flat_bodies), float, P * nb).reshape(P, nb)
        rel = ang[:, self.jc] - ang[:, self.jp]
        relv = av[:, self.jc] - av[:, self.jp]
        ta = ang[:, 0]
        tav = av[:, 0]
        pos = np.array([tuple(b.position) for b in self.torso])
        vel = np.array([tuple(b.velocity) for b in self.torso])
        height = pos[:, 1] - self.terrain.y(pos[:, 0]) - self.h0
        # Trigonometri yok: yalnız dört işlem ve kırpma, sonuç toplu işin boyuna bağlı olmasın.
        signed = np.concatenate([rel / self.reach, relv * 0.1], axis=1)
        trunk = np.stack([ta / 0.6, tav / 4.0, vel[:, 0] / 4.0, vel[:, 1] / 2.0, height / 0.4], axis=1)
        nj = self.nj
        x = np.concatenate([signed[:, :nj], -signed[:, :nj], signed[:, nj:], -signed[:, nj:],
                            trunk, -trunk, self.contacts[:, :self.ns]], axis=1)
        x = np.clip(np.nan_to_num(x), 0.0, 1.0)
        self.last_rel, self.last_relv = rel, relv
        self.last_x = x
        return x

    def step(self):
        if self.done:
            return
        self.task.before(self)
        x = self.sense()
        out = self.brains(x, self.alive)
        if self.task.lag:             # kas komuta birinci dereceden bir gecikmeyle uyar
            self.pull += self.follow * (out - self.pull)
            out = self.pull
        # 0 çıktısı doğuş pozuna (göreli açı 0), ±1 eklem sınırlarına karşılık gelir
        target = np.where(out > 0, out * self.hi, -out * self.lo)
        want = np.clip(KP * (target - self.last_rel), -self.speed, self.speed)
        want[~self.alive] = 0.0
        for m, w in zip(self.flat_motors, want.ravel()):
            m.rate = -w
        limit = self.torque
        if self.plan.muscle:
            # kasın yönü: servo hangi yöne itecekse o yanın gücü; kısalırken hızla doğrusal azalır
            up = want > self.last_relv
            limit = np.where(up, self.torque, self.torque_lo)
            limit = limit * np.clip(1.0 - np.where(up, 1.0, -1.0) * self.last_relv / self.speed, 0.0, 1.0)
            for m, f in zip(self.flat_motors, limit.ravel()):
                m.max_force = f
        h = CTRL_DT / SUBSTEPS
        for sp in self.spaces:
            if sp is not None:
                for _ in range(SUBSTEPS):
                    sp.step(h)
        self.t += CTRL_DT

        tq = np.fromiter((m.impulse for m in self.flat_motors), float, self.P * self.nj)
        self.effort = tq.reshape(self.P, self.nj) / (h * np.maximum(limit, 1e-9))

        tx = self.track_x()
        bad = ~np.isfinite(tx) | (np.abs(tx - self.start_x) > 500)
        if self.min_h > 0:
            pos = np.array([tuple(b.position) for b in self.torso])
            bad |= pos[:, 1] - self.terrain.y(pos[:, 0]) < self.min_h
        fell = self.task.after(self)
        if fell is not None:
            bad |= fell
        for c in np.nonzero(bad & self.alive)[0]:
            self._pending.add(int(c))
        for c in sorted(self._pending):
            d = tx[c] - self.start_x[c]
            self.dist[c] = d if np.isfinite(d) and abs(d) < 500 else 0.0
            self.kill(c)
        self._pending.clear()
        live = self.alive
        self.dist[live] = tx[live] - self.start_x[live]

    def result(self):
        """(P, 4): mesafe (m), hayatta mı, görevin bedeli (m), ortalama atım sıklığı (Hz).
        Puan = mesafe - bedel."""
        return np.stack([self.dist, self.alive.astype(float), self.task.price(self), self.brains.rate_hz], axis=1)

    def run(self):
        """Bölümü sonuna kadar oynatır; result() döner."""
        while not self.done:
            self.step()
        return self.result()
