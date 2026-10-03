"""TURBO modu: bir neslin tamamını çekirdeklere bölüp ekransız değerlendirir."""
import os
from concurrent.futures import ProcessPoolExecutor

import numpy as np


def _eval_chunk(args):
    plan_key, genomes, rough, seed = args
    from .bodies import PLANS
    from .sim import Terrain, World
    w = World(PLANS[plan_key], genomes, Terrain(rough, seed))
    return w.run()


class Evaluator:
    def __init__(self, workers=None):
        self.workers = workers or max(1, (os.cpu_count() or 2) - 1)
        self.pool = ProcessPoolExecutor(self.workers)

    def submit(self, plan_key, genomes, rough, seed):
        """Arka planda değerlendirir; .done() / .result() olan bir nesne döner."""
        chunks = np.array_split(genomes, min(self.workers, len(genomes)))
        futs = [self.pool.submit(_eval_chunk, (plan_key, c, rough, seed)) for c in chunks]
        return _Batch(futs)

    def close(self):
        self.pool.shutdown(wait=False, cancel_futures=True)


class _Batch:
    def __init__(self, futs):
        self.futs = futs

    def done(self):
        return all(f.done() for f in self.futs)

    def progress(self):
        return sum(f.done() for f in self.futs) / len(self.futs)

    def result(self):
        return np.concatenate([f.result() for f in self.futs])   # (P, 2): mesafe, hayatta
