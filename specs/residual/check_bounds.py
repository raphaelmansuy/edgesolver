"""Independent checks of four lower bounds. Run from the repository root."""

import csv
import heapq
import json
import math
import sys
from pathlib import Path

import highspy as hs

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "prices"))
from verify import digest, linear_models, matrix  # noqa: E402


def transportation(model):
    """Replay an independent set of integer amount prices on the pinned MPS."""
    lp, row = matrix(model)
    with (HERE / "prices.csv").open() as f:
        prices = [list(map(int, line)) for line in csv.reader(f)]
    n = 14 * 18
    assert lp.num_col_ == 2 * n and len(prices) == n
    assert min(lp.col_lower_) >= 0
    cost = lp.col_cost_
    assert all(c >= 0 and c.is_integer() for c in cost)
    for j, p in enumerate(prices):
        assert lp.integrality_[j] == hs.HighsVarType.kInteger and lp.col_upper_[j] == 1
        assert lp.row_lower_[32 + j] == 0 and dict(row(32 + j)) == {
            j: len(p),
            n + j: -1,
        }
    value = 0
    for i in range(32):
        js = range(18 * i, 18 * i + 18) if i < 14 else range(i - 14, n, 18)
        assert dict(row(i)) == {n + j: 1 for j in js}
        demand = int(lp.row_lower_[i])
        assert demand == lp.row_lower_[i] == lp.row_upper_[i]
        dp = {0: 0}
        for j in js:
            options = [0] + [
                512 * (int(cost[j]) + k * int(cost[n + j])) + (v if i < 14 else -v)
                for k, v in enumerate(prices[j], 1)
            ]
            after = {}
            for a, prefix in dp.items():
                for k, charge in enumerate(options[: demand - a + 1]):
                    total = prefix + charge
                    after[a + k] = min(total, after.get(a + k, total))
            dp = after
        value += dp[demand]
    return dict(numerator=value, denominator=1024, lower=-(-value // 1024))


def branches(model, activation):
    """Best-first binary splits with independent HiGHS LP relaxations."""
    lp, row = matrix(model)
    priority = {}
    if activation:
        for i in range(100):
            upper = dict(row(125 + i))
            assert lp.row_upper_[125 + i] == 0 and upper.pop(i) < 0
            assert lp.integrality_[i] == hs.HighsVarType.kInteger
            for j, w in upper.items():
                assert w > 0 and lp.col_lower_[j] == 0 and lp.col_upper_[j] == 1
                model.addRow(-math.inf, 0.0, 2, [i, j], [-1.0, 1.0])
    else:
        for i in range(90, 95):
            for j, _ in row(i):
                priority[j] = -i
    model.setOptionValue("solve_relaxation", True)
    model.setOptionValue("presolve", "off")
    binaries = [
        j for j, t in enumerate(lp.integrality_) if t == hs.HighsVarType.kInteger
    ]
    assert all(lp.col_lower_[j] == 0 and lp.col_upper_[j] == 1 for j in binaries)
    queue = []
    incumbent = math.inf
    counter = 0

    def push(path, basis=None):
        nonlocal counter, incumbent
        for j, v in path:
            model.changeColBounds(j, v, v)
        if basis is not None:
            model.setBasis(basis)
        model.run()
        counter += 1
        if model.getModelStatus() != hs.HighsModelStatus.kInfeasible:
            assert model.getModelStatus() == hs.HighsModelStatus.kOptimal
            x = model.getSolution().col_value
            lower = model.getObjectiveValue()
            frac = [j for j in binaries if 1e-7 < x[j] < 1 - 1e-7]
            if not frac:
                incumbent = min(incumbent, lower)
            else:
                column = max(
                    frac, key=lambda j: (priority.get(j, -99), min(x[j], 1 - x[j]))
                )
                heapq.heappush(queue, (lower, counter, path, column, model.getBasis()))
        for j, _ in path:
            model.changeColBounds(j, 0.0, 1.0)

    push([])
    for _ in range(24 if activation else 1500):
        if not queue or queue[0][0] >= incumbent:
            break
        _, _, path, column, basis = heapq.heappop(queue)
        for v in (0, 1):
            push(path + [(column, v)], basis)
    return dict(
        lp_solves=counter, lower=min(incumbent, queue[0][0] if queue else math.inf)
    )


def integer(model):
    model.setOptionValue("time_limit", 60.0)

    def check(evt):
        if evt.data_out.mip_dual_bound >= 6305000:
            evt.interrupt()

    model.cbMipInterrupt += check
    model.run()
    return dict(
        nodes=model.getInfo().mip_node_count, lower=model.getInfo().mip_dual_bound
    )


def verify():
    results = {}
    for name, check in [
        ("ran14x18-disj-8", transportation),
        ("gmu-35-40", lambda h: branches(h, False)),
        ("pg5_34", lambda h: branches(h, True)),
        ("neos-3083819-nubu", integer),
    ]:
        model = hs.Highs()
        model.silent()
        model.setOptionValue("threads", 1)
        path = linear_models()[name]
        assert model.readModel(str(path)) == hs.HighsStatus.kOk
        result = check(model)
        result["sha256"] = digest(path)
        for seed in "01":
            with (HERE / f"isolated{seed}.csv").open() as f:
                r = next(r for r in csv.DictReader(f) if r["instance"] == name)
            assert r["sha256"] == result["sha256"]
            assert (
                math.isfinite(result["lower"])
                and result["lower"] >= float(r["isolated_lb"]) - 1e-6
            )
        results[name] = result
    return results


if __name__ == "__main__":
    print(json.dumps(verify(), indent=2))
