"""Round the integral objective separately over disjoint priced components."""

import csv
import gzip
import json
from fractions import Fraction
from math import ceil
import highspy as hs
from bench91 import HERE, bench, source
import prove

if not __debug__:
    raise RuntimeError("enable assertions")
name = "manna81"
digest, [y] = json.loads(gzip.decompress((HERE / "prices.json.gz").read_bytes()))[name]
assert digest == bench.digest(source(name))
h = hs.Highs()
h.silent()
assert h.readModel(str(source(name))) == hs.HighsStatus.kOk
p = h.getLp()
assert p.offset_ == 0 and p.sense_ == hs.ObjSense.kMinimize and len(y) == p.num_row_
assert all(t == hs.HighsVarType.kInteger for t in p.integrality_)
assert all(float(c).is_integer() for c in p.col_cost_)
a = p.a_matrix_
assert a.format_ == hs.MatrixFormat.kColwise
s, j, v = a.start_, a.index_, a.value_
parent = list(range(p.num_row_ + p.num_col_))


def root(i):
    while parent[i] != i:
        parent[i] = parent[parent[i]]
        i = parent[i]
    return i


terms = [
    Fraction(z, prove.D) * Fraction(float(lo if z > 0 else hi)) if z else Fraction()
    for z, lo, hi in zip(y, p.row_lower_, p.row_upper_, strict=True)
]
for k, (c, lo, hi) in enumerate(
    zip(p.col_cost_, p.col_lower_, p.col_upper_, strict=True)
):
    r = Fraction(float(c))
    for t in range(s[k], s[k + 1]):
        if y[j[t]]:
            parent[root(j[t])] = root(p.num_row_ + k)
            r -= Fraction(y[j[t]], prove.D) * Fraction(float(v[t]))
    terms.append(r * Fraction(float(lo if r > 0 else hi)) if r else Fraction())
pieces = {}
for i, term in enumerate(terms):
    key = root(i)
    pieces[key] = pieces.get(key, 0) + term
assert sum(pieces.values()) == prove.price(p, y)
z = sum(map(ceil, pieces.values()))
rows = [
    r
    for r in csv.DictReader((HERE / "runs.csv").open())
    if r["tag"] == "edge" and r["instance"] == name
]
print(
    name,
    len(pieces),
    "components, lower",
    z,
    "covers",
    sum(Fraction(r["dual"]) <= z for r in rows),
    "of",
    len(rows),
)

assert len(rows) == 3 and all(z >= Fraction(float(r["dual"])) for r in rows)
