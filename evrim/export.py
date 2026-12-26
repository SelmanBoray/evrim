"""Şampiyonları dışa aktarır: python -m evrim.export <çıktı klasörü> [gövde ...]

sampiyonlar/<gövde>.npz dosyalarındaki her aşamayı yeniden koşturur ve <gövde>-<nesil>.npz olarak
yazar: hareket, çizim ölçüleri, tamsayı ağ ve beynin ilk saniyelerinin sınama verisi. Alanlar
sampiyonlar/README.md dosyasındadır. Kayıttaki mesafeyi bit bit yinelemeyen şampiyon yazılmaz."""
import argparse
import os
import sys

import numpy as np

from . import brain, sim
from .bodies import ORDER, PLANS
from .rules import fingerprint
from .sim import Terrain, World

DIR = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "sampiyonlar")
FORMAT = 1
BRAIN_S = 3.0             # beynin sınama verisinin süresi (s)


def load(key, folder=DIR):
    """Bir gövdenin aşamaları, eskiden yeniye; sonuncusu şampiyondur."""
    with np.load(os.path.join(folder, f"{key}.npz"), allow_pickle=False) as f:
        d = dict(f)
    if str(d["rules"]) != fingerprint(PLANS[key]):
        raise ValueError(f"{key}: şampiyon başka beyin, fizik ya da gövde kurallarıyla evrilmiş")
    return [{"key": key, "rules": str(d["rules"]), "genome": d["genomes"][i], "gen": int(d["gen"][i]),
             "dist": float(d["dist"][i]), "support": float(d["support"][i]), "rough": bool(d["rough"][i]),
             "name": str(d["names"][i]), "hue": float(d["hue"])} for i in range(len(d["gen"]))]


def world(s):
    """Aşamanın koştuğu dünya."""
    return World(PLANS[s["key"]], s["genome"], Terrain(s["rough"], s["gen"]), support=s["support"])


def record(s):
    """Aşamayı koşturur; dosyaya yazılacak alanları döner."""
    w = world(s)
    b, bodies = w.brains, w.bodies[0]
    first = {"brain_v0": b.v_int[0].copy()}
    pose, touch, sense, out, ticks, spikes = [], [], [], [], [], []

    def look():
        pose.append([(*p.position, p.angle) for p in bodies])
        touch.append(w.contacts[0, :w.ns] > 0)
    look()
    while not w.done:
        t = w.t
        w.step()
        look()
        if t < BRAIN_S - 1e-9:
            sense.append(w.last_x[0].copy())
            out.append(b.out[0].copy())
            ticks.append(len(b.spikes))
            spikes.append(b.spikes[:, 0].copy())
    if w.dist[0] != s["dist"]:
        raise ValueError(f"{s['key']}, nesil {s['gen']}: tekrar tutmadı, kayıtta {s['dist']!r} m, "
                         f"burada {float(w.dist[0])!r} m. Fizik kitaplığının sürümü ya da işlemci farklı olabilir")
    return {"format": FORMAT, **{k: s[k] for k in ("key", "name", "gen", "dist", "support", "rough", "rules")},
            "time": w.t, "standing": bool(w.alive[0]), "dt": sim.CTRL_DT,
            "pose": np.array(pose, np.float32), "contact": np.array(touch, np.uint8),
            **_drawing(w), **_network(w), **first,
            "test_sense": np.array(sense), "test_ticks": np.array(ticks, np.uint8),
            "test_spikes": np.concatenate(spikes), "test_motor": np.array(out)}


def _drawing(w):
    """Çizim ölçüleri; noktalar parçanın kendi eksenindedir (pose'daki x, y ve açıyla taşınır)."""
    plan, names = w.plan, [p.name for p in w.plan.parts]

    def at(p, q):
        return q[0] - p.origin[0], q[1] - p.origin[1]
    parts, hinges = plan.parts, plan.hinges
    extra = [(i, *at(p, c), r) for i, p in enumerate(parts) for c, r, _ in p.extras]
    decor = [(i, *at(p, a), *at(p, b), ra, rb) for i, p in enumerate(parts) for a, b, ra, rb, _ in p.decor]
    return {"part_names": names, "part_a": [at(p, p.a) for p in parts], "part_b": [at(p, p.b) for p in parts],
            "part_ra": [p.r for p in parts], "part_rb": [p.rb for p in parts],
            "part_kind": [p.kind for p in parts], "part_side": [p.side for p in parts],
            "part_tone": [p.tone for p in parts],
            "circles": np.array(extra, float).reshape(-1, 4),
            "decor": np.array(decor, float).reshape(-1, 7),
            "decor_tone": np.array([t for p in parts for *_, t in p.decor], "U16"),
            "contact_names": [names[i] for i in w.sensor_parts],
            "joint_names": [j.name for j in hinges], "joint_driven": [j.torque > 0 for j in hinges],
            "joint_parent": [names.index(j.parent) for j in hinges],
            "joint_child": [names.index(j.child) for j in hinges],
            "joint_at": [at(parts[names.index(j.parent)], j.at) for j in hinges],
            "motor_names": [j.name for j in plan.joints],
            "ground_x": w.terrain.xs, "ground_y": w.terrain.ys}


def _network(w):
    b, L = w.brains, w.layout
    kind = ["in"] * b.n_in + ["tempo"] + ["ring"] * brain.RING + ["inter"] * brain.INTER + ["motor"] * b.n_out
    return {"neuron_kind": kind, "weight": b.W[0].astype(np.int16), "exponent": b.exp.astype(np.int8),
            "bias": b.bias[0], "decay_u": brain.DECAY_ONE - b.keep_u, "decay_v": brain.DECAY_ONE - b.keep_v,
            "refractory": b.ref_len, "threshold": brain.THETA, "input_step": brain.THETA // brain.IN_DIV,
            "motor_rest": brain.OUT_DIV, "motor_trace": brain.TRACE, "tick_ms": brain.TICK_MS}


def main():
    ap = argparse.ArgumentParser(prog="python -m evrim.export", description="Şampiyonları dışa aktarır")
    ap.add_argument("out", metavar="klasör", help="çıktı klasörü")
    ap.add_argument("plans", nargs="*", metavar="gövde", help=f"boşsa hepsi: {', '.join(ORDER)}")
    a = ap.parse_args()
    for key in a.plans:
        if key not in PLANS:
            ap.error(f"bilinmeyen gövde: {key}")
    try:                          # biri bile tutmazsa hiçbiri yazılmaz
        done = [record(s) for key in a.plans or ORDER for s in load(key)]
    except (OSError, ValueError, KeyError) as e:
        sys.exit(f"dışa aktarılmadı: {e}")
    os.makedirs(a.out, exist_ok=True)
    for d in done:
        path = os.path.join(a.out, f"{d['key']}-{d['gen']}.npz")
        np.savez_compressed(path, **d)
        print(f"{path}: {d['dist']:.2f} m, {d['time']:.1f} s, {os.path.getsize(path) / 1024:.0f} KB")


if __name__ == "__main__":
    main()
