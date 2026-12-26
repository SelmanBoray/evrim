#!/usr/bin/env python3
"""İnsan derisini pişirir: MakeHuman (CC0) taban ağı + biçim hedefleri -> fizik gövdesinin dinlenme duruşu -> insan.bin + insan.ktx2.
Kullanım: pisir.py MAKEHUMAN_DATA SISTEM_PAKETI insansi.xml CIKTI_KLASORU [--dokusuz]
Oyun bunu çalıştırmaz; yalnız görünüş değişecekse elle koşulur (numpy, Pillow, Python 3.14)."""
import sys, json, heapq, struct, random, pathlib, xml.etree.ElementTree as ET
import numpy as np
from PIL import Image
DATA, PACK, XML, OUT = map(pathlib.Path, sys.argv[1:5])
Image.MAX_IMAGE_PIXELS = None
SEED = 7
# ad, cinsiyet, köken payları (ak, afrika, asya), doku katmanı, saç, kas, kilo, göz, kaş
PEOPLE = [
    ("m0", "male", (1, 0, 0), 0, "short02", .70, .42, 0, 0), ("f0", "female", (1, 0, 0), 3, "ponytail01", .60, .40, 0, 1),
    ("m1", "male", (0, 1, 0), 1, "afro01", .72, .42, 0, 0), ("f1", "female", (.35, .65, 0), 4, "afro01", .62, .42, 0, 1),
    ("m2", "male", (.25, 0, .75), 2, "short04", .66, .40, 0, 0), ("f2", "female", (.3, 0, .7), 5, "bob01", .58, .38, 0, 1),
    ("m3", "male", (.75, .25, 0), 0, "short01", .74, .46, 1, 0), ("f3", "female", (.8, .1, .1), 3, "braid01", .60, .40, 1, 1),
]
SKINS = ["young_caucasian_male/young_lightskinned_male_diffuse", "young_african_male/young_darkskinned_male_diffuse", "young_asian_male/young_lightskinned_male_diffuse3",
         "young_caucasian_female/young_lightskinned_female_diffuse", "young_african_female/young_darkskinned_female_diffuse", "young_asian_female/young_lightskinned_female_diffuse3"]
HAIRS = ["short02", "ponytail01", "afro01", "braid01", "short04", "bob01", "short01"]
SUIT = {"male": "male_casualsuit06", "female": "female_casualsuit02"}
L_HAIR, L_CLOTH, L_MISC = 6, {"male": 10, "female": 11}, 12
SKIN, CLOTH, HAIR, EYE, LASH, SHOE = range(6)

def obj(path):
    v, vt, f, ft, g, gs, cur = [], [], [], [], [], {}, 0
    for l in open(path):
        p = l.split()
        if not p: continue
        if p[0] == "v": v.append([float(x) for x in p[1:4]])
        elif p[0] == "vt": vt.append([float(x) for x in p[1:3]])
        elif p[0] == "g": cur = gs.setdefault(p[1], len(gs))
        elif p[0] == "f":
            q = [x.split("/") for x in p[1:]]
            for k in range(1, len(q) - 1):
                t = [q[0], q[k], q[k + 1]]
                f.append([int(x[0]) - 1 for x in t]); ft.append([int(x[1]) - 1 if len(x) > 1 and x[1] else 0 for x in t]); g.append(cur)
    return np.array(v), np.array(vt or [[0, 0]]), np.array(f), np.array(ft), np.array(g), gs
base_v, base_vt, base_f, base_ft, base_g, groups = obj(DATA / "3dobjs/base.obj")
def target(name):
    p = DATA / "targets" / (name + ".target"); d = np.zeros_like(base_v)
    if not p.exists(): print("hedef yok:", name); return d
    for l in open(p):
        if l[0] != "#" and (q := l.split()): d[int(q[0])] = [float(x) for x in q[1:4]]
    return d
class Clo:
    def __init__(s, folder, name):
        p = PACK / folder / name if folder != "eyes" else DATA / folder / name
        s.sc, s.idx, s.w, s.off, s.dele, on = {}, [], [], [], set(), 0
        for l in open(p / (name + ".mhclo")):
            q = l.split()
            if not q or q[0] == "#": continue
            if q[0][1:] == "_scale": s.sc[q[0][0]] = (int(q[1]), int(q[2]), float(q[3]))
            elif q[0] == "verts": on = 1
            elif q[0] == "delete_verts": on = 2
            elif on == 1 and q[0].lstrip("-").isdigit():
                if len(q) == 1: s.idx.append([int(q[0])] * 3); s.w.append([1, 0, 0]); s.off.append([0, 0, 0])
                else: s.idx.append([int(x) for x in q[:3]]); s.w.append([float(x) for x in q[3:6]]); s.off.append([float(x) for x in q[6:9]] if len(q) > 6 else [0, 0, 0])
            elif on == 2:
                k = 0
                while k < len(q):
                    if not q[k].isdigit(): break
                    if k + 2 < len(q) and q[k + 1] == "-": s.dele.update(range(int(q[k]), int(q[k + 2]) + 1)); k += 3
                    else: s.dele.add(int(q[k])); k += 1
        s.idx, s.w, s.off = np.array(s.idx), np.array(s.w), np.array(s.off)
        _, s.vt, s.f, s.ft, _, _ = obj(p / (name + ".obj"))
    def fit(s, v):
        k = np.array([abs(v[a][i] - v[b][i]) / d for i, (a, b, d) in enumerate(s.sc.get(c, (0, 1, abs(v[0][i] - v[1][i]) or 1)) for i, c in enumerate("xyz"))])
        return (v[s.idx] * s.w[..., None]).sum(1) + s.off * k
    def blend(s, W): return (W[s.idx] * np.clip(s.w, 0, 1)[..., None]).sum(1)

# --- Fizik gövdesi
PARTS, JOINT = [], {}
def walk(b, o):
    n = b.get("name"); p = o + np.array([float(x) for x in b.get("pos").split()]); PARTS.append(n); JOINT[n] = p
    for c in b.findall("body"): walk(c, p)
walk(ET.parse(XML).getroot().find("worldbody").find("body"), np.zeros(3))
PI = {n: i for i, n in enumerate(PARTS)}

# --- Kemik ağırlıkları: 163 kemik -> 18 parça
sk = json.load(open(DATA / "rigs/default.mhskel")); mhw = json.load(open(DATA / "rigs/default_weights.mhw"))["weights"]
def part_of(b):
    s = "_sol" if b.endswith(".L") else "_sag"
    c = b
    while c:
        n = c.split(".")[0]
        for k, p in (("upperarm", "ustkol"), ("lowerarm", "onkol"), ("wrist", "el"), ("upperleg", "uyluk"), ("lowerleg", "baldir"), ("foot", "ayak"), ("toe", "parmak")):
            if n.startswith(k): return p + s
        if n in ("clavicle", "shoulder01"): return "omuz" + s
        if n.startswith(("neck", "head")): return "bas"
        if n.startswith(("spine", "breast")): return "gogus"
        if n in ("pelvis", "root"): return "legen"
        c = sk["bones"][c]["parent"]
EXT = PARTS + ["omuz_sol", "omuz_sag"]
W0 = np.zeros((len(base_v), len(EXT)))
for b, l in mhw.items():
    k = EXT.index(part_of(b))
    for i, w in l: W0[int(i), k] += w
def jpos(v, name): return v[sk["joints"][name]].mean(0)
def sst(a, b, x): t = np.clip((x - a) / (b - a), 0, 1); return t * t * (3 - 2 * t)
AX = np.array([[0, 0, 1.], [1, 0, 0], [0, 1, 0]])  # MakeHuman (x sol, y yukarı, z ileri) -> sim (x ileri, y sol, z yukarı)
def arc(a, b):
    a, b = a / np.linalg.norm(a), b / np.linalg.norm(b); c = np.cross(a, b); d = a @ b
    K = np.array([[0, -c[2], c[1]], [c[2], 0, -c[0]], [-c[1], c[0], 0]]); return np.eye(3) + K + K @ K / (1 + d)

def person(spec):
    _, sex, race, *_ , musc, weight, _, _ = spec
    v = base_v.copy(); R = random.Random(SEED + PEOPLE.index(spec) * 101)
    for r, w in zip(("caucasian", "african", "asian"), race):
        if w: v += w * target(f"macrodetails/{r}-{sex}-young")
    ms = {"averagemuscle": 1 - max(0, musc - .5) * 2, "maxmuscle": max(0, musc - .5) * 2}
    ws = {"averageweight": 1 - max(0, .5 - weight) * 2, "minweight": max(0, .5 - weight) * 2}
    for m, a in ms.items():
        for k, b in ws.items():
            v += a * b * target(f"macrodetails/universal-{sex}-young-{m}-{k}")
            v += .8 * a * b * target(f"macrodetails/proportions/{sex}-young-{m}-{k}-idealproportions")
    # Yüz çeşidi: küçük, bakışık sapmalar.
    for d, n, amp in (("head", 2, .35), ("nose", 3, .35), ("chin", 2, .35), ("mouth", 2, .30), ("forehead", 1, .4), ("cheek", 2, .35), ("eyes", 1, .25), ("eyebrows", 1, .3)):
        fs = sorted(p.stem for p in (DATA / "targets" / d).glob("*.target") if not p.stem.startswith("r-") and not any(x in p.stem for x in ("age", "fat", "asym", "trans", "scale", "angle", "epicanthus", "corner", "diamond", "triangular", "invert", "square", "bag", "push")))
        for f in R.sample(fs, min(n, len(fs))):
            a = R.uniform(.3, 1) * amp; v += a * target(f"{d}/{f}")
            if f.startswith("l-"): v += a * target(f"{d}/r-{f[2:]}")
    for f, a in (("mouth-corner-puller", .30), ("mouth-elevation", .10)):
        if (DATA / "targets/expression/units/caucasian" / (f + ".target")).exists(): v += a * target("expression/units/caucasian/" + f)
    return v

def pose(v):
    """MakeHuman duruşundan fiziğin dinlenme duruşuna: parça başına doğrusal dönüşüm, ağırlıkla karışır."""
    J = lambda n: AX @ jpos(v, n) * .1
    p = v @ AX.T * .1
    hip = (J("upperleg01.L____head") + J("upperleg01.R____head")) / 2; neck = J("neck01.L____head") if "neck01.L____head" in sk["joints"] else J("neck01____head")
    s = (JOINT["bas"][2] - JOINT["legen"][2]) / (neck[2] - hip[2])
    T = {}
    hj, nj = JOINT["legen"], JOINT["bas"]
    A = np.diag([s, s, s]); A[0, 2] = ((nj - hj)[0] - (neck - hip)[0] * s) / (neck - hip)[2]
    for n in ("legen", "karin", "gogus"): T[n] = (A, hj - A @ hip)
    body = p[:13380]
    hs = (1.752 - nj[2]) / (body[:, 2].max() - neck[2]); hs = np.clip(hs, s * .93, s * 1.07)
    T["bas"] = (np.eye(3) * hs, nj - hs * neck)
    fz = {}
    for q, m in (("_sol", ".L"), ("_sag", ".R")):
        def seg(a, b, ja, jb, rad):
            d0, d1 = b - a, jb - ja; l0, l1 = np.linalg.norm(d0), np.linalg.norm(d1); u = d0 / l0
            M = arc(d0, d1) @ (np.eye(3) * rad + (l1 / l0 - rad) * np.outer(u, u)); return M, ja - M @ a
        sh, el, wr = J("upperarm01" + m + "____head"), J("lowerarm01" + m + "____head"), J("wrist" + m + "____head")
        T["ustkol" + q] = seg(sh, el, JOINT["ustkol" + q], JOINT["onkol" + q], s * 1.02)
        T["onkol" + q] = seg(el, wr, JOINT["onkol" + q], JOINT["el" + q], s * 1.02)
        tip = J("finger3-3" + m + "____tail"); M = arc(tip - wr, np.array([.02, 0, -1.])) * s; T["el" + q] = (M, JOINT["el" + q] - M @ wr)
        hp, kn, an = J("upperleg01" + m + "____head"), J("lowerleg01" + m + "____head"), J("foot" + m + "____head")
        T["uyluk" + q] = seg(hp, kn, JOINT["uyluk" + q], JOINT["baldir" + q], s); T["baldir" + q] = seg(kn, an, JOINT["baldir" + q], JOINT["ayak" + q], s)
        toe = J("toe1-1" + m + "____head") * [1, 0, 1] + J("toe3-1" + m + "____head") * [0, 1, 0]; d = (toe - an) * [1, 1, 0]
        M = arc(d, np.array([1., 0, 0])) * s; T["ayak" + q] = T["parmak" + q] = (M, JOINT["ayak" + q] - M @ an); fz[q] = an
        # Köprücük: göğüs dönüşümü, omuz eklemini tutturacak kaymayla.
        T["omuz" + q] = (A, JOINT["ustkol" + q] - A @ sh)
    return T, s, p
def xf(T, x, W):
    o = np.zeros_like(x)
    for k, n in enumerate(EXT): o += W[:, k:k + 1] * (x @ T[n][0].T + T[n][1])
    return o

# Gövdede eksik ağırlıklar en yakın köşeden; omuz kemiği göğüs + üst kola bölünür.
miss = np.where(W0.sum(1) < 1e-4)[0]; have = np.where(W0[:13380].sum(1) > 1e-4)[0]
for i in miss: W0[i] = W0[have[((base_v[have] - base_v[i]) ** 2).sum(1).argmin()]]
W0 /= W0.sum(1, keepdims=True)
def final_weights(W, x):
    """Çizim ağırlıkları (18 parça): gövde yüksekliğe göre yumuşak bölünür, köprücük kolu %35 izler."""
    F = W[:, :len(PARTS)].copy()
    for q in ("_sol", "_sag"):
        o = W[:, EXT.index("omuz" + q)]; near = sst(.085, .19, np.abs(x[:, 1])) * .42
        F[:, PI["gogus"]] += o * (1 - near); F[:, PI["ustkol" + q]] += o * near
    t = F[:, PI["gogus"]] + F[:, PI["legen"]]; z = x[:, 2]
    a, b = sst(JOINT["karin"][2] - .07, JOINT["karin"][2] + .06, z), sst(JOINT["gogus"][2] - .07, JOINT["gogus"][2] + .07, z)
    F[:, PI["legen"]] = t * (1 - a); F[:, PI["karin"]] = t * a * (1 - b); F[:, PI["gogus"]] = t * a * b
    k = np.argsort(-F, 1)[:, :3]; w = np.take_along_axis(F, k, 1); return k, w / w.sum(1, keepdims=True)

def normals(x, f):
    n = np.cross(x[f[:, 1]] - x[f[:, 0]], x[f[:, 2]] - x[f[:, 0]]); o = np.zeros_like(x)
    for k in range(3): np.add.at(o, f[:, k], n)
    return o / (np.linalg.norm(o, axis=1, keepdims=True) + 1e-12)
class Mesh:
    """Köşe = (konum no, uv no) çifti; öznitelikler çift başına."""
    def __init__(s, x, W, f, uv, ft, kind, layer, tint=0.):
        pr, inv = np.unique(np.stack([f.ravel(), ft.ravel()], 1), axis=0, return_inverse=True); inv = inv.ravel()
        s.x, s.uv, s.W = x[pr[:, 0]], uv[pr[:, 1]].copy(), W[pr[:, 0]]; s.f = inv.reshape(-1, 3); s.g = pr[:, 0]
        s.n = normals(x, f)[pr[:, 0]]; s.kind = np.full(len(pr), kind); s.layer = np.full(len(pr), layer); s.tint = np.full(len(pr), float(tint)); s.ao = np.ones(len(pr))
    KEYS = ("x", "uv", "W", "n", "kind", "layer", "tint", "ao", "g")
    def keep(s, m):
        s.f = s.f[m]; u, i = np.unique(s.f, return_inverse=True); s.f = i.reshape(-1, 3)
        for k in s.KEYS: setattr(s, k, getattr(s, k)[u])
        return s
    def clip(s, ax, at, side):
        """Düzlemle temiz kesim (şort paçası)."""
        d = (s.x[:, ax] - at) * side; A = {k: list(getattr(s, k)) for k in s.KEYS}; out, cut = [], {}
        def mid(a, b):
            k = (min(a, b), max(a, b))
            if k not in cut:
                t = d[a] / (d[a] - d[b]); cut[k] = len(A["x"])
                for n in s.KEYS: A[n].append(A[n][a] if n in ("kind", "layer") else (-1 - min(s.g[a], s.g[b]) * 100003 - max(s.g[a], s.g[b])) if n == "g" else A[n][a] + (A[n][b] - A[n][a]) * t)
            return cut[k]
        for t in s.f:
            ins = [i for i in range(3) if d[t[i]] > 0]
            if len(ins) == 3: out.append(t)
            elif len(ins) == 1: a, b, c = t[ins[0]], t[(ins[0] + 1) % 3], t[(ins[0] + 2) % 3]; out.append([a, mid(a, b), mid(a, c)])
            elif len(ins) == 2: o = ({0, 1, 2} - set(ins)).pop(); c, a, b = t[o], t[(o + 1) % 3], t[(o + 2) % 3]; m, n = mid(a, c), mid(b, c); out += [[a, b, n], [a, n, m]]
        for k in s.KEYS: setattr(s, k, np.array(A[k]))
        s.f = np.array(out); return s.keep(np.ones(len(out), bool))
    def rim(s, band, thick):
        """Açık kenarlara iç yüz: kumaş kalınlığı görünür, içi boş durmaz."""
        g = s.g[s.f]; e = {}
        for t in g:
            for k in range(3): a, b = t[k], t[(k + 1) % 3]; e[(min(a, b), max(a, b))] = e.get((min(a, b), max(a, b)), 0) + 1
        bd = set(v for k, c in e.items() if c == 1 for v in k); P = s.x[np.isin(s.g, list(bd))]
        if not len(P): return s
        dist = np.array([np.sqrt(((P - x) ** 2).sum(1).min()) for x in s.x]); m = (dist[s.f] < band).any(1); n0 = len(s.x)
        s.x = np.concatenate([s.x, s.x - s.n * thick * np.where(dist < 1e-6, 0, 1)[:, None]]); s.n = np.concatenate([s.n, -s.n]); s.ao = np.concatenate([s.ao, s.ao * .45])
        for k in ("uv", "W", "kind", "layer", "tint"): setattr(s, k, np.concatenate([getattr(s, k)] * 2))
        s.g = np.concatenate([s.g, s.g + 10 ** 9]); s.f = np.concatenate([s.f, s.f[m][:, ::-1] + n0]); return s.keep(np.ones(len(s.f), bool))

def simplify(m, goals):
    """Yarım kenar çökertme (kuadrik hata): köşeler yerinde kalır, LOD yalnız yeni üçgen listesidir."""
    g = m.g; ids, G = np.unique(g, return_inverse=True); X = np.zeros((len(ids), 3)); X[G] = m.x
    tris = [list(t) for t in m.f]; live = [True] * len(tris); vt = [set() for _ in ids]; pairs = [set() for _ in ids]
    for i, t in enumerate(tris):
        for c in t: vt[G[c]].add(i); pairs[G[c]].add(c)
    Q = np.zeros((len(ids), 4, 4)); e = {}
    for t in tris:
        a, b, c = (X[G[k]] for k in t); n = np.cross(b - a, c - a); l = np.linalg.norm(n)
        if l < 1e-14: continue
        n /= l; q = np.append(n, -n @ a)
        for k in t: Q[G[k]] += np.outer(q, q) * l
        for k in range(3): u, w = G[t[k]], G[t[(k + 1) % 3]]; e.setdefault((min(u, w), max(u, w)), []).append((n, l))
    for (u, w), l in e.items():
        if len(l) == 1:
            d = X[w] - X[u]; n = np.cross(d, l[0][0]); k = np.linalg.norm(n)
            if k > 1e-12: n /= k; q = np.append(n, -n @ X[u]); M = np.outer(q, q) * (d @ d) * 6; Q[u] += M; Q[w] += M
    stamp = [0] * len(ids); H = []
    def push(a, b):
        p = np.append(X[b], 1); d = X[a] - X[b]; heapq.heappush(H, (float(p @ (Q[a] + Q[b]) @ p) + 1e-9 * float(d @ d), a, b, stamp[a], stamp[b]))
    for u, w in e: push(u, w); push(w, u)
    n, out = len(tris), []
    goals = [int(len(tris) * r) for r in goals]
    while H and len(out) < len(goals):
        if n <= goals[len(out)]: out.append(np.array([t for t, l in zip(tris, live) if l])); continue
        _, a, b, sa, sb = heapq.heappop(H)
        if sa != stamp[a] or sb != stamp[b] or a == b: continue
        A = [i for i in vt[a] if live[i]]; new, bad = [], False
        for i in A:
            t = tris[i]; gs = [G[k] for k in t]
            if b in gs: continue
            p = [X[k] for k in gs]; q = [X[b] if k == a else X[k] for k in gs]; n0, n1 = np.cross(p[1] - p[0], p[2] - p[0]), np.cross(q[1] - q[0], q[2] - q[0])
            if n0 @ n1 < .2 * np.linalg.norm(n0) * np.linalg.norm(n1): bad = True; break
            k = gs.index(a); c = min(pairs[b], key=lambda c: ((m.uv[c] - m.uv[t[k]]) ** 2).sum() + (m.layer[c] != m.layer[t[k]]) * 9); new.append((i, k, c))
        if bad: stamp[a] += 0; continue
        for i in A:
            if any(G[k] == b for k in tris[i]): live[i] = False; n -= 1
        for i, k, c in new: tris[i][k] = c; vt[b].add(i)
        Q[b] += Q[a]; stamp[a] = -1; stamp[b] += 1; vt[a] = set()
        for o in {int(G[k]) for i in vt[b] if live[i] for k in tris[i]} - {b}: push(o, b); push(b, o)
    while len(out) < len(goals): out.append(np.array([t for t, l in zip(tris, live) if l]))
    return out

# --- Doku yerleşimi (1024'lük katmanlar)
def srgb(x): x = np.clip(x, 0, 1); return np.where(x <= .0031308, x * 12.92, 1.055 * x ** (1 / 2.4) - .055)
def uv_skin(uv):
    u, v = uv[:, 0], 1 - uv[:, 1]; h = (u > .635) & (v > .17) & (v < .86); o = np.empty_like(uv)
    o[:, 0] = np.where(h, (u - .635) / .365 * .515, .53 + u / .64 * .46); o[:, 1] = np.where(h, (v - .17) / .69, v); return o
def box(uv, x, y, w, h): return np.stack([(x + np.clip(uv[:, 0], 0, 1) * w) / 1024, (y + np.clip(1 - uv[:, 1], 0, 1) * h) / 1024], 1)
def hair_box(name): i = HAIRS.index(name); return L_HAIR + i // 2, (0, 512 * (i % 2), 1024, 512)

def variant(spec):
    name, sex, race, skin, hair, _, _, eye, brow = spec
    v = person(spec); T, s, p = pose(v); out = []
    def add(c, kind, layer, uvf, tint=0.):
        x = c.fit(v) @ AX.T * .1; W = c.blend(W0); W /= W.sum(1, keepdims=True); x = xf(T, x, W); return Mesh(x, W, c.f, uvf(c.vt), c.ft, kind, layer, tint)
    shoe = Clo("clothes", "shoes05"); suit = Clo("clothes", SUIT[sex])
    # Taban tam z = 0: ayak dönüşümünün düşey ölçeği ayakkabıya göre.
    sx = shoe.fit(v) @ AX.T * .1
    for q, m in (("_sol", ".L"), ("_sag", ".R")):
        an = AX @ jpos(v, "foot" + m + "____head") * .1; M, _ = T["ayak" + q]; k = JOINT["ayak" + q][2] / (an[2] - sx[:, 2].min()); M = M.copy(); M[2] *= k / s
        T["ayak" + q] = T["parmak" + q] = (M, JOINT["ayak" + q] - M @ an)
    X = xf(T, p, W0)
    for q in ("_sol", "_sag"): pass
    cl = add(suit, CLOTH, L_CLOTH[sex], lambda t: box(t, 0, 0, 1024, 1024)); 
    # Bağlı bileşenler: üstü z > 1.2'ye çıkan gömlek, ötekiler şort/pantolon.
    par = {}
    def root(a):
        while par.setdefault(a, a) != a: par[a] = par[par[a]]; a = par[a]
        return a
    for t in cl.g[cl.f]: a = root(t[0]); par[root(t[1])] = a; par[root(t[2])] = a
    r = np.array([root(a) for a in cl.g]); top = {k: cl.x[r == k][:, 2].max() for k in np.unique(r)}; tee = np.array([top[k] > 1.2 for k in r])
    cl.tint = tee.astype(float)
    legs = Mesh.__new__(Mesh); [setattr(legs, k, getattr(cl, k).copy()) for k in Mesh.KEYS]; legs.f = cl.f.copy()
    cl.keep(tee[cl.f].all(1)); legs.keep(~tee[legs.f].any(1))
    hem = .635 if sex == "male" else .70
    if legs.x[:, 2].min() < hem - .02: legs.clip(2, hem, 1)
    hem = legs.x[:, 2].min()
    # Şort paçası açılır: bacak ekseninden dışarı.
    low = sst(.86, hem, legs.x[:, 2]) * (.10 if sex == "male" else .04); cy = np.sign(legs.x[:, 1]) * .088
    legs.x[:, 1] += (legs.x[:, 1] - cy) * low; legs.x[:, 0] += legs.x[:, 0] * low; legs.x += legs.n * .003
    # Şortun beli gömleğin altında kalır: gömlek eteği dışa, bel içe.
    th = cl.x[:, 2].min(); cl.x += cl.n * (.006 * sst(th + .16, th + .02, cl.x[:, 2]))[:, None]; legs.x -= legs.n * (.011 * sst(th - .035, th + .005, legs.x[:, 2]))[:, None]
    shoes = add(shoe, SHOE, L_MISC, lambda t: box(t, 0, 0, 640, 640)); shoes.tint = np.where((shoes.uv[:, 0] > .46) & (shoes.uv[:, 1] > .52), 0., 1.) * (shoes.x[:, 2] < .115)
    # Beden: yalnız görünen deri.
    dele = np.zeros(len(base_v), bool); dele[[i for i in suit.dele if X[i, 2] > hem + .07]] = True; dele[list(shoe.dele)] = True
    body = base_g == groups["body"]; m = Mesh(X, W0, base_f[body], uv_skin(base_vt), base_ft[body], SKIN, skin); m.keep(~dele[m.g[m.f]].any(1))
    cloth_pts = np.concatenate([cl.x, legs.x, shoes.x[shoes.x[:, 2] > .09]])[::2]; d = np.array([np.sqrt(((cloth_pts - q) ** 2).sum(1).min()) for q in m.x])
    m.ao = .42 + .58 * sst(.004, .038, d)
    es = AX @ jpos(v, "eye.L____head") * .1
    hx, hb = hair_box(hair)
    eye_m = add(Clo("eyes", "low-poly"), EYE, L_MISC, lambda t: box(t, 700, 340 * eye, 320, 320))
    for k in (1, -1):  # göz küresi kapağın ardında kalsın, alt kirpikten beyaz nokta sızmasın
        q = eye_m.x[:, 1] * k > 0; c = eye_m.x[q].mean(0); eye_m.x[q] = c + (eye_m.x[q] - c) * .975 - [.0008, 0, 0]
    parts = [m, cl.rim(.035, .003), legs.rim(.05, .003), shoes,
             add(Clo("hair", hair), HAIR, hx, lambda t: box(t, *hb)), eye_m,
             add(Clo("eyebrows", ["eyebrow001", "eyebrow010"][brow]), LASH, L_MISC, lambda t: box(t, 340 * brow, 700, 320, 320)), add(Clo("eyelashes", "eyelashes01"), LASH, L_MISC, lambda t: box(t, 700, 680, 320, 320), 1.)]
    print(f"{name}: ölçek {s:.3f} baş {T['bas'][0][0, 0]:.3f}", [len(q.f) for q in parts], "tepe %.3f" % parts[4].x[:, 2].max(), flush=True)
    return parts

topo = {}
def write(vs):
    out = [struct.pack("<4sII", b"EVIN", len(vs), len(PARTS))]
    for n in PARTS: out.append(struct.pack("<16s", n.encode()))
    for spec, ps in zip(PEOPLE, vs):
        X = np.concatenate([p.x for p in ps]); lo, hi = X.min(0), X.max(0); off, idx = 0, [[], [], []]
        for j, p in enumerate(ps):
            key = (spec[1], j, spec[4] if j == 4 else "", spec[8] if j == 6 else 0, len(p.f), len(p.x))
            if key not in topo: topo[key] = [p.f] + simplify(p, [(.50, .13), (.60, .16), (.60, .16), (.40, .10), (.55, .22), (.5, .0), (1., .0), (.5, .0)][j])
            for l in range(3): idx[l].append(topo[key][l].reshape(-1, 3) + off)
            off += len(p.x)
        W = np.concatenate([p.W for p in ps]); k, w = final_weights(W, X); n = np.concatenate([p.n for p in ps])
        rec = np.zeros(len(X), dtype=[("p", "<u2", 3), ("n", "<i2", 2), ("uv", "<u2", 2), ("id", "u1", 3), ("w", "u1", 2), ("kl", "u1"), ("ao", "u1"), ("t", "u1")])
        rec["p"] = np.round((X - lo) / (hi - lo) * 65535); o = n / (np.abs(n).sum(1, keepdims=True) + 1e-9); q = o[:, :2].copy(); neg = o[:, 2] < 0
        q[neg] = (1 - np.abs(o[neg][:, [1, 0]])) * np.where(o[neg][:, :2] >= 0, 1, -1); rec["n"] = np.round(q * 32767)
        rec["uv"] = np.round(np.clip(np.concatenate([p.uv for p in ps]), 0, 1) * 65535); rec["id"] = k; rec["w"] = np.round(w[:, :2] * 255)
        rec["kl"] = np.concatenate([p.kind * 16 + p.layer for p in ps]); rec["ao"] = np.round(np.concatenate([p.ao for p in ps]) * 255); rec["t"] = np.round(np.concatenate([p.tint for p in ps]) * 255)
        idx = [np.concatenate(i) for i in idx]
        out.append(struct.pack("<6f4I", *lo, *hi, len(X), *[len(i) for i in idx])); out.append(rec.tobytes()); out += [i.astype("<u2").tobytes() for i in idx]
        assert len(X) < 65536
        print(spec[0], len(X), [len(i) for i in idx], flush=True)
    (OUT / "insan.bin").write_bytes(b"".join(out))

# --- BC7 (kip 6) + KTX2
def bc7(px):
    h, w = px.shape[:2]; b = px.reshape(h // 4, 4, w // 4, 4, 4).transpose(0, 2, 1, 3, 4).reshape(-1, 16, 4).astype(np.float32)
    mu = b.mean(1, keepdims=True); d = b - mu; C = np.einsum("nij,nik->njk", d, d); ax = np.ones((len(b), 4), np.float32) + d[:, 0] * .01
    for _ in range(8): ax = np.einsum("njk,nk->nj", C, ax) + 1e-6; ax /= np.linalg.norm(ax, axis=1, keepdims=True)
    t = np.einsum("nij,nj->ni", d, ax); e = [np.clip(mu[:, 0] + ax * f(t)[:, None], 0, 255) for f in (lambda t: t.min(1), lambda t: t.max(1))]
    def quant(e):
        best = None
        for p in (0, 1):
            q = np.clip(np.round((e - p) / 2), 0, 127); r = q * 2 + p; er = ((r - e) ** 2).sum(1)
            best = (q, np.full(len(e), p), er, r) if best is None else (np.where((er < best[2])[:, None], q, best[0]), np.where(er < best[2], p, best[1]), np.minimum(er, best[2]), np.where((er < best[2])[:, None], r, best[3]))
        return best
    q0, p0, _, r0 = quant(e[0]); q1, p1, _, r1 = quant(e[1]); wt = np.array([0, 4, 9, 13, 17, 21, 26, 30, 34, 38, 43, 47, 51, 55, 60, 64], np.float32) / 64
    dd = r1 - r0; tt = np.einsum("nij,nj->ni", b - r0[:, None], dd) / np.maximum((dd * dd).sum(1), 1e-6)[:, None]; ix = np.abs(tt[..., None] - wt).argmin(2)
    sw = ix[:, 0] > 7; ix[sw] = 15 - ix[sw]; q0[sw], q1[sw] = q1[sw].copy(), q0[sw].copy(); p0[sw], p1[sw] = p1[sw].copy(), p0[sw].copy()
    lo = np.full(len(b), 1 << 6, np.uint64); pos = 7
    for c in range(4):
        for q in (q0, q1): lo |= q[:, c].astype(np.uint64) << np.uint64(pos); pos += 7
    lo |= p0.astype(np.uint64) << np.uint64(63); hi = p1.astype(np.uint64); pos = 1
    for i in range(16): hi |= ix[:, i].astype(np.uint64) << np.uint64(pos); pos += 3 if i == 0 else 4
    return np.stack([lo, hi], 1).astype("<u8").tobytes()
def ktx2(path, layers):
    from compression import zstd
    lv = []; cur = layers
    while True:
        lv.append(b"".join(bc7(a) for a in cur)); n = cur[0].shape[0]
        if n <= 4: break
        nx = []
        for a in cur: a = a.astype(np.float32); m = (a[::2, ::2] + a[1::2, ::2] + a[::2, 1::2] + a[1::2, 1::2]) / 4; nx.append(m)
        cur = nx
    z = [zstd.compress(l, 19) for l in lv]; n = len(lv); dfd = struct.pack("<IHHBBBBBBBB8B", 0, 2, 40, 134, 1, 2, 0, 3, 3, 0, 0, 16, 0, 0, 0, 0, 0, 0, 0) + struct.pack("<HBBIII", 0, 127, 0, 0, 0, 0xffffffff)
    dfd = struct.pack("<I", len(dfd) + 4) + dfd; hd = 80 + 24 * n; pos = hd + len(dfd); ent = [None] * n; body = []
    for i in range(n - 1, -1, -1): ent[i] = struct.pack("<QQQ", pos, len(z[i]), len(lv[i])); body.append(z[i]); pos += len(z[i])
    w = layers[0].shape[0]; h = b"\xabKTX 20\xbb\r\n\x1a\n" + struct.pack("<9I", 146, 1, w, w, 0, len(layers), 1, n, 2) + struct.pack("<IIIIQQ", hd, len(dfd), 0, 0, 0, 0)
    path.write_bytes(h + b"".join(ent) + dfd + b"".join(body))
def img(p, size, mode="RGBA", crop=None):
    a = Image.open(p).convert(mode)
    if crop: a = a.crop(tuple(int(c * a.size[i % 2]) for i, c in enumerate(crop)))
    return np.asarray(a.resize(size, Image.LANCZOS)).astype(np.float32)
def textures():
    L = []
    for k in SKINS:
        o = np.full((1024, 1024, 4), 255, np.float32); f = PACK / "skins" / (k + ".png"); h = img(f, (527, 1024), crop=(.635, .17, 1, .86)); b = img(f, (480, 1024), crop=(0, 0, .652, 1))
        o[:, 535:] = b[:, -1:]; o[:, 543:1023] = b; o[:, :527] = h; o[:, 527:535] = h[:, -1:]; o[..., 3] = 255; L.append(o)
    for i in range(0, 8, 2):
        o = np.zeros((1024, 1024, 4), np.float32)
        for j in range(min(2, len(HAIRS) - i)):
            f = next((PACK / "hair" / HAIRS[i + j]).glob("*diffuse.png")); a = img(f, (1024, 512)); g = a[..., :3] @ [.3, .55, .15]; m = a[..., 3] > 128; mean = max(g[m].mean(), 4)
            d = np.clip(g / mean, 0, 2.6) / 2.6; o[512 * j:512 * j + 512, :, :3] = np.where(a[..., 3] > 8, srgb(d ** 1.0) * 255, srgb(1 / 2.6) * 255)[..., None]; o[512 * j:512 * j + 512, :, 3] = a[..., 3]
        L.append(o)
    for sx in ("male", "female"):
        p = PACK / "clothes" / SUIT[sx] / SUIT[sx]; ao = img(f"{p}_ao.png", (1024, 1024), "L"); n = img(f"{p}_normal.png", (1024, 1024), "RGB")
        L.append(np.stack([srgb(ao / 255) * 255, srgb(n[..., 0] / 255) * 255, srgb(n[..., 1] / 255) * 255, np.full_like(ao, 255)], 2))
    o = np.zeros((1024, 1024, 4), np.float32); o[..., :3] = 24; s = img(PACK / "clothes/shoes05/shoes05_diffuse.png", (640, 640)); g = s[..., :3].min(2, keepdims=True); o[:640, :640, :3] = np.clip(g * 1.12, 0, 255); o[:640, :640, 3] = 255
    for j, e in enumerate(("brown_eye", "green_eye")): a = img(PACK / f"eyes/materials/{e}.png", (320, 320)); a[..., 3] = 255; o[340 * j:340 * j + 320, 700:1020] = a
    for (x, y), f in (((0, 700), "eyebrows/eyebrow001/eyebrow001"), ((340, 700), "eyebrows/eyebrow010/eyebrow010"), ((700, 680), "eyelashes/eyelashes01/eyelashes01")): o[y:y + 320, x:x + 320, 3] = img(PACK / (f + ".png"), (320, 320))[..., 3]
    L.append(o); ktx2(OUT / "insan.ktx2", [np.clip(a, 0, 255) for a in L])

if __name__ == "__main__":
    if "--dokusuz" not in sys.argv: textures()
    write([variant(s) for s in PEOPLE])
