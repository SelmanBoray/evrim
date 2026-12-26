"""Fizik dünyası: bir popülasyonu aynı arazide, birbirine çarpmadan simüle eder.

Kontrol döngüsü 60 Hz, fizik 180 Hz (kontrol adımı başına 3 alt adım).
Her eklemde bir PD-benzeri servo var: beyin hedef açıyı söyler, motor bu açıya
kas gücü (tork) sınırı içinde ve en yüksek eklem hızını aşmadan gitmeye çalışır.
"""
import numpy as np
import pymunk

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


def _twins(names):
    """Uzak (…U) ve yakın (…Y) taraftaki eşlerin dizini; orta hattaki parça kendi eşidir."""
    other = {"U": "Y", "Y": "U"}
    return [names.index(n[:-1] + other[n[-1]]) if n[-1] in other and n[:-1] + other[n[-1]] in names else i
            for i, n in enumerate(names)]


def brain_layout(plan):
    nj = len(plan.joints)
    tj = _twins([j.name for j in plan.joints])
    ts = _twins([p.name for p in plan.parts if p.sensor])
    # girdi sırası: açı+ açı- hız+ hız- gövde temas
    twin = [k * nj + t for k in range(4) for t in tj]
    twin += [4 * nj + k for k in range(10)] + [4 * nj + 10 + t for t in ts]
    layout = Layout(len(twin), nj, twin, tj)
    layout.plan, layout.rules = plan, None              # kural kimliği için: rules.rules_id
    return layout


def input_groups(plan):
    """Beyin görselleştirmesi için girdi grupları: (etiket, adet).

    Temas dışındaki her algının iki nöronu vardır: biri artı, biri eksi yön için."""
    nj = len(plan.joints)
    return [("eklem açısı", 2 * nj), ("eklem hızı", 2 * nj), ("gövde", 10),
            ("temas", sum(p.sensor for p in plan.parts))]


class Terrain:
    def __init__(self, rough=False, seed=0):
        self.rough = rough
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
    def __init__(self, plan, genomes, terrain=None, events=False):
        self.plan = plan
        self.terrain = terrain or Terrain()
        self.layout = brain_layout(plan)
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
        self.track = names.index(plan.track)

        lift = 0.01 - min(min(p.a[1], p.b[1]) - p.r for p in plan.parts)
        self.bodies = []        # [creature][part]
        self.shapes = []        # [creature][part] -> [shapes]
        self.motors = []        # [creature][joint]
        self.cons = []          # [creature] -> tüm kısıtlar
        self.contacts = np.zeros((P, max(self.ns, 1)), dtype=np.int32)
        self.alive = np.ones(P, dtype=bool)
        self._pending = set()
        self.spaces = []
        own = pymunk.ShapeFilter(group=1)     # aynı yaratığın uzuvları birbirinden geçer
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
                ctype = LETHAL if part.lethal else (FOOT if part.sensor else LIMB)
                for s in group:
                    s.friction, s.collision_type, s.filter = part.friction, ctype, own
                    s.elasticity = 0.0
                    s.owner = (c, self.sensor_parts.index(i) if part.sensor else -1)
                sp.add(body, *group)
                bl.append(body)
                shl.append(group)
            ml, cl = [], []
            for j in plan.joints:
                pa, ch = bl[names.index(j.parent)], bl[names.index(j.child)]
                at = (j.at[0], j.at[1] + lift)
                piv = pymunk.PivotJoint(pa, ch, at)
                lim = pymunk.RotaryLimitJoint(pa, ch, j.lo, j.hi)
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
        self.start_x = np.array([b.position.x for b in self.tracked])
        self.h0 = self.torso[0].position.y
        self.dist = np.zeros(P)
        self.died_at = np.full(P, np.nan)
        self.effort = np.zeros((P, self.nj))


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
        c, _ = self._body_shape(arb).owner
        if self.alive[c]:
            self._pending.add(c)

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
        self.last_rel = rel
        self.last_x = x
        return x

    def step(self):
        if self.done:
            return
        x = self.sense()
        out = self.brains(x, self.alive)
        # 0 çıktısı doğuş pozuna (göreli açı 0), ±1 eklem sınırlarına karşılık gelir
        target = np.where(out > 0, out * self.hi, -out * self.lo)
        want = np.clip(KP * (target - self.last_rel), -self.speed, self.speed)
        want[~self.alive] = 0.0
        for m, w in zip(self.flat_motors, want.ravel()):
            m.rate = -w
        h = CTRL_DT / SUBSTEPS
        for sp in self.spaces:
            if sp is not None:
                for _ in range(SUBSTEPS):
                    sp.step(h)
        self.t += CTRL_DT

        tq = np.fromiter((m.impulse for m in self.flat_motors), float, self.P * self.nj)
        self.effort = tq.reshape(self.P, self.nj) / (h * np.array([j.torque for j in self.plan.joints]))

        tx = self.track_x()
        bad = ~np.isfinite(tx) | (np.abs(tx - self.start_x) > 500)
        if self.plan.min_h > 0:
            pos = np.array([tuple(b.position) for b in self.torso])
            bad |= pos[:, 1] - self.terrain.y(pos[:, 0]) < self.plan.min_h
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
        """(P, 4): mesafe (m), hayatta mı, atım bedeli (m), ortalama atım sıklığı (Hz)."""
        rate = self.brains.rate_hz
        return np.stack([self.dist, self.alive.astype(float), SPIKE_PRICE * rate, rate], axis=1)

    def run(self):
        """Bölümü sonuna kadar oynatır; result() döner."""
        while not self.done:
            self.step()
        return self.result()
