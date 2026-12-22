"""Discover cuts with a separate LP, then re-derive them with integer arithmetic."""

import csv
import gzip
import json
import math
import sys
from fractions import Fraction
import highspy as hs
import numpy as np
from bench91 import HERE, bench, source
import prove

if not __debug__:
    raise RuntimeError("enable assertions")
n = "Test3"
archive = HERE / "rounding.json.gz"
h = hs.Highs()
h.silent()
assert h.readModel(str(source(n))) == hs.HighsStatus.kOk
h.ensureRowwise()
p = h.getLp()
start, idx, values = p.a_matrix_.start_, p.a_matrix_.index_, p.a_matrix_.value_
lb, ub = np.asarray(p.col_lower_), np.asarray(p.col_upper_)
intvar = np.array([v == hs.HighsVarType.kInteger for v in p.integrality_])
rhs = p.row_upper_
D = 2**24
rows = {}
for i, b in enumerate(rhs):
    if not math.isfinite(b) or start[i + 1] - start[i] > 2048:
        continue
    k = slice(start[i], start[i + 1])
    js = np.array(idx[k], dtype=np.int32)
    mask = intvar[js]
    if not np.any(mask) or np.min(lb[js]) < 0:
        continue
    # Rounding every coefficient down and the capacity up is a relaxation.
    a = np.floor(D * np.array(values[k]))
    if max(abs(a)) > 2**41 or abs(b) * D > 2**41:
        continue
    rows[i] = (js, a.astype(np.int64), mask, math.ceil(float(b) * D))


def add(key):
    i, flips, d = key
    js, a, integer, b = rows[i]
    assert 0 < d <= 2**42
    f = np.zeros(len(js), dtype=bool)
    f[flips] = True
    assert np.all(ub[js[f]] <= 1)
    # Substitute 1-x on selected columns. The transformed variables are
    # nonnegative. Floor divisions here are Euclidean, even for negative a.
    b -= int(a[f].sum())
    a = np.where(f, -a, a)
    q, r = divmod(b, d)
    c = np.where(
        integer, (d - r) * (a // d) + np.maximum(0, a % d - r), np.minimum(a, 0)
    )
    u = q * (d - r) - int(c[f].sum())
    assert abs(u) < 2**53 and max(abs(c)) < 2**53
    c[f] *= -1
    used = c != 0
    assert np.any(used)
    assert (
        h.addRow(-np.inf, u / D, int(used.sum()), js[used], c[used] / D)
        == hs.HighsStatus.kOk
    )


def separate(x):
    for i, (js, a, integer, b) in rows.items():
        v = x[js]
        frac = integer & (np.abs(v - np.rint(v)) > 1e-6)
        if not np.any(frac):
            continue
        best = None
        value = 1e-6
        divs = np.unique(np.abs(a[frac]))
        for f in [np.zeros(len(js), dtype=bool), (ub[js] <= 1) & (v > 0.5) & integer]:
            z = np.where(f, 1 - v, v)
            w = np.where(f, -a, a)
            cap = b - int(a[f].sum())
            for d in divs[:24]:
                if d == 0:
                    continue
                q, r = divmod(cap, d)
                c = np.where(
                    integer,
                    (d - r) * (w // d) + np.maximum(0, w % d - r),
                    np.minimum(w, 0),
                )
                gap = (c @ z - q * (d - r)) / max(D, np.linalg.norm(c))
                if gap > value:
                    best = [i, np.flatnonzero(f).tolist(), int(d)]
                    value = gap
        if best:
            yield best


def generate():
    ids = np.arange(p.num_col_, dtype=np.int32)
    h.changeColsIntegrality(len(ids), ids, np.zeros(len(ids), dtype=np.uint8))
    h.setOptionValue("threads", 1)
    h.changeColsCost(
        len(ids), ids, p.col_cost_ - 1.0e-6 * (np.isposinf(ub) & np.isfinite(lb))
    )
    cuts = []
    for k in range(16):
        h.run()
        assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
        print(k, len(cuts), h.getObjectiveValue(), flush=True)
        if h.getObjectiveValue() > 2673000:
            break
        extra = list(separate(np.array(h.getSolution().col_value)))
        if not extra or k == 15:
            break
        for cut in extra:
            add(cut)
        cuts.extend(extra)
    # A branching order found by probing fractional columns offline.
    # Penalize the wrong bit to get prices without relying on infeasibility
    # flags. Replay uses hard bounds on both sides, and the original costs.
    order = [71542, 71538, 71521, 71786, 71539, 71534]

    def split(level):
        if level == len(order):
            matrix = h.getLp()
            return [
                [
                    round(y * prove.D) if math.isfinite(lo if y > 0 else hi) else 0
                    for y, lo, hi in zip(
                        h.getSolution().row_dual,
                        matrix.row_lower_,
                        matrix.row_upper_,
                        strict=True,
                    )
                ]
            ]
        j = order[level]
        assert intvar[j] and lb[j] == 0 and ub[j] == 1 and p.col_cost_[j] == 0
        node = [j]
        for bit in (0, 1):
            h.changeColCost(j, 1.0e6 * (1 - 2 * bit))
            if level == len(order) - 1 or (bit and level < 4):
                h.run()
                assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
                node.append(split(len(order)))
            else:
                node.append(split(level + 1))
        h.changeColCost(j, 0.0)
        return node

    prices = split(0)
    archive.write_bytes(
        gzip.compress(
            json.dumps(
                [bench.digest(source(n)), cuts, prices], separators=(",", ":")
            ).encode(),
            mtime=0,
        )
    )


def replay():
    digest, cuts, prices = json.loads(gzip.decompress(archive.read_bytes()))
    assert digest == bench.digest(source(n))
    for key in cuts:
        add(key)
    h.ensureColwise()
    z = prove.verify(h.getLp(), prices, {})
    claims = [
        Fraction(float(r["dual"]))
        for r in csv.DictReader((HERE / "runs.csv").open())
        if r["tag"] == "edge" and r["instance"] == n
    ]
    assert len(claims) == 3 and min(z - v for v in claims) >= 0
    print(
        n,
        len(cuts),
        "rounded inequalities, lower",
        float(z),
        "covers",
        sum(z >= v for v in claims),
        "of",
        len(claims),
    )


if "--discover" in sys.argv:
    generate()
else:
    replay()
