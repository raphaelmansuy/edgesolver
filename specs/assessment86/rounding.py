"""Stress-test directly using rounded integer decisions, then fix and reoptimize."""

import csv
import gzip
import json
import math
import sys
import highspy as hs
import numpy as np
from bench import HERE, source
from run import check_lp


def audit(r, points):
    n = r["instance"]
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(n))) != hs.HighsStatus.kError
    lp = h.getLp()
    idx = np.asarray(
        [j for j, t in enumerate(lp.integrality_) if t == hs.HighsVarType.kInteger],
        dtype=np.int32,
    )
    s = points[f"assess86-cold-{n}-{r['budget']}-0-{r['solver']}"]
    x = np.array([s.get(j, 0.0) for j in lp.col_names_], dtype=float)
    orig = check_lp(lp, x, float(r["primal"]))
    delta = max(abs(x[idx] - np.rint(x[idx])), default=0)
    x[idx] = np.rint(x[idx])
    rounded = check_lp(lp, x, lp.offset_ + math.fsum(x * lp.col_cost_))
    assert h.changeColsBounds(len(idx), idx, x[idx], x[idx]) == hs.HighsStatus.kOk
    assert h.setOptionValue("solve_relaxation", True) == hs.HighsStatus.kOk
    h.run()
    state = h.modelStatusToString(h.getModelStatus())
    cost = err = None
    if state == "Optimal":
        cost = h.getObjectiveValue()
        err = check_lp(lp, np.asarray(h.getSolution().col_value), cost)
    return [
        n,
        r["budget"],
        r["solver"],
        r["primal"],
        orig,
        delta,
        rounded,
        state,
        cost,
        err,
    ]


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    points = json.loads(gzip.decompress((HERE / "points.json.gz").read_bytes()))
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        "instance budget solver primal original_error integrality_error rounded_error fixed_status fixed_cost fixed_error".split()
    )
    for r in csv.DictReader((HERE / "runs.csv").open()):
        if r["primal"]:
            w.writerow(audit(r, points))
