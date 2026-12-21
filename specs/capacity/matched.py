"""Compare losses at a common work limit with no wall clock deadline."""

import csv
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

import highspy as hs
import numpy as np

from results import BASE, NEW, repeat_names, read, reference, delivered, losses

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "roadmap"))
from campaign import check_lp, digest, linear_models


def solve(row, base=BASE, new=NEW, *, references=None):
    name = row["instance"]
    seed = row["seed"]
    budget = max(1, min(int(row[k + "_nodes"]) for k in (base, new)))
    assert budget > 0
    path = linear_models()[name]
    assert digest(path) == row["sha256"]
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) == hs.HighsStatus.kOk
    lp = h.getLp()
    out = dict(instance=name, seed=seed, sha256=row["sha256"], limit=budget)
    for k in [base, new]:
        label = "paths" if k == NEW and "--final" in sys.argv else k
        binary = Path(f"tmp/bounds/node-{label}/target/release/examples/nodes")

        def run(limit):
            return json.loads(
                subprocess.check_output([binary, path, seed, str(limit)], timeout=90)
            )

        r = run(budget)
        if k == new:
            out["revised_nodes_at_limit"] = r["nodes"]
            assert r["nodes"] <= budget
            if out[base + "_nodes"] > budget:
                # Compare at the actual work consumed by the old build,
                # after independently checking the corrected lower limit.
                r = run(out[base + "_nodes"])
                assert r["nodes"] <= out[base + "_nodes"]
        z = r["objective"]
        x = None if z is None else np.array([r["decisions"][c] for c in lp.col_names_])
        err = check_lp(lp, x, z)
        assert err is None or err <= 1e-6

        limit = (reference() if references is None else references)[name]
        assert r["dual_bound"] <= limit + 1e-6
        out.update(
            {
                k: z,
                k + "_lb": r["dual_bound"],
                k + "_status": r["status"],
                k + "_nodes": r["nodes"],
                k + "_iters": r["lp_iters"],
                k + "_error": err,
            }
        )
    return out


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    work = []
    for i in (0, 1):
        runs = read("panel" + str(i))
        names = set(repeat_names(i))
        if "--final" in sys.argv:
            extra = delivered(i)
            new = set(losses(extra)) - names
            work.extend(r for r in extra if r["instance"] in new)

        prior = {r["instance"] for r in read("prelimit") if r["seed"] == str(i)}
        initial = {r["instance"]: r for r in read(f"initial-panel{i}")}
        work.extend(
            initial[r["instance"]] if r["instance"] in prior else r
            for r in runs
            if r["instance"] in names
        )
    with ThreadPoolExecutor(max_workers=2) as pool:
        for i, row in enumerate(pool.map(solve, work)):
            if i == 0:
                w = csv.DictWriter(
                    sys.stdout, fieldnames=list(row), lineterminator="\n"
                )
                w.writeheader()
            w.writerow(row)
            sys.stdout.flush()
