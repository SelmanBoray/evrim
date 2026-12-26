"""Depodaki şampiyonlar bit bit yinelenir; dışa aktarılan ağ, beyni tek başına yeniden kurmaya yeter."""
import contextlib
import io
import os
import re
import sys
import tempfile
import unittest
from unittest import mock

import numpy as np

from evrim import export
from evrim.bodies import ORDER, PLANS


def yalın(d):
    """Yalnız dosyadaki alanlarla, evrim.brain'e bakmadan koşan başvuru ağı: (atımlar, motor çıktıları)."""
    kes = lambda x, sönüm: (abs(x) * (4096 - sönüm) >> 12) * (1 if x >= 0 else -1)
    W, E = d["weight"].tolist(), d["exponent"].tolist()
    du, dv, bias, dinlen = (d[k].tolist() for k in ("decay_u", "decay_v", "bias", "refractory"))
    N, n_in, n_out, eşik = len(W), int((d["neuron_kind"] == "in").sum()), len(d["motor_names"]), int(d["threshold"])
    gir, u, v, ref = [0] * n_in, [0] * N, d["brain_v0"].tolist(), [0] * N
    iz, önce, atımlar, çıktılar = np.ones(n_out), [], [], []
    for algı, tik in zip(d["test_sense"], d["test_ticks"]):
        sayı = np.zeros(n_out)
        for _ in range(tik):
            şimdi = []
            for k in range(n_in):
                gir[k] += int(np.rint(algı[k] * int(d["input_step"])))
                if gir[k] >= eşik:
                    gir[k] -= eşik
                    şimdi.append(k)
            for n in range(N):
                u[n] = kes(u[n], du[n]) + sum(W[n][p] << E[n][p] for p in önce if p < len(W[n]))
                u[n] = (u[n] + 2 ** 23) % 2 ** 24 - 2 ** 23
                v[n] = max(min(kes(v[n], dv[n]) + u[n] + bias[n], 2 ** 23 - 1), 1 - 2 ** 23)
                if ref[n]:
                    v[n], ref[n] = 0, ref[n] - 1
                elif v[n] > eşik:
                    v[n], ref[n] = 0, dinlen[n]
                    şimdi.append(n_in + n)
            satır = np.zeros(n_in + N, np.uint8)
            satır[şimdi] = 1
            atımlar.append(satır)
            sayı += satır[-n_out:]
            önce = şimdi
        iz += float(d["motor_trace"]) * (sayı * (int(d["motor_rest"]) / int(tik)) - iz)
        çıktılar.append(np.clip(iz - 1, -1, 1))
    return np.array(atımlar), np.array(çıktılar)


class DışaAktarma(unittest.TestCase):
    def test_depodaki_şampiyonlar_yinelenir(self):
        for key in ORDER:
            for s in export.load(key):
                w = export.world(s)
                w.run()
                self.assertEqual(w.dist[0], s["dist"], f"{key} nesil {s['gen']}")

    def test_dosya_tek_başına_yeter(self):
        evre = export.load("insansi")[0]                  # ilk nesil: iki saniyede düşer
        with tempfile.TemporaryDirectory() as k, mock.patch.object(export, "load", lambda key: [evre]), \
                mock.patch.object(sys, "argv", ["export", k, "insansi"]), contextlib.redirect_stdout(io.StringIO()):
            export.main()
            with np.load(os.path.join(k, f"insansi-{evre['gen']}.npz"), allow_pickle=False) as f:
                d = dict(f)
        atımlar, çıktılar = yalın(d)
        self.assertGreater(atımlar[:, len(d["test_sense"][0]):].sum(), 100)
        np.testing.assert_array_equal(atımlar, d["test_spikes"])
        np.testing.assert_array_equal(çıktılar, d["test_motor"])
        # hareket: her kontrol adımı ve başlangıç; mesafe ölçülen parçanın yoludur
        self.assertEqual(d["pose"].shape, (round(float(d["time"]) * 60) + 1, len(d["part_names"]), 3))
        self.assertEqual(d["contact"].shape, (len(d["pose"]), len(d["contact_names"])))
        x = d["pose"][:, d["part_names"].tolist().index(PLANS["insansi"].track), 0]
        self.assertAlmostEqual(float(x[-1] - x[0]), float(d["dist"]), places=4)
        # ölçüler: başta açılar 0'dır ve en alçak nokta yerin 1 cm üstündedir
        uçlar = [d["pose"][0, :, 1] + d[f"part_{u}"][:, 1] - d[f"part_r{u}"] for u in "ab"]
        self.assertAlmostEqual(np.min(uçlar), 0.01, places=5)
        with open(os.path.join(export.DIR, "README.md"), encoding="utf-8") as f:
            anlatılan = set(re.findall(r"`(\w+)`", f.read()))
        self.assertLessEqual(set(d), anlatılan)

    def test_yinelenmeyen_yazılmaz(self):
        s = dict(export.load("insansi")[0])
        s["dist"] = float(np.nextafter(s["dist"], 9))     # son basamak
        with tempfile.TemporaryDirectory() as k:
            for sahte, neden in ((mock.patch.object(export, "load", lambda key: [s]), "tekrar tutmadı"),
                                 (mock.patch.object(export, "fingerprint", lambda p: "başka"), "kural")):
                with sahte, mock.patch.object(sys, "argv", ["export", k, "insansi"]):
                    with self.assertRaisesRegex(SystemExit, neden):
                        export.main()
            self.assertEqual(os.listdir(k), [])


if __name__ == "__main__":
    unittest.main()
