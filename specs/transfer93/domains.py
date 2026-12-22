"""Independent endpoint propagation and binary incompatibilities for price replay."""

from collections import deque
from fractions import Fraction
import math
import gzip
import json
import sys
import highspy as hs
import numpy as np
from bench93 import HERE, source, bench
import prove


def number(x):
    x = float(x)
    return int(x) if x.is_integer() else Fraction(x) if math.isfinite(x) else x


def tightened(h, probe):
    h.ensureRowwise()
    p = h.getLp()
    a = p.a_matrix_
    idx, v, s = a.index_, a.value_, a.start_
    ints = [t == hs.HighsVarType.kInteger for t in p.integrality_]
    lower = list(map(number, p.col_lower_))
    u = list(map(number, p.col_upper_))
    incident = [[] for _ in lower]
    sides = []
    for i, (lo, hi) in enumerate(zip(p.row_lower_, p.row_upper_, strict=True)):
        terms = [(idx[t], number(v[t])) for t in range(s[i], s[i + 1]) if v[t]]
        assert len(set(j for j, _ in terms)) == len(terms)
        for sign, b in [(1, hi), (-1, -lo)]:
            if math.isfinite(b):
                for j, _ in terms:
                    incident[j].append(len(sides))
                sides.append(([(j, sign * c) for j, c in terms], number(b)))

    def propagate():
        q = deque(range(len(sides)))
        pending = set(q)
        for _ in range(3_000_000):
            if not q:
                break
            i = q.popleft()
            pending.remove(i)
            terms, b = sides[i]
            vals = [c * (lower[j] if c > 0 else u[j]) for j, c in terms]
            count = vals.count(-math.inf)
            if count > 1:
                continue
            residual = b - sum(t for t in vals if t != -math.inf)
            assert count or residual >= 0
            for (j, c), val in zip(terms, vals, strict=True):
                if count and val != -math.inf:
                    continue
                rhs = residual if count else residual + val
                if c * (u[j] if c > 0 else lower[j]) <= rhs:
                    continue
                new = Fraction(rhs, c)
                side = u if c > 0 else lower
                if ints[j]:
                    new = math.floor(new) if c > 0 else math.ceil(new)
                if side[j] == new:
                    continue
                side[j] = new
                assert lower[j] <= u[j]
                for r in incident[j]:
                    if r not in pending:
                        q.append(r)
                        pending.add(r)

    propagate()
    if probe:
        # If a binary equals one, all its peers in a nonnegative
        # unit packing row have to be zero.
        exclusive = [set() for _ in lower]
        for terms, b in sides:
            if b == 1 and all(a == 1 and lower[j] >= 0 for j, a in terms):
                keys = {j for j, _ in terms}
                for j in keys:
                    exclusive[j].update(keys - {j})
        for terms, b in sides:
            if len(terms) > 8:
                continue
            for j, c in terms:
                if ints[j] and lower[j] == 0 and u[j] == 1 and c > 0:
                    base = c + sum(
                        a * (0 if k in exclusive[j] else lower[k] if a > 0 else u[k])
                        for k, a in terms
                        if k != j
                    )
                    if base > b:
                        u[j] = 0
        propagate()

    def outward(x, up):
        r = float(x)
        return (
            math.nextafter(r, math.inf if up else -math.inf)
            if (r < x if up else r > x)
            else r
        )

    lo = np.array([outward(t, False) for t in lower])
    hi = np.array([outward(t, True) for t in u])
    ids = np.flatnonzero((lo > p.col_lower_) | (hi < p.col_upper_)).astype(np.int32)
    assert h.changeColsBounds(len(ids), ids, lo[ids], hi[ids]) == hs.HighsStatus.kOk
    h.ensureColwise()
    return h.getLp(), len(ids)


def check(n, build=False):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(n))) != hs.HighsStatus.kError
    p, count = tightened(h, n.startswith("drayage"))
    path = HERE / (n + ".json.gz")
    if build:
        h.setOptionValue("threads", 1)
        h.setOptionValue("solve_relaxation", True)
        node = prove.tree(p, h, 0, {})
        path.write_bytes(
            gzip.compress(json.dumps([bench.digest(source(n)), node]).encode(), mtime=0)
        )
    digest, node = json.loads(gzip.decompress(path.read_bytes()))
    assert digest == bench.digest(source(n))
    z = prove.verify(p, node, {})
    print(n, count, "tightened columns", float(z), flush=True)
    return z


if not __debug__:
    raise RuntimeError("enable assertions")

if __name__ == "__main__":
    for n in ("drayage-100-12", "physiciansched6-1"):
        check(n, "--discover" in sys.argv)
