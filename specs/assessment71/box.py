"""Replay lower bounds by minimizing a linear Lagrangian over each column box."""

import csv
from fractions import Fraction
from functools import lru_cache
import json
import math
from pathlib import Path
import sys

import highspy as hs
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "assessment"))
from compare import digest  # noqa: E402


@lru_cache(maxsize=50000)
def q(x):
    return Fraction(str(float(x)))


def endpoint(value, lo, hi):
    if not value:
        return 0
    return value * q(lo if value > 0 else hi)


def lower_bound(lp, prices):
    """For l <= Ax <= u use min(y*b) + min((c-A'y)*x) plus offset."""
    assert lp.sense_ == hs.ObjSense.kMinimize
    a = lp.a_matrix_
    assert a.format_ == hs.MatrixFormat.kColwise
    y = [Fraction(0)] * lp.num_row_
    for i, value in prices.items():
        assert 0 <= int(i) < len(y)
        y[int(i)] = Fraction(value)
    ind, val = a.index_, a.value_
    starts = a.start_
    residual = [
        q(c) - sum(y[ind[k]] * q(val[k]) for k in range(left, right) if y[ind[k]])
        for c, left, right in zip(lp.col_cost_, starts, starts[1:])
    ]
    # Shrink towards zero just enough to give nonnegative reduced costs
    # on columns with no upper bound and strictly positive objective cost.
    scale = Fraction(1)
    for rc, c, hi in zip(residual, lp.col_cost_, lp.col_upper_):
        if math.isinf(hi) and rc < 0:
            assert c > 0
            scale = min(scale, q(c) / (q(c) - rc))
    value = q(lp.offset_)
    for v, lo, hi in zip(y, lp.row_lower_, lp.row_upper_):
        value += endpoint(scale * v, lo, hi)
    for rc, c, lo, hi in zip(residual, lp.col_cost_, lp.col_lower_, lp.col_upper_):
        value += endpoint(scale * rc + (1 - scale) * q(c), lo, hi)
    return value


def generate(h):
    assert h.setOptionValue("threads", 1) == hs.HighsStatus.kOk
    n = h.getNumCol()
    assert (
        h.changeColsIntegrality(
            n, np.arange(n, dtype=np.int32), np.zeros(n, dtype=np.uint8)
        )
        == hs.HighsStatus.kOk
    )
    h.run()
    assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
    # A tiny wrong-sign multiplier on a one-sided row makes the
    # Lagrangian unbounded. Project such multipliers to zero before export.
    lp = h.getLp()
    lo, hi = lp.row_lower_, lp.row_upper_
    return {
        str(i): str(v)
        for i, v in enumerate(h.getSolution().row_dual)
        if v and math.isfinite(lo[i] if v > 0 else hi[i])
    }


def run(pack):
    archive = HERE / "prices.json"
    records = {} if pack else json.loads(archive.read_text())
    with (HERE / "relax.csv").open() as f:
        targets = {
            r["instance"]: r
            for r in csv.DictReader(f)
            if float(r["edge_mip_dual_10s"]) < float(r["relaxation"]) - 1e-6
        }
    with (HERE / "results.csv").open() as f:
        rows = {
            r["instance"]: r
            for r in csv.DictReader(f)
            if r["solver"] == "edge" and r["budget"] == "10"
        }
    for name, t in targets.items():
        path = Path("tmp/71") / (name + ".mps")
        assert digest(path) == rows[name]["sha256"]
        assert t["edge_mip_dual_10s"] == rows[name]["dual"]
        h = hs.Highs()
        h.silent()
        assert h.readModel(str(path)) != hs.HighsStatus.kError
        lp = h.getLp()
        if pack:
            records[name] = generate(h)
        bound = lower_bound(lp, records[name])
        assert bound > Fraction(rows[name]["dual"])
        print(
            name,
            "reported",
            rows[name]["dual"],
            "box bound",
            float(bound),
            "exact",
            bound,
            flush=True,
        )
    assert len(targets) == 5 and records.keys() == targets.keys()
    if pack:
        archive.write_text(
            json.dumps(records, sort_keys=True, separators=(",", ":")) + "\n"
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    run("--pack" in sys.argv)
