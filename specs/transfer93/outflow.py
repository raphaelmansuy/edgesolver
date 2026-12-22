"""Exact integer flow inequalities on an independently imported network.

Each node has at most one selected outlet and positive net supply, so its
selected arc carries at least its own supply. An incoming subset A carries
zero with no selected member. Otherwise it carries at most the capacity
of the selected outlet minus the supply. Subtract t per selected member
and bound the remainder by the positive part for that outlet.
"""

import sys
import json
import gzip
import math
import numpy as np
import highspy as hs
from bench93 import HERE, source, bench
import prove
import certify

name = "aflow40b"
archive = HERE / "outflow.json.gz"


def network():
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(name))) == hs.HighsStatus.kOk
    h.ensureRowwise()
    p = h.getLp()
    a = p.a_matrix_
    s, idx, v = a.start_, a.index_, a.value_
    n = p.num_col_ // 2
    m = (p.num_row_ - n) // 2
    assert p.num_col_ == 2 * n and np.all(np.array(p.col_lower_) >= 0)
    assert all(k == hs.HighsVarType.kInteger for k in p.integrality_[:n])
    assert (
        p.offset_ == 0
        and all(c.is_integer() for c in p.col_cost_)
        and not any(p.col_cost_[n:])
    )
    src = np.full(n, m, dtype=int)
    dst = src.copy()
    for i in range(m):
        r = m + i
        assert p.row_lower_[r] > 0
        for t in range(s[r], s[r + 1]):
            j = idx[t] - n
            assert j >= 0 and abs(v[t]) == 1
            slot = src if v[t] > 0 else dst
            assert slot[j] == m
            slot[j] = i
    order = []
    for j in range(n):
        r = 2 * m + j
        assert p.row_upper_[r] <= 0 and s[r + 1] - s[r] == 2
        t = s[r]
        assert idx[t] == j and v[t] < 0 and idx[t + 1] >= n and v[t + 1] == 1, (
            j,
            idx[t : t + 2],
            v[t : t + 2],
        )
        order.append(idx[t + 1] - n)
    assert len(set(order)) == n
    src, dst = src[order], dst[order]
    assert max(src) < m
    for i in range(m):
        assert p.row_upper_[i] == 1 and all(w == 1 for w in v[s[i] : s[i + 1]])
        assert sorted(idx[s[i] : s[i + 1]]) == np.flatnonzero(src == i).tolist()
    demand = p.row_lower_[m : 2 * m]
    cap = np.array([-v[s[j + 2 * m]] for j in range(n)])
    assert all(float(z).is_integer() and 0 < z < 2**40 for z in [*demand, *cap])
    assert all(src != dst)
    for j in range(n):
        assert (
            h.addRow(
                0,
                math.inf,
                2,
                np.array([j, order[j] + n], np.int32),
                np.array([-demand[src[j]], 1.0]),
            )
            == hs.HighsStatus.kOk
        )
    return h, m, n, src, dst, cap, order, demand


def add(h, m, src, dst, cap, order, demand, part):
    assert isinstance(part, dict)
    i = part["i"]
    a = part["a"]
    t = part["t"]
    assert (
        0 <= i < m
        and type(t) is int
        and 0 <= t < 2**40
        and all(dst[j] == i and 0 <= j < len(src) for j in a)
        and len(a) == len(set(a))
    )
    cut = {order[j] + len(src): 1 for j in a}
    for j in a:
        cut[j] = -t
    for k in np.flatnonzero(src == i):
        cut[k] = -max(0, cap[k] - demand[i] - t)
    assert (
        h.addRow(
            -math.inf,
            0,
            len(cut),
            np.array(list(cut), np.int32),
            np.array(list(cut.values()), float),
        )
        == hs.HighsStatus.kOk
    )


def discover():
    h, m, n, src, dst, cap, order, demand = network()
    h.setOptionValue("threads", 1)
    h.setOptionValue("solve_relaxation", True)
    h.setOptionValue("presolve", "off")
    records = []
    for step in range(50):
        h.run()
        assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
        print(step, len(records), h.getObjectiveValue(), flush=True)
        if h.getObjectiveValue() > 1050 or step == 49:
            break
        x = np.array(h.getSolution().col_value)
        candidates = []
        for i in range(m):
            incoming = np.flatnonzero(dst == i)
            out = np.flatnonzero(src == i)
            for t in sorted(
                set(
                    [0]
                    + [
                        int(cap[j] - demand[i])
                        for j in out
                        if cap[j] >= demand[i] and x[j] > 1e-7
                    ]
                )
            ):
                a = [int(j) for j in incoming if x[n + order[j]] > t * x[j] + 1e-6]
                gap = sum(x[n + order[j]] - t * x[j] for j in a) - sum(
                    max(0, cap[k] - demand[i] - t) * x[k] for k in out
                )
                if gap > 1e-5:
                    candidates.append(dict(i=i, t=t, a=a))
        for part in candidates:
            add(h, m, src, dst, cap, order, demand, part)
            records.append(part)
        if not candidates:
            break
    h.ensureColwise()
    p = h.getLp()
    tree = certify.split(p, h, {}, 1044.1)
    archive.write_bytes(
        gzip.compress(
            json.dumps([bench.digest(source(name)), records, tree]).encode(), mtime=0
        )
    )


def check():
    h, m, n, src, dst, cap, order, demand = network()
    digest, records, y = json.loads(gzip.decompress(archive.read_bytes()))
    assert digest == bench.digest(source(name))
    for part in records:
        add(h, m, src, dst, cap, order, demand, part)
    h.ensureColwise()
    z = math.ceil(prove.verify(h.getLp(), y, {}))
    print(
        name, len(records), "outflow cuts", certify.leaves(y), "leaves", z, flush=True
    )
    return z


if not __debug__:
    raise RuntimeError("enable assertions")

if __name__ == "__main__":
    if "--discover" in sys.argv:
        discover()
    check()
