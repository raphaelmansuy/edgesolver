"""Independent, instance-specific checks on the two integer MPS files."""

import itertools
import json
import math
import subprocess
import sys
from collections import Counter
from pathlib import Path

import highspy as hs
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "roadmap"))
from campaign import digest, linear_models


def matrix(model):
    model.ensureRowwise()
    lp = model.getLp()
    a = lp.a_matrix_
    assert lp.offset_ == 0 and lp.sense_ == hs.ObjSense.kMinimize
    assert all(
        v == int(v)
        for v in itertools.chain(a.value_, lp.col_cost_, lp.col_upper_, lp.col_lower_)
    )
    ptr, ix, val = a.start_, a.index_, a.value_
    rows = []
    for k in range(lp.num_row_):
        terms = {int(ix[t]): int(val[t]) for t in range(ptr[k], ptr[k + 1])}
        assert len(terms) == ptr[k + 1] - ptr[k]
        rows.append((lp.row_lower_[k], terms, lp.row_upper_[k]))
    return lp, rows


def assignment(model):
    lp, rows = matrix(model)
    assert (lp.num_col_, lp.num_row_) == (4150, 1820)
    assert all(
        lower == 0 and upper == 1 for lower, upper in zip(lp.col_lower_, lp.col_upper_)
    )
    for i in range(10):
        for k, cols in [(i, range(10 * i, 10 * i + 10)), (i + 10, range(i, 100, 10))]:
            assert rows[k] == (1, dict.fromkeys(cols, 1), 1)
    # Read the four sets of marginals in file order. Every anchor has
    # nine other facilities and nine other locations to account for.
    ends = [set() for _ in range(lp.num_col_)]
    for k, (lower, terms, upper) in enumerate(rows[20:]):
        a = k // 18
        assert lower == upper == 0 and terms[a] == -1 and len(terms) == 10
        for j, v in terms.items():
            if j != a:
                assert j >= 100 and v == 1
                ends[j].add(a)
    assert len({frozenset(pair) for pair in ends[100:]}) == 4050
    assert all(abs(c) < 10**9 for c in lp.col_cost_)
    cost = np.zeros((100, 100), dtype=np.int64)
    for j in range(100, lp.num_col_):
        a, b = sorted(ends[j])
        assert a // 10 != b // 10 and a % 10 != b % 10
        cost[a, b] = int(lp.col_cost_[j])
    for k, (_, terms, _) in enumerate(rows[20:]):
        a = k // 18
        alternatives = [(ends[j] - {a}).pop() for j in terms if j != a]
        assert len(set(alternatives)) == 9
        assert any(
            len({b // 10 if by_row else b % 10 for b in alternatives}) == 1
            for by_row in (True, False)
        )
    # No pruning. Evaluate all permutations in bounded batches.
    perms = itertools.permutations(range(10))
    best, count = math.inf, 0
    while batch := list(itertools.islice(perms, 32768)):
        x = np.asarray(batch) + 10 * np.arange(10)
        val = np.asarray(lp.col_cost_, dtype=np.int64)[x].sum(axis=1)
        for i, j in itertools.combinations(range(10), 2):
            val += cost[x[:, i], x[:, j]]
        count += len(batch)
        best = min(best, int(val.min()))
    assert count == math.factorial(10)
    return dict(permutations=count, minimum=best)


def inventory(model, saved=None):
    lp, rows = matrix(model)
    assert (lp.num_col_, lp.num_row_) == (3255, 3705)
    assert all(lower == 0 for lower in lp.col_lower_)
    arcs = {
        frozenset(a.items()) for lower, a, upper in rows if lower == 0 and len(a) == 2
    }
    cuts = 0

    def add(b, terms):
        nonlocal cuts
        if b % 10:
            rhs = ((b // 10) + 1) * (b % 10)
            args = [(j, c) for j, c in terms.items() if c]
            cols, vals = zip(*args)
            assert (
                model.addRow(rhs, math.inf, len(cols), cols, vals) == hs.HighsStatus.kOk
            )
            cuts += 1

    for k in range(105):
        i, t = divmod(k, 21)
        cols = [630 * i + 42 * j + 2 * t for j in range(15)]
        slack = 3150 + k
        L, D = -int(rows[315 + k][0]), -int(rows[420 + k][2])
        weights = {j: -rows[315 + k][1][j] for j in cols}
        assert set(weights.values()) == {1, 10, 20}
        demand, supply = {}, {slack: 1}
        use, carry = Counter(), Counter()
        for j, w in weights.items():
            demand[j], demand[j + 1], supply[j] = -w, w, -w
            if t:
                supply[j - 1] = w
            for r in [j + 1, j - 1] if t else [j + 1]:
                assert frozenset([(j, 1), (r, -1)]) in arcs
            # For unit items the net rounding charges x - previous.
            # For packs it charges only the change in stock.
            v = 1 if w == 1 else (D % 10) * (w // 10)
            use[j], use[j + 1] = v, -v
            v = 1 if w == 1 else ((L - D) % 10) * (w // 10)
            carry[j if w == 1 else j + 1] += v
            if t:
                carry[j - 1] -= v
        assert rows[315 + k] == (-L, supply, -L)
        assert rows[420 + k] == (-math.inf, demand, -D)
        assert rows[525 + k] == (-D, demand | {slack: 1}, math.inf)
        add(D, use)
        add(L - D, carry)

    # Stay in the original coordinates. Quantize a HiGHS dual, then
    # minimize its Lagrangian over the finite original box exactly.
    scale = 10**9
    if saved is None:
        model.setOptionValue("solve_relaxation", True)
        model.run()
        assert model.getModelStatus() == hs.HighsModelStatus.kOptimal
        dual = [round(float(y) * scale) for y in model.getSolution().row_dual]
        relaxation = model.getObjectiveValue()
    else:
        dual = [saved["multipliers"].get(str(i), 0) for i in range(model.getNumRow())]
        assert all(type(v) is int for v in dual)
        relaxation = saved["relaxation"]
    aug, rows = matrix(model)
    rc = [int(c) * scale for c in aug.col_cost_]
    bound = 0
    for a, (lower, terms, upper) in zip(dual, rows, strict=True):
        if not a:
            continue
        rhs = lower if a > 0 else upper
        if not math.isfinite(rhs):
            continue
        assert rhs == int(rhs)
        bound += a * int(rhs)
        for j, v in terms.items():
            rc[j] -= a * v
    bound += sum(min(0, r) * int(upper) for r, upper in zip(rc, lp.col_upper_))
    return dict(
        added=cuts,
        relaxation=relaxation,
        multipliers={str(i): a for i, a in enumerate(dual) if a},
        numerator=bound,
        denominator=scale,
        integer_bound=-(-bound // scale),
    )


def verify(binary=None):
    replay = binary is None
    saved = (
        json.loads(Path(__file__).with_name("witness.json").read_text())
        if replay
        else {}
    )
    results = dict(binary=saved["binary"] if replay else digest(binary))
    for name, check in [("qap10", assignment), ("neos-3024952-loue", inventory)]:
        model = hs.Highs()
        model.silent()
        path = linear_models()[name]
        assert model.readModel(str(path)) == hs.HighsStatus.kOk
        lp, rows = matrix(model)
        assert len(lp.integrality_) == lp.num_col_
        assert all(t == hs.HighsVarType.kInteger for t in lp.integrality_)
        report = (
            inventory(model, saved.get(name)) if check is inventory else check(model)
        )
        report.update(sha256=digest(path), rows=len(rows), runs=[])
        for seed in (0, 1):
            if replay:
                run = saved[name]["runs"][seed]
                values = [run["nonzero"].get(str(j), 0) for j in range(lp.num_col_)]
                objective = run["objective"]
                lb = run["bound"]
            else:
                out = json.loads(
                    subprocess.check_output(
                        [binary, path, "hxTimeLimit=2", f"hxSeed={seed}"], timeout=20
                    )
                )
                values = [out["decisions"][j] for j in lp.col_names_]
                objective = out["objective"]
                lb = out["dual_bound"]
                if name == "qap10":
                    assert out["status"] == "Optimal"
            assert all(
                x == int(x) and lower <= x <= upper
                for x, lower, upper in zip(values, lp.col_lower_, lp.col_upper_)
            )
            x = list(map(int, values))
            assert all(
                lower <= sum(v * x[j] for j, v in a.items()) <= upper
                for lower, a, upper in rows
            )
            z = sum(int(c) * v for c, v in zip(lp.col_cost_, x))
            assert z == objective
            assert lb <= report.get("integer_bound", report.get("minimum"))
            if name == "qap10":
                assert z == lb == report["minimum"]
            report["runs"].append(
                dict(
                    seed=seed,
                    objective=z,
                    bound=lb,
                    nonzero={str(j): v for j, v in enumerate(x) if v},
                )
            )
        results[name] = report
    if replay:
        assert results == saved
    return results


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    if sys.argv[1:] == ["--replay"]:
        verify()
        print("All integer assignments, constraints and bounds verified")
    else:
        print(json.dumps(verify(Path(sys.argv[1])), indent=2))
