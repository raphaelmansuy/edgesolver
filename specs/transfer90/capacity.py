"""Lower bound from an integer count of large trucks and a capacity budget."""

from fractions import Fraction as Q
from collections import defaultdict
import csv
import math
import highspy as hs
from bench90 import HERE, bench, source


def capacity(p):
    assert p.offset_ == 0 and p.sense_ == hs.ObjSense.kMinimize
    assert all(t == hs.HighsVarType.kInteger for t in p.integrality_)
    assert all(lx >= 0 for lx in p.col_lower_)
    demands = {
        i: Q(float(v)) for i, v in enumerate(p.row_lower_) if math.isfinite(v) and v > 0
    }
    largest = max(demands, key=demands.get)
    others = sorted((d for i, d in demands.items() if i != largest), reverse=True)
    trucks = defaultdict(list)
    a = p.a_matrix_
    ptr, idx, val = a.start_, a.index_, a.value_
    assert a.format_ == hs.MatrixFormat.kColwise
    for j, c in enumerate(p.col_cost_):
        col = {idx[k]: Q(float(val[k])) for k in range(ptr[j], ptr[j + 1])}
        assert len(col) == 2 == ptr[j + 1] - ptr[j]
        demand = [i for i in col if math.isfinite(p.row_lower_[i])]
        assert len(demand) == 1
        i = demand[0]
        (r,) = col.keys() - {i}
        assert col[i] > 0 and col[r] == 1 and c >= 0
        trucks[r].append((i, col[i], Q(float(c))))
    limits = {r: math.floor(p.row_upper_[r]) for r in trucks}
    assert min(limits.values()) >= 0
    # Drop all small paid truck availability constraints. Pool the
    # maximum possible contribution of free fleets across destinations.
    free = {r for r, items in trucks.items() if any(c == 0 for _, _, c in items)}
    budget = sum(limits[r] * max(q for _, q, _ in trucks[r]) for r in free)
    big = max(trucks.keys() - free, key=lambda r: max(q for _, q, _ in trucks[r]))
    small = [
        (q, c)
        for r, items in trucks.items()
        if r not in free and r != big
        for _, q, c in items
    ]
    capacity = max(q for q, _ in small)
    price = min(c for _, c in small)
    size = max(q for i, q, _ in trucks[big] if i == largest)
    main = min(c for i, _, c in trucks[big] if i == largest)
    secondary = min(c for i, _, c in trucks[big] if i != largest)
    bounds = []
    for x in range(limits[big] + 1):
        for y in range(limits[big] - x + 1):
            # Even granting y other destinations their entire demand,
            # all remaining work must fit the free and small trucks.
            need = max(0, demands[largest] - x * size) + sum(others[y:]) - budget
            bounds.append(
                x * main + y * secondary + max(0, math.ceil(need / capacity)) * price
            )
    print(len(bounds), "cases, free capacity", budget, "lower", min(bounds))
    return min(bounds)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    path = source("gt2")
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) != hs.HighsStatus.kError
    lower = capacity(h.getLp())
    for folder in [HERE / "trial", HERE / "middle", HERE, HERE / "paired"]:
        rows = [
            r
            for r in csv.DictReader((folder / "runs.csv").open())
            if r["tag"] == "edge" and r["instance"] == "gt2"
        ]
        assert len(rows) == 3 and all(
            r["sha256"] == bench.digest(path) and Q(r["dual"]) <= lower for r in rows
        )
        print(folder.name, "covers", len(rows), "bounds")
