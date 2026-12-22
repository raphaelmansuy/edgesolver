"""Separate combinatorial proof on HiGHS' original matrix plus exact integer replay."""

import csv
import gzip
import json
import math
import highspy as hs
from bench95 import HERE, LAYOUTS, PREFIX


def verify(path):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) != hs.HighsStatus.kError
    p = h.getLp()
    assert p.sense_ == hs.ObjSense.kMinimize and p.offset_ == 0
    (t,) = [j for j, c in enumerate(p.col_cost_) if c]
    assert p.col_cost_[t] == -1
    bits = set(range(p.num_col_)) - {t}
    assert all(
        p.col_lower_[j] == 0
        and p.col_upper_[j] == 1
        and p.integrality_[j] == hs.HighsVarType.kInteger
        for j in bits
    )
    rows = []
    capacity = 0
    demand = 0
    supply = set()
    consumers = set()
    for i in range(p.num_row_):
        indices, a = h.getRowEntries(i)[1:]
        assert all(float(v).is_integer() for v in a)
        row = {int(j): int(v) for j, v in zip(indices, a, strict=True)}
        rows.append(row)
        if t in row:
            assert p.row_lower_[i] == 0 and row[t] == -1
            gains = {j: v for j, v in row.items() if j != t}
            assert consumers.isdisjoint(gains) and min(gains.values()) > 0
            consumers.update(gains)
            # Strict improvement on 16 needs a gain of at least 17.
            total = 0
            for value in sorted(gains.values(), reverse=True):
                if total >= 17:
                    break
                demand += 1
                total += value
            assert total >= 17
        else:
            assert p.row_upper_[i] == 1 and set(row.values()) == {1}
            assert supply.isdisjoint(row)
            supply.update(row)
            capacity += 1
    assert consumers <= supply == bits and demand > capacity
    return p, rows, demand, capacity, t


if __name__ == "__main__":
    pts = json.loads(gzip.decompress((HERE / "points.json.gz").read_bytes()))
    data = list(csv.DictReader((HERE / "runs.csv").open()))
    for name, path in LAYOUTS.items():
        p, rows, demand, capacity, t = verify(path)
        lo, hi = p.row_lower_, p.row_upper_
        lower, upper = p.col_lower_, p.col_upper_
        count = 0
        for r in data:
            if r["instance"] != name or not r["primal"]:
                continue
            s = r["solver"]
            key = f"{PREFIX}-{s}-{name}-2-{r['seed']}-{'edge' if s == 'base' else s}"
            x = [round(pts[key].get(k, 0.0)) for k in p.col_names_]
            assert all(a <= z <= b for a, z, b in zip(lower, x, upper, strict=True))
            assert all(
                a <= sum(x[j] * v for j, v in row.items()) <= b
                for a, row, b in zip(lo, rows, hi, strict=True)
            )
            assert math.isclose(-x[t], float(r["primal"]), abs_tol=1e-6)
            assert x[t] <= 16
            if s == "edge":
                assert x[t] == 16
            count += 1
        print(
            name,
            "available",
            capacity,
            "required to improve",
            demand,
            "integer points",
            count,
        )
