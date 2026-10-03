"""Ekransız evrim: python -m evrim.headless <plan> <nesil> [--rough]
Ölçüm ve doğrulama için; ilerlemeyi kayıt dosyasına da yazar."""
import sys
import time

from .bodies import PLANS
from .genetics import Population
from .parallel import Evaluator
from .sim import brain_layout


def main():
    key, gens = sys.argv[1], int(sys.argv[2])
    rough = "--rough" in sys.argv
    plan = PLANS[key]
    pop = Population(brain_layout(plan), seed=int(time.time()))
    ev = Evaluator()
    t0 = time.time()
    for _ in range(gens):
        r = ev.submit(key, pop.genomes, rough, pop.gen).result()
        pop.evolve(r[:, 0], r[:, 1] > 0.5)
        h = pop.history[-1]
        print(f"nesil {h['gen']:3d}  en iyi {h['best']:6.2f} m  ort {h['mean']:6.2f}  "
              f"ayakta {h['survivors']:2d}  soy {h['lineages']:2d}  {h['top_name']}  [{time.time() - t0:5.1f}s]", flush=True)
    ev.close()


if __name__ == "__main__":
    main()
