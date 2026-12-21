"""Independently rule out both integral routing objectives below the witnesses."""

from pathlib import Path
from ortools.sat.python import cp_model
from pyscipopt import Model
from bounds import read
import highspy as hs
import math


def exact(v):
    assert int(v) == v
    return int(v)


def pipe():
    p, rows = read(
        "piperout-08",
        "4f2393fb47ebda389300cdcc3f787a3f96c9978705cd03e11aa316fe8442a721",
    )
    types = p.integrality_
    for j, t in enumerate(types):
        if t == hs.HighsVarType.kInteger:
            continue
        # Each continuous variable is a copy of a source integer.
        assert t == hs.HighsVarType.kContinuous and any(
            lo == u == 0
            and len(r) == 2
            and abs(r.get(j, 0)) == 1
            and any(
                types[k] == hs.HighsVarType.kInteger and v == -r[j]
                for k, v in r.items()
            )
            for lo, u, r in zip(p.row_lower_, p.row_upper_, rows)
        )
    m = cp_model.CpModel()
    x = [
        m.new_int_var(exact(lo), exact(u), name)
        for lo, u, name in zip(p.col_lower_, p.col_upper_, p.col_names_)
    ]
    for lo, u, r in zip(p.row_lower_, p.row_upper_, rows):
        a = sum(exact(v) * x[j] for j, v in r.items())
        if math.isfinite(lo):
            m.add(a >= exact(lo))
        if math.isfinite(u):
            m.add(a <= exact(u))
    m.add(sum(exact(v) * y for v, y in zip(p.col_cost_, x)) <= 125054)
    s = cp_model.CpSolver()
    s.parameters.num_search_workers = 1
    s.parameters.max_time_in_seconds = 90
    status = s.solve(m)
    print("piperout-08 at or below 125054", s.status_name(status))
    assert status == cp_model.INFEASIBLE


def modules():
    p, _ = read(
        "nu25-pr12", "c05644f79dc7a3b2475a5ebe9046a3954f902f774a9555467567eb72a22b917b"
    )
    assert len(p.integrality_) == len(p.col_cost_)
    assert all(t == hs.HighsVarType.kInteger for t in p.integrality_)
    assert all(exact(c) == c for c in p.col_cost_)
    m = Model()
    m.hideOutput()
    m.readProblem(str(Path("tmp/review69/nu25-pr12.mps")))
    m.addCons(m.getObjective() <= 53904)
    m.setRealParam("limits/time", 90.0)
    m.optimize()
    print("nu25-pr12 at or below 53904", m.getStatus())
    assert m.getStatus() == "infeasible"


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    pipe()
    modules()
