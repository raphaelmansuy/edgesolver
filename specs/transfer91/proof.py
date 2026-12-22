"""Independent finite-domain proof for blend2 using HiGHS for discovery only."""

import csv
import gzip
import json
import sys
from fractions import Fraction
from itertools import product

import highspy as hs
import numpy as np

from bench91 import HERE, bench, source

if not __debug__:
    raise RuntimeError("enable assertions")
name = "blend2"
path = source(name)
rows = [
    r
    for r in csv.DictReader((HERE / "runs.csv").open())
    if r["instance"] == name and r["tag"] == "edge"
]
assert rows and all(bench.digest(path) == r["sha256"] for r in rows)
target = max(Fraction(float(r["dual"])) for r in rows)
h = hs.Highs()
h.silent()
assert h.readModel(str(path)) == hs.HighsStatus.kOk
h.ensureRowwise()
p = h.getLp()
a = p.a_matrix_


def row(i):
    k = slice(a.start_[i], a.start_[i + 1])
    out = dict(zip(a.index_[k], a.value_[k]))
    assert len(out) == k.stop - k.start
    return out


n = 88
total = 3 * n
assert p.sense_ == hs.ObjSense.kMinimize and p.offset_ == 0 and p.num_col_ == 4 * n + 1
assert (
    all(v == 0 for v in p.col_cost_[: total + 1]) and min(p.col_cost_[total + 1 :]) > 0
)
assert min(p.col_lower_) >= 0 and len(p.integrality_) == p.num_col_
levels = []
for i in range(n):
    q = 2 * n + i
    y = total + 1 + i
    eq = row(i)
    eq.setdefault(n + i, 0.0)
    assert (
        p.row_lower_[i] == p.row_upper_[i] == 0
        and set(eq) == {i, n + i, q}
        and eq[q] == 1
    )
    gate = row(n + i)
    assert (
        p.row_upper_[n + i] == 0 and set(gate) == {q, y} and gate[q] > 0 and gate[y] < 0
    )
    assert p.col_upper_[y] == 1 and all(
        p.integrality_[j] == hs.HighsVarType.kInteger for j in (i, n + i, y)
    )
    assert all(v.is_integer() for v in eq.values())
    amounts = {
        -int(eq[i]) * x - int(eq[n + i]) * z
        for x, z in product(
            range(int(p.col_upper_[i]) + 1), range(int(p.col_upper_[n + i]) + 1)
        )
    }
    assert min(amounts) == 0
    levels.append(sorted(amounts))

matrix = []
lo = []
hi = []
for i in range(2 * n, 2 * n + 10):
    r = row(i)
    assert set(r) <= set(range(2 * n, total + 1))
    matrix.append([r.get(j, 0.0) for j in range(2 * n, total + 1)])
    lo.append(p.row_lower_[i])
    hi.append(p.row_upper_[i])
    assert lo[-1] in (-np.inf, 0.0) and hi[-1] in (np.inf, 0.0)
assert p.col_lower_[total].is_integer() and p.col_upper_[total].is_integer()
fees = p.col_cost_[total + 1 :]
# Import all binary64 data exactly. Reject a number off the arithmetic grid.
D = 1 << 128


def scaled(x):
    a, b = float(x).as_integer_ratio()
    assert D % b == 0
    return a * (D // b)


cols = [list(map(scaled, c)) for c in zip(*matrix)]
charges = [scaled(v) * D for v in fees]


def price(box, y):
    assert len(y) == len(matrix)
    assert all(
        (v <= 0 or left == 0) and (v >= 0 or right == 0)
        for v, left, right in zip(y, lo, hi)
    )
    multipliers = list(map(scaled, y))
    reduced = [-sum(a * b for a, b in zip(col, multipliers)) for col in cols]
    # Minimize directly over every possible amount, with a mandatory
    # activation charge for any positive amount. Unused rows relax the MIP.
    z = min(int(b) * reduced[-1] for b in (p.col_lower_[total], p.col_upper_[total]))
    for (left, right), values, c, f in zip(box, levels, reduced, charges):
        z += min(c * q + (f if q else 0) for q in values[left : right + 1])
    return Fraction(z, D * D)


def children(box, i, m):
    assert 0 <= i < n
    left, right = box[i]
    assert left <= m < right
    return [
        box[:i] + [interval] + box[i + 1 :] for interval in [(left, m), (m + 1, right)]
    ]


def discover(box):
    lower = np.array([v[left] for v, (left, right) in zip(levels, box)], dtype=float)
    upper = np.array([v[right] for v, (left, right) in zip(levels, box)], dtype=float)
    cost = np.where(lower > 0, 0.0, fees / np.maximum(1.0, upper))
    h.changeColsCost(n, ids, cost)
    h.changeColsBounds(n, ids, lower, upper)
    h.run()
    assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
    sol = h.getSolution()
    y = [
        max(v, 0.0) if right == np.inf else min(v, 0.0) if left == -np.inf else v
        for left, right, v in zip(lo, hi, sol.row_dual)
    ]
    if price(box, y) >= target:
        return y
    x = np.array(sol.col_value[:n])
    score = fees * np.minimum(x - lower, upper - x) / np.maximum(upper - lower, 1)
    for i, (left, right) in enumerate(box):
        if left and any(abs(x[i] - q) < 1e-7 for q in levels[i]):
            score[i] = 0
    i = int(np.argmax(score))
    if score[i] <= 1e-10:
        i = max(range(n), key=lambda j: box[j][1] - box[j][0])
        m = sum(box[i]) // 2
    else:
        left, right = box[i]
        m = 0 if not left else max(k for k, v in enumerate(levels[i]) if v <= x[i])
    return [i, m, *(discover(b) for b in children(box, i, m))]


def replay(box, tree):
    if len(tree) == len(matrix):
        z = price(box, tree)
        assert z >= target
        return 1, z
    i, m, left, right = tree
    a, b = children(box, i, m)
    k, x = replay(a, left)
    j, y = replay(b, right)
    return k + j, min(x, y)


root = [(0, len(v) - 1) for v in levels]
archive = HERE / "witness.json.gz"
if "--discover" in sys.argv:
    h.clearModel()
    h.setOptionValue("threads", 1)
    h.setOptionValue("presolve", "off")
    h.setOptionValue("solver", "simplex")
    ids = np.arange(n, dtype=np.int32)
    h.addVars(n + 1, np.zeros(n + 1), np.full(n + 1, np.inf))
    h.changeColBounds(n, p.col_lower_[total], p.col_upper_[total])
    for left, right, coeff in zip(lo, hi, matrix):
        h.addRow(left, right, n + 1, np.arange(n + 1, dtype=np.int32), np.array(coeff))
    # Artificial variables allow ordinary prices to certify impossible boxes.
    for i in range(len(matrix)):
        for v in (-1.0, 1.0):
            h.addCol(1e6, 0.0, np.inf, 1, [i], [v])
    tree = discover(root)
    archive.write_bytes(
        gzip.compress(json.dumps(tree, separators=(",", ":")).encode(), mtime=0)
    )
tree = json.loads(gzip.decompress(archive.read_bytes()))
k, z = replay(root, tree)
print(
    name, k, "leaves, exact lower", z, "approx", float(z), "covers", len(rows), "claims"
)
points = json.loads(gzip.decompress((HERE / "points.json.gz").read_bytes()))
for rec in rows:
    plan = points[f"transfer91-edge-{name}-2-{rec['seed']}-edge"]
    x = [Fraction(plan.get(c, 0)) for c in p.col_names_]
    for val, lb, ub, kind in zip(
        x, p.col_lower_, p.col_upper_, p.integrality_, strict=True
    ):
        assert lb <= val <= ub
        assert kind == hs.HighsVarType.kContinuous or val.denominator == 1
    for i, (lb, ub) in enumerate(zip(p.row_lower_, p.row_upper_, strict=True)):
        assert lb <= sum(Fraction(float(v)) * x[j] for j, v in row(i).items()) <= ub
    assert sum(Fraction(float(c)) * v for v, c in zip(x, p.col_cost_, strict=True)) == z
print(len(rows), "exact primal matches")
