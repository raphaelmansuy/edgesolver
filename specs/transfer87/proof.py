"""Construct and check a rational LP dual independently of Edge's prices."""

from fractions import Fraction
import math
import csv
import json
import sys
import highspy as hs
from bench87 import HERE, source, digest

D = 10**14


def build(p, cols):
    # Independent fixed-point proposal using integer division, no LP iterate.
    y = [-D if u <= 0 else 0 for u in p.row_upper_]
    for _ in range(64):
        before = y.copy()
        for c, col in zip(p.col_cost_, cols, strict=True):
            credit = math.floor(Fraction(float(c)) * D)
            need = 0
            for i, a in col:
                if a * y[i] <= 0:
                    credit -= a * y[i]
                else:
                    need += a * y[i]
            if need > credit:
                for i, a in col:
                    if y[i] * a > 0:
                        y[i] = -((-y[i]) * credit // need)
        if y == before:
            break
    return y


def main():
    n = "ger50_17_trans"
    path = source(n)
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) == hs.HighsStatus.kOk
    p = h.getLp()
    assert p.sense_ == hs.ObjSense.kMinimize and p.offset_ == 0
    assert all(v == 0 for v in p.col_lower_)
    m = p.a_matrix_
    assert m.format_ == hs.MatrixFormat.kColwise and all(a == int(a) for a in m.value_)
    idx, values = m.index_, m.value_
    cols = [
        [(idx[k], int(values[k])) for k in range(i, j)]
        for i, j in zip(m.start_, m.start_[1:])
    ]
    file = HERE / "dual.json"
    if "--build" in sys.argv:
        file.write_text(
            json.dumps(
                {"sha256": digest(path), "denominator": D, "prices": build(p, cols)}
            )
            + "\n"
        )
    data = json.loads(file.read_text())
    assert data["sha256"] == digest(path) and data["denominator"] == D
    y = data["prices"]
    assert len(y) == p.num_row_ and all(type(t) is int and t <= 0 for t in y)
    # For x>=0 and y<=0, A^T y <= c implies c^T x >= y^T A x >= y^T u.
    # Check every column separately, including those with zero cost.
    for c, col in zip(p.col_cost_, cols, strict=True):
        price = Fraction(sum(y[i] * a for i, a in col), D)
        assert price <= min(Fraction(float(c)), Fraction(str(c)))
    rhs = 0
    for t, u in zip(y, p.row_upper_, strict=True):
        if t:
            assert math.isfinite(u) and u == int(u)
            rhs += t * int(u)
    lower = Fraction(rhs, D)
    print(len(y), "rows", len(cols), "columns", sum(map(len, cols)), "entries")
    print("rational dual", lower, float(lower))
    for table in ["runs.csv", "repeat.csv"]:
        for r in csv.DictReader((HERE / table).open()):
            if r["instance"] == n and r["tag"] == "edge":
                assert r["sha256"] == data["sha256"] and lower >= Fraction(r["dual"])
                print("covers reported bound", r["seed"], r["dual"])


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main()
