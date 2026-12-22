"""Chvatal-Gomory inequalities with exactly replayable row multipliers."""

import csv
import gzip
import json
import math
import sys
import highspy as hs
import numpy as np
from bench91 import HERE, bench, source
import prove

if not __debug__:
    raise RuntimeError
n = "neos-820879"
archive = HERE / "cg.json.gz"
h = hs.Highs()
h.silent()
assert h.readModel(str(source(n))) == hs.HighsStatus.kOk
h.ensureRowwise()
p = h.getLp()
assert (
    all(t == hs.HighsVarType.kInteger for t in p.integrality_)
    and set(p.col_lower_) == {0}
    and set(p.col_upper_) == {1}
)
assert p.offset_ == 0 and all(c.is_integer() for c in p.col_cost_)
idx, coeff, start = p.a_matrix_.index_, p.a_matrix_.value_, p.a_matrix_.start_
assert all(float(c).is_integer() for c in coeff)
rows = []
for i, (lo, hi) in enumerate(zip(p.row_lower_, p.row_upper_, strict=True)):
    k = slice(start[i], start[i + 1])
    assert len(set(idx[k])) == len(idx[k])
    rows.append((np.asarray(idx[k]), np.array(coeff[k], dtype=np.int64), lo, hi))
D = 2**18


def derive(weights, flips):
    # Integer arithmetic only. Sum valid inequalities, complement columns,
    # floor all coefficients and the RHS, then undo substitutions.
    assert len(set(flips)) == len(flips) and all(0 <= j < p.num_col_ for j in flips)
    lhs = np.zeros(p.num_col_, dtype=np.int64)
    rhs = 0
    budget = 0
    for i, a in weights:
        assert type(a) is int and 0 <= i < len(rows)
        js, c, lo, hi = rows[i]
        b = hi if a > 0 else lo
        assert float(b).is_integer()
        budget += abs(a) * int(max(abs(c)))
        assert budget < 2**56
        rhs += a * int(b)
        lhs[js] += a * c
    rhs -= sum(int(v) for v in lhs[flips])
    lhs[flips] *= -1
    lhs //= D
    rhs = rhs // D - int(lhs[flips].sum())
    lhs[flips] *= -1
    return lhs, rhs


def add(record):
    c, b = derive(*record)
    j = np.flatnonzero(c)
    assert len(j) and max(abs(c)) < 2**45 and abs(b) < 2**45
    assert (
        h.addRow(-np.inf, b, len(j), j.astype(np.int32), c[j].astype(float))
        == hs.HighsStatus.kOk
    )
    rows.append((j, c[j], -np.inf, b))


def discover():
    h.setOptionValue("threads", 1)
    h.setOptionValue("solver", "simplex")
    h.setOptionValue("presolve", "off")
    h.changeColsIntegrality(
        p.num_col_,
        np.arange(p.num_col_, dtype=np.int32),
        np.zeros(p.num_col_, dtype=np.uint8),
    )
    records = []
    for k in range(14):
        h.run()
        assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
        print(k, len(records), h.getObjectiveValue(), flush=True)
        if h.getObjectiveValue() > 24965 or k == 13:
            break
        _, basic = h.getBasicVariables()
        x = np.array(h.getSolution().col_value)
        flips = np.flatnonzero(x > 0.5).tolist()
        options = []
        for j, col in enumerate(basic):
            if col < 0 or x[col] < 0.001 or x[col] > 0.999:
                continue
            _, y, count, ids = h.getBasisInverseRowSparse(j)
            for sign in [1, -1]:
                w = []
                for i in ids[:count]:
                    a = round(float(sign * y[i]) * D) % D
                    if not a:
                        continue
                    if not math.isfinite(rows[i][3]) or (
                        a > D // 2 and math.isfinite(rows[i][2])
                    ):
                        a -= D
                    w.append([int(i), a])
                c, b = derive(w, flips)
                gap = c @ x - b
                if gap > 1e-5:
                    options.append((gap / np.linalg.norm(c), [w, flips]))
        if not options:
            break
        for _, cut in sorted(options, key=lambda t: -t[0])[:20]:
            add(cut)
            records.append(cut)
    prices = [
        round(y * prove.D) if math.isfinite(hi if y < 0 else lo) else 0
        for y, (_, _, lo, hi) in zip(h.getSolution().row_dual, rows, strict=True)
    ]
    archive.write_bytes(
        gzip.compress(
            json.dumps(
                [bench.digest(source(n)), records, prices], separators=(",", ":")
            ).encode(),
            mtime=0,
        )
    )


if "--discover" in sys.argv:
    discover()
else:
    digest, records, prices = json.loads(gzip.decompress(archive.read_bytes()))
    assert digest == bench.digest(source(n))
    for cut in records:
        add(cut)
    h.ensureColwise()
    z = math.ceil(prove.price(h.getLp(), prices))
    claims = [
        float(r["dual"])
        for r in csv.DictReader((HERE / "runs.csv").open())
        if r["tag"] == "edge" and r["instance"] == n
    ]
    print(
        n,
        len(records),
        "integer cuts, lower",
        z,
        "covers",
        sum(z >= v for v in claims),
        "of",
        len(claims),
    )

    assert len(claims) == 3 and all(z >= v for v in claims)
