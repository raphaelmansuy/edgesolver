"""Verify the cubic lower bound with parallel truth tables, independent of Rust."""

from collections import Counter
from itertools import product
from pathlib import Path

import highspy as hs
import numpy as np


def certify():
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(Path("tmp/71/fastxgemm-n2r6s0t2.mps"))) == hs.HighsStatus.kOk
    h.ensureRowwise()
    p = h.getLp()
    assert p.sense_ == hs.ObjSense.kMinimize and p.offset_ == 0
    a = p.a_matrix_
    idx, val = a.index_, a.value_
    rows = [dict(zip(idx[i:j], val[i:j])) for i, j in zip(a.start_, a.start_[1:])]
    assert sum(map(len, rows)) == len(val)
    lo, hi = p.row_lower_, p.row_upper_
    ints = {i for i, v in enumerate(p.integrality_) if v == hs.HighsVarType.kInteger}
    assert len(ints) == 48 and set(p.col_upper_) == {1.0}
    assert all(p.col_lower_[i] == 0 for i in ints)
    assert all(
        v >= 0 and (not v or p.col_lower_[i] == 0) for i, v in enumerate(p.col_cost_)
    )
    ids = {}
    signed = {}
    magnitude = {}
    for i, r in enumerate(rows):
        if lo[i] != hi[i]:
            continue
        assert lo[i] == 0 and len(r) == 3
        pair = tuple(sorted(r.keys() & ints))
        assert len(pair) == 2
        k = ids.setdefault(pair, len(ids))
        (j,) = r.keys() - ints
        assert r[j] == 1 and j not in magnitude and j not in signed
        if r[pair[0]] == r[pair[1]] == -1:
            magnitude[j] = k
        else:
            assert {r[v] for v in pair} == {1, -1}
            signed[j] = k
    expected = Counter({j: 3 for j in range(24)})
    assert (
        len(ids) == 24
        and Counter(magnitude.values()) == Counter(signed.values()) == expected
    )
    assert any(
        lo[i] == 27 and r == dict.fromkeys(magnitude, 1) for i, r in enumerate(rows)
    )

    # Each pair activates three magnitudes. At least nine are active.
    def key(terms):
        return frozenset(terms.items())

    upper = {(key(r), hi[i]) for i, r in enumerate(rows)}
    pay = set()
    for j in signed:
        (col,) = [
            upper_side
            for upper_side, c in enumerate(p.col_cost_)
            if c == 1
            and all((key({j: s, upper_side: -1}), 0) in upper for s in (-1, 1))
        ]
        assert col not in pay
        pay.add(col)
    # Directly tabulate signs rather than recognizing a facet formula.
    factors = {}
    for i, r in enumerate(rows):
        if len(r) != 4 or hi[i] != 2:
            continue
        (dst,) = r.keys() - signed.keys()
        if dst in factors:
            continue
        other = sorted(r.keys() - {dst})
        assert p.col_lower_[dst] == -1 and p.col_upper_[dst] == 1
        for j in other:
            assert any(
                k == signed[j]
                and all((key({dst: s, col: -1}), 0) in upper for s in (-1, 1))
                for col, k in magnitude.items()
            )
        faces = [
            (lo[t], hi[t], row) for t, row in enumerate(rows) if row.keys() == r.keys()
        ]
        for choice in product([-1, 1], repeat=3):
            lower_side, upper_side = -1, 1
            for low, high, row in faces:
                v = sum(row[j] * z for j, z in zip(other, choice))
                assert abs(row[dst]) == 1
                left, right = sorted([(low - v) / row[dst], (high - v) / row[dst]])
                lower_side = max(lower_side, left)
                upper_side = min(upper_side, right)
            assert lower_side == upper_side and abs(lower_side) == 1
        factors[dst] = [signed[j] for j in other]
    assert len(factors) == 384
    # The entries of each vector encode 64 consecutive support patterns.
    n = 1 << 24

    def patterns(i):
        if i < 6:
            return np.uint64(sum(1 << k for k in range(64) if (k >> i) & 1))
        return np.tile(
            np.repeat(np.array([0, 2**64 - 1], np.uint64), 1 << (i - 6)), 1 << (23 - i)
        )

    bit = [patterns(i) for i in range(24)]

    def threshold(inputs, t):
        hit = [np.full(n // 64, 2**64 - 1, dtype=np.uint64)] + [
            np.zeros(n // 64, dtype=np.uint64) for _ in range(t)
        ]
        for v in inputs:
            for k in range(t, 0, -1):
                hit[k] |= hit[k - 1] & v
        return hit

    active = threshold(bit, 10)

    def mismatch():
        seen = set()
        for i, r in enumerate(rows):
            if len(r) != 7 or not any(j in factors and v == 1 for j, v in r.items()):
                continue
            (slack,) = r.keys() - factors.keys()
            assert (
                slack not in seen | pay and p.col_cost_[slack] == 100 and r[slack] == -1
            )
            seen.add(slack)
            assert hi[i] in (0, 1) and (key({j: -1 for j in r}), -hi[i]) in upper
            parity = np.full(n // 64, 2**64 - 1 if hi[i] else 0, dtype=np.uint64)
            for j in r.keys() - {slack}:
                assert r[j] == 1
                a, b, c = factors[j]
                parity ^= bit[a] & bit[b] & bit[c]
            yield parity
        assert len(seen) == 64

    errors = threshold(mismatch(), 3)
    # Nine active pairs would cost 27 and require at least three errors.
    # Ten or more cost at least 30 and require at least two.
    assert not (active[9] & ~active[10] & ~errors[3]).any()
    assert not (active[10] & ~errors[2]).any()
    print("checked", n, "support patterns")
    return 230


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    print("lower bound", certify())
