"""Independent checks on the original MPS using integer arithmetic and independent solvers."""

import itertools
import json
import math
from pathlib import Path
import sys
import highspy as hs
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "residual"))
from check_bounds import branches, digest, linear_models  # noqa: E402


def matrix(h):
    h.ensureRowwise()
    lp = h.getLp()
    assert lp.offset_ == 0 and lp.sense_ == hs.ObjSense.kMinimize
    a = lp.a_matrix_
    start, idx, val = a.start_, a.index_, a.value_

    def row(i):
        return [(int(idx[k]), float(val[k])) for k in range(start[i], start[i + 1])]

    return lp, row


def binaries(lp):
    return {
        j
        for j, (t, lower, upper) in enumerate(
            zip(lp.integrality_, lp.col_lower_, lp.col_upper_)
        )
        if t == hs.HighsVarType.kInteger and lower == 0 and upper == 1
    }


def cube(h):
    lp, row = matrix(h)
    binary = binaries(lp)
    n = lp.num_col_
    assert all(j in binary and c == -1 for j, c in enumerate(lp.col_cost_))
    neighborhoods = [0] * n
    for i, b in enumerate(lp.row_upper_):
        assert b == 1
        for j, w in row(i):
            assert w == 1
            neighborhoods[j] |= 1 << i
    # In the length-ten code, two radius-two balls with centers one
    # or two bits apart have 20 common words. Use that only to propose labels.
    graph = [
        [k for k, b in enumerate(neighborhoods) if (a & b).bit_count() == 20]
        for a in neighborhoods
    ]

    def levels(j):
        d = [n] * n
        d[j] = 0
        queue = [j]
        for i in queue:
            for k in graph[i]:
                if d[k] == n:
                    queue.append(k)
                    d[k] = d[i] + 1
        return np.array(d)

    origin = levels(0)
    labels = np.stack(
        [levels(j) + origin > 5 for j in np.flatnonzero(origin == 5)], axis=1
    )
    assert labels.shape == (n, 11)
    words = [int("".join(map(str, r)), 2) for r in labels.astype(int)]
    d = min(
        (words[i] ^ words[j]).bit_count()
        for i in range(n)
        for j in range(i)
        if not neighborhoods[i] & neighborhoods[j]
    )
    assert d == 6
    return dict(columns=n, width=11, distance=d, lower=-(2 * d // (2 * d - 11)))


def glass(h):
    lp, row = matrix(h)
    binary = binaries(lp)
    assert (
        min(lp.col_lower_) >= 0
        and min(lp.col_cost_) >= 0
        and lp.col_cost_[9] == 1000000
    )
    assert all(j in binary for j in range(20, lp.num_col_))
    # Outward integer intervals enclose real coordinates. Include only
    # lower rows, and test the threshold 1100 independently of native trials.
    bounds = [
        list(map(int, lp.col_lower_[:20])),
        [1100 if j < 10 else int(v) for j, v in enumerate(lp.col_upper_[:20])],
    ]
    assert all(int(v) == v for v in lp.col_upper_[10:20])
    groups = []
    guarded = {None: []}
    for i, b in enumerate(lp.row_lower_):
        if not math.isfinite(b):
            continue
        a = row(i)
        if b == 1 and all(j >= 20 and v == 1 for j, v in a):
            groups.append([j for j, v in a])
            continue
        # Nonnegative variables allow rounding all scaled coefficients
        # up, and the lower requirement down, to relax each inequality.
        a = [(j, math.ceil(w * 2**30)) for j, w in a]
        b = math.floor(b * 2**30)
        indicators = [(j, int(v)) for j, v in a if j >= 20]
        if len(indicators) > 1:
            continue
        gate, delta = indicators[0] if indicators else (None, 0)
        guarded.setdefault(gate, []).append(
            ([(j, int(v)) for j, v in a if j < 20], int(b) - delta)
        )
    # Rows 0..8 give x_i <= x_9. All other coordinates have explicit caps.
    for i in range(9):
        assert dict(row(i)) == {i: -1, 9: 1} and lp.row_lower_[i] >= 0
    count = 0

    def proof(box, active, rest):
        nonlocal count
        count += 1
        lo, hi = box
        for _ in range(100):
            changed = False
            for a, rhs in active:
                excess = sum(v * box[v > 0][j] for j, v in a) - rhs
                if excess < 0:
                    return
                for j, v in a:
                    if v > 0:
                        val = hi[j] - (excess + v - 1) // v
                        if val > lo[j]:
                            lo[j] = val
                            changed = True
                    if v < 0:
                        val = lo[j] + (excess - v - 1) // (-v)
                        if val < hi[j]:
                            hi[j] = val
                            changed = True
            if not changed:
                break
        possible = [
            [
                j
                for j in g
                if all(sum(v * box[v > 0][k] for k, v in a) >= b for a, b in guarded[j])
            ]
            for g in rest
        ]
        assert possible
        group = min(possible, key=len)
        possible.remove(group)
        for j in group:
            proof([lo.copy(), hi.copy()], active + guarded[j], possible)

    proof(bounds, guarded[None], groups)
    return dict(boxes=count, lower=1100000000)


def partition(h):
    lp, row = matrix(h)
    binary = binaries(lp)
    assert all(j in binary for j in range(lp.num_col_))
    assert all(b == 1 for b in lp.row_upper_)
    sets = [set(dict(row(i))) for i in range(lp.num_row_)]
    assert all(w == 1 for i in range(lp.num_row_) for j, w in row(i))
    triples = [
        list(a & b | a & c | b & c) for a, b, c in itertools.combinations(sets, 3)
    ]
    h.setOptionValue("solve_relaxation", True)
    for _ in range(20):
        h.run()
        assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
        if h.getObjectiveValue() > 822.15:
            break
        x = h.getSolution().col_value
        for v, idx in sorted(
            ((sum(x[j] for j in idx), idx) for idx in triples), reverse=True
        )[:12]:
            if v > 1 + 1e-7:
                h.addRow(-math.inf, 1, len(idx), idx, [1.0] * len(idx))
    return dict(lower=h.getObjectiveValue(), rows=h.getNumRow())


def patterns(h):
    lp, row = matrix(h)
    binary = binaries(lp)
    h.setOptionValue("solve_relaxation", True)
    subsets = (np.arange(1 << 17)[:, None] >> np.arange(17)) & 1
    models = []
    for i in range(100, 110):
        cols, w = zip(*row(i))
        assert all(j in binary for j in cols) and min(w) > 0 and max(w) < 1e6
        a = subsets[subsets @ w <= lp.row_upper_[i] + 1e-6]
        t = hs.Highs()
        t.silent()
        t.setOptionValue("threads", 1)
        t.addVars(17, np.zeros(17), np.ones(17))
        _, indices = a.nonzero()
        counts = a.sum(1)
        t.addRows(
            len(a),
            np.full(len(a), -math.inf),
            np.ones(len(a)),
            len(indices),
            counts.cumsum() - counts,
            indices,
            np.ones(len(indices)),
        )
        models.append((np.array(cols), t, a))
    for _ in range(80):
        h.run()
        assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
        if h.getObjectiveValue() > 6720.55:
            break
        x = np.array(h.getSolution().col_value)
        for cols, t, a in models:
            t.changeColsCost(17, np.arange(17), -x[cols])
            t.run()
            c = np.array(t.getSolution().col_value)
            b = (a @ c).max()
            if c @ x[cols] > b + 1e-7:
                h.addRow(-math.inf, b, 17, cols, c)
    return dict(lower=h.getObjectiveValue(), rows=h.getNumRow())


def longer(h, target):
    h.setOptionValue("time_limit", 120.0)
    h.setOptionValue("mip_rel_gap", 0.0)

    def stop(evt):
        if evt.data_out.mip_dual_bound >= target:
            evt.interrupt()

    h.cbMipInterrupt += stop
    h.run()
    return dict(nodes=h.getInfo().mip_node_count, lower=h.getInfo().mip_dual_bound)


def scip_bound(path):
    from pyscipopt import Model

    m = Model()
    m.hideOutput()
    m.readProblem(str(path))
    m.setIntParam("parallel/maxnthreads", 1)
    m.setRealParam("limits/time", 60.0)
    m.optimize()
    return dict(lower=m.getDualbound(), incumbent=m.getObjVal(), nodes=m.getNNodes())


if __name__ == "__main__":
    checks = {
        "cod105": cube,
        "glass4": glass,
        "eil33-2": partition,
        "binkar10_1": patterns,
        "gmu-35-40": lambda h: branches(h, False),
        "pg5_34": lambda h: branches(h, True),
        "gen-ip002": lambda h: longer(h, -4825),
        "neos-3083819-nubu": lambda h: longer(h, 6306580),
    }
    results = {}
    for name, check in checks.items():
        if len(sys.argv) > 1 and name not in sys.argv:
            continue
        print(name, file=sys.stderr, flush=True)
        h = hs.Highs()
        h.silent()
        h.setOptionValue("threads", 1)
        path = linear_models()[name]
        assert h.readModel(str(path)) == hs.HighsStatus.kOk
        results[name] = check(h) | dict(sha256=digest(path))
        if name == "gen-ip002":
            # The longer no-deadline replay gives a stronger native bound
            # than the 2s run. Cross-check with a second independent tree.
            extra = scip_bound(path)
            results[name]["highs_lower"] = results[name]["lower"]
            results[name]["scip"] = extra
            results[name]["lower"] = max(results[name]["lower"], extra["lower"])
        print(results[name], file=sys.stderr, flush=True)
    print(json.dumps(results, indent=2))
