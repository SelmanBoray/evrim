"""Ekransız evrim: python -m evrim.headless <gövde> <nesil> [--rough] [--tohum N]
Ölçüm ve doğrulama içindir; kayıt dosyası yazmaz. Sonunda şampiyonu tek başına
yeniden koşturup atım ve enerji hesabını yazar."""
import argparse
import time

from .bodies import PLANS
from .brain import CHIP
from .genetics import Population
from .parallel import Evaluator
from .sim import Terrain, World, brain_layout


def main():
    ap = argparse.ArgumentParser(prog="python -m evrim.headless", description="Ekransız evrim")
    ap.add_argument("plan", choices=PLANS, metavar="gövde", help=", ".join(PLANS))
    ap.add_argument("gens", type=int, metavar="nesil")
    ap.add_argument("--rough", action="store_true", help="engebeli arazi")
    ap.add_argument("--tohum", type=int, default=int(time.time()), help="rastgelelik tohumu")
    ap.add_argument("--isci", type=int, default=None, help="işçi süreç sayısı")
    a = ap.parse_args()
    plan = PLANS[a.plan]
    pop = Population(brain_layout(plan), seed=a.tohum)
    ev = Evaluator(a.isci)
    t0 = time.time()
    try:
        for _ in range(a.gens):
            r = ev.submit(a.plan, pop.genomes, a.rough, pop.gen, pop.support).result()
            pop.evolve(r[:, 0], r[:, 1] > 0.5, r[:, 2], r[:, 3])
            h = pop.history[-1]
            note = f"destek %{100 * h['support']:3.0f}  " if h["support"] else ""
            print(f"nesil {h['gen']:3d}  en iyi {h['best']:6.2f} m  ort {h['mean']:6.2f}  "
                  f"ayakta {h['survivors']:2d}  atım {h['rate']:5.1f} Hz  bedel {h['price']:4.2f} m  "
                  f"{note}soy {h['lineages']:2d}  {h['top_name']}  [{time.time() - t0:5.1f}s]", flush=True)
    finally:
        ev.close()

    be = pop.best_ever
    if be is None:
        return
    w = World(plan, be["genome"], Terrain(a.rough, be["gen"]), support=be["support"])
    w.run()
    s, use = w.brains.stats(0), w.brains.chip_usage()
    sn = max(w.t, 1e-9)
    print(f"\nşampiyon {be['name']} (nesil {be['gen']}): {w.dist[0]:.2f} m, {sn:.1f} s"
          f"{', destekli' if be['support'] else ''}")
    print(f"{CHIP}: {use['neurons']} nöron, {use['synapses']} sinaps, {use['cores']} çekirdek, "
          f"{use['weight_bits']} bit ağırlık, {use['tick_ms']:g} ms tik")
    print(f"{s['spikes']} atım, {s['synops']} sinaps işlemi, gizli+çıktı ortalaması {s['rate_hz']:.1f} Hz")
    print(f"tahmini devingen enerji {s['energy_j'] * 1e6:.1f} µJ ({s['energy_j'] / sn * 1e6:.2f} µW); "
          "sızıntı ve giriş/çıkış hariç")


if __name__ == "__main__":
    main()
