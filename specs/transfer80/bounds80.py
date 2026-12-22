"""Independent lower bounds using the original matrices loaded by HiGHS."""

from fractions import Fraction as F
import gzip
import json
import highspy as hs
import numpy as np
from ortools.sat.python import cp_model
from run80 import HERE, source


def model(name):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(name))) == hs.HighsStatus.kOk
    h.ensureRowwise()
    lp = h.getLp()
    assert lp.sense_ == hs.ObjSense.kMinimize and lp.offset_ == 0
    a = lp.a_matrix_
    idx, val = a.index_, a.value_
    rows = [dict(zip(idx[i:j], val[i:j])) for i, j in zip(a.start_, a.start_[1:])]
    assert all(len(r) == j - i for r, i, j in zip(rows, a.start_, a.start_[1:]))
    return lp, rows


def cheaper(name, bound, scale):
    # Rebuild all original integer columns and rows, with no knowledge
    # of the decomposition or the projected truth tables.
    lp, rows = model(name)
    m = cp_model.CpModel()
    x = []
    for a, b, t in zip(lp.col_lower_, lp.col_upper_, lp.integrality_):
        assert a == int(a) and b == int(b) and t == hs.HighsVarType.kInteger
        x.append(m.new_int_var(int(a), int(b), ""))

    def integer(v):
        val = v * scale
        assert abs(F(v) * scale - round(val)) <= F(1, 10**8)
        return round(val)

    upper = lp.col_upper_
    assert min(lp.col_lower_) >= 0
    for lo, hi, r in zip(lp.row_lower_, lp.row_upper_, rows):
        # Total scaled rounding error < 1, including the bound. A
        # violated integer inequality would need at least one unit.
        assert 1 + sum(int(upper[j]) for j in r) < 10**8
        v = cp_model.LinearExpr.weighted_sum(
            [x[j] for j in r], [integer(a) for a in r.values()]
        )
        if np.isfinite(lo):
            m.add(v >= integer(lo))
        if np.isfinite(hi):
            m.add(v <= integer(hi))
    costs = [int(v) for v in lp.col_cost_]
    assert np.array_equal(costs, lp.col_cost_)
    m.add(cp_model.LinearExpr.weighted_sum(x, costs) < bound)
    s = cp_model.CpSolver()
    s.parameters.num_search_workers = 1
    s.parameters.max_time_in_seconds = 90
    status = s.solve(m)
    print(name, "cheaper than", bound, s.status_name(status), flush=True)
    assert status == cp_model.INFEASIBLE
    return bound


def zero():
    lp, _ = model("cbs-cta")
    assert min(lp.col_lower_) >= 0 and min(lp.col_cost_) >= 0
    return 0


def cuts():
    # Verify every required inequality before reasoning about the graph.
    lp, rows = model("graph20-20-1rand")
    assert all(t == hs.HighsVarType.kInteger for t in lp.integrality_)
    assert min(lp.col_lower_) >= 0 and max(lp.col_upper_) <= 1
    col = lp.col_names_
    assert {v: a for v, a in zip(col, lp.col_cost_) if a} == {
        f"x#{i}": -1 for i in range(37)
    }
    records = {
        (lo, hi, frozenset((col[j], a) for j, a in row.items()))
        for row, lo, hi in zip(rows, lp.row_lower_, lp.row_upper_)
    }

    def check(lo, hi, r):
        assert (lo, hi, frozenset(r.items())) in records

    edges = sorted(
        tuple(map(int, v.split("#")[1:])) for v in col if v.startswith("slack#")
    )
    assert len(set(edges)) == 37 and set(sum(edges, ())) == set(range(20))
    for i in range(37):
        check(-np.inf, 0, {f"x#{i}": 1, **{f"y#{i}#{u}#{v}": -1 for u, v in edges}})
    # A binary side assignment is encoded directly as an integer. All
    # crossing masks are computed in parallel, holding vertex 19 fixed.
    assignments = np.arange(1, 1 << 19, dtype=np.uint64)
    masks = np.zeros_like(assignments)
    for k, (u, v) in enumerate(edges):
        check(1, 1, {f"slack#{u}#{v}": 1, **{f"y#{i}#{u}#{v}": 1 for i in range(37)}})
        for i in range(37):
            a, b, c = f"u#{i}#{u}", f"u#{i}#{v}", f"y#{i}#{u}#{v}"
            check(0, np.inf, {a: 1, b: -1, c: 1})
            check(0, np.inf, {a: -1, b: 1, c: 1})
            check(-np.inf, 0, {a: -1, b: -1, c: 1})
            check(-np.inf, 2, {a: 1, b: 1, c: 1})
        masks |= (((assignments >> u) ^ (assignments >> v)) & 1) << k
    assert np.all(masks)
    # For a residual family, union cardinality divided by the number
    # still needed bounds the smallest member of any completion.
    sizes = np.bitwise_count(masks)
    order = sizes.argsort()
    candidates = masks[order]
    sizes = sizes[order]

    def exists(items, weights, need):
        if len(items) < need:
            return False
        if need == 1:
            return True
        budget = int(np.bitwise_or.reduce(items)).bit_count()
        if int(weights[:need].sum()) > budget:
            return False
        for i in range(weights.searchsorted(budget // need, side="right")):
            keep = (items[i + 1 :] & items[i]) == 0
            if exists(items[i + 1 :][keep], weights[i + 1 :][keep], need - 1):
                return True
        return False

    assert not exists(candidates, sizes, 10)
    print("No ten disjoint cuts among", len(candidates), "anchored partitions")
    return -9


PRODUCTION = "cmflsp50-24-8-8"


def price(y):
    lp, rows = model(PRODUCTION)
    assert len(y) == len(rows) and min(lp.col_lower_) == 0 and max(lp.col_upper_) == 1
    assert all(v == 0 for v in lp.col_lower_) and all(v == 1 for v in lp.col_upper_)
    value = F(0)
    reduced = list(map(F, lp.col_cost_))
    for a, b, r, w in zip(lp.row_lower_, lp.row_upper_, rows, y):
        if w == 0:
            continue
        v = F(w)
        value += v * F(a if v > 0 else b)
        for j, c in r.items():
            reduced[j] -= F(c) * v
    value += sum(min(0, v) for v in reduced)
    return value


def verify():
    y = json.loads(gzip.decompress((HERE / "prices.json.gz").read_bytes()))
    b = price(y)
    print("Production row prices replayed with exact rationals", float(b))
    return {
        "graph20-20-1rand": cuts(),
        "cbs-cta": zero(),
        "bnatt400": cheaper("bnatt400", 1, 1000),
        "30n20b8": cheaper("30n20b8", 302, 1),
        PRODUCTION: b,
    }


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    verify()
