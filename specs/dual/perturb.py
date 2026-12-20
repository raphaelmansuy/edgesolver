"""Sensitivity check on unseen objectives, with constraints and integrality unchanged."""

import csv
import random
import sys
import tempfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

import highspy as hs
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "roadmap"))
from campaign import linear, linear_models


def main():
    if not __debug__:
        raise RuntimeError("Enable assertions")
    items = []
    rng = random.Random(41237)
    with tempfile.TemporaryDirectory() as folder:
        for original in ["gen-ip054", "gen-ip002"]:
            for pct in [1, 5]:
                m = hs.Highs()
                m.silent()
                assert m.readModel(str(linear_models()[original])) == hs.HighsStatus.kOk
                c = m.getLp().col_cost_
                costs = [v * (1 + rng.uniform(-pct, pct) / 100) for v in c]
                assert (
                    m.changeColsCost(len(c), np.arange(len(c), dtype=np.int32), costs)
                    == hs.HighsStatus.kOk
                )
                name = f"{original}-jitter-{pct}"
                path = Path(folder) / (name + ".mps")
                assert m.writeModel(str(path)) != hs.HighsStatus.kError
                binaries = [(k, "tmp/general/" + k) for k in ["dense", "portfolio"]] + [
                    ("highs", None)
                ]
                items.append((name, path, 2, 2, binaries[:: (-1) ** len(items)], False))
        with ProcessPoolExecutor(max_workers=2) as pool:
            for i, row in enumerate(pool.map(linear, items)):
                if i == 0:
                    writer = csv.DictWriter(
                        sys.stdout, fieldnames=list(row), lineterminator="\n"
                    )
                    writer.writeheader()
                writer.writerow(row)
                sys.stdout.flush()


if __name__ == "__main__":
    main()
