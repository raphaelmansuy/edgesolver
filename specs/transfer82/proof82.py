"""Independent integer replay and continuous reoptimization after exact integer fixing."""

import csv
import gzip
import json
from fractions import Fraction as F
import highspy as hs
import numpy as np
from run82 import HERE, source


def read(name):
    h = hs.Highs()
    h.silent()
    h.setOptionValue("threads", 1)
    assert h.readModel(str(source(name))) != hs.HighsStatus.kError
    h.ensureRowwise()
    lp = h.getLp()
    assert lp.sense_ == hs.ObjSense.kMinimize
    return h, lp


def integer_replay(name, runs):
    _, p = read(name)
    assert (
        all(t == hs.HighsVarType.kInteger for t in p.integrality_)
        and len(p.integrality_) == p.num_col_
    )
    a = p.a_matrix_
    starts, cols, vals = a.start_, a.index_, a.value_
    assert all(int(v) == v for v in vals)
    vals = list(map(int, vals))
    idx = list(map(int, cols))
    costs = list(map(F, p.col_cost_))
    lower, upper = p.row_lower_, p.row_upper_
    lo, hi = p.col_lower_, p.col_upper_
    floor = F(p.offset_) + sum(
        c * F(lo[j] if c > 0 else hi[j]) for j, c in enumerate(costs) if c
    )
    exact = []
    for r, point in runs:
        x = [round(point.get(j, 0)) for j in p.col_names_]
        assert all(low <= v <= high for v, low, high in zip(x, lo, hi))
        for i, (s, t) in enumerate(zip(starts, starts[1:])):
            z = sum(vals[k] * x[idx[k]] for k in range(s, t))
            assert lower[i] <= z <= upper[i], (name, i)
        cost = F(p.offset_) + sum(c * v for c, v in zip(costs, x))
        assert cost == F(r["primal"]), (name, cost)
        if r["status"] == "Optimal":
            assert F(r["dual"]) == cost == floor
        exact.append(float(cost))
    print(name, "box floor", floor, "checked objectives", exact)


def recourse(name, runs):
    h, p = read(name)
    ints = np.flatnonzero(
        [t == hs.HighsVarType.kInteger for t in p.integrality_]
    ).astype(np.int32)
    assert (
        h.changeColsIntegrality(len(ints), ints, np.zeros(len(ints), dtype=np.uint8))
        == hs.HighsStatus.kOk
    )
    checked = []
    for r, point in runs:
        x = np.array([point.get(j, 0.0) for j in p.col_names_])
        fixed = np.rint(x[ints])
        assert np.max(np.abs(fixed - x[ints])) <= 1e-6
        assert np.all(fixed >= np.array(p.col_lower_)[ints]) and np.all(
            fixed <= np.array(p.col_upper_)[ints]
        )
        assert h.changeColsBounds(len(ints), ints, fixed, fixed) == hs.HighsStatus.kOk
        h.run()
        assert h.getModelStatus() == hs.HighsModelStatus.kOptimal, (name, r)
        original = float(r["primal"])
        z = h.getObjectiveValue()
        checked.append((round(original, 6), round(z, 6)))
    print(name, "reported and reoptimized after fixing integers", checked)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    points = json.loads(gzip.decompress((HERE / "points.json.gz").read_bytes()))
    rows = list(csv.DictReader((HERE / "edge.csv").open()))
    for n in (
        "decomp2",
        "nursesched-sprint02",
        "rococoB10-011000",
        "mcsched",
        "exp-1-500-5-5",
        "uccase9",
        "traininstance2",
        "sing44",
    ):
        g = [
            (r, points[f"transfer82-{r['tag']}-{n}-{r['budget']}-{r['seed']}-edge"])
            for r in rows
            if r["instance"] == n and r["primal"]
        ]
        if n in ("decomp2", "nursesched-sprint02", "rococoB10-011000"):
            integer_replay(n, g)
        else:
            recourse(n, g)
