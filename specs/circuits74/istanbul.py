"""Check every budget-feasible input using integer arrays and exact fractions."""

from fractions import Fraction
from pathlib import Path
import highspy as hs
import numpy as np


def exact(v):
    return Fraction(str(float(v)))


def certify():
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(Path("tmp/71/istanbul-no-cutoff.mps"))) == hs.HighsStatus.kOk
    h.ensureRowwise()
    p = h.getLp()
    assert p.sense_ == hs.ObjSense.kMinimize and p.offset_ == 0
    assert set(p.col_lower_) == {0.0} and set(p.col_upper_) == {1.0}
    a = p.a_matrix_
    ind, vals = a.index_, a.value_
    rows = [
        {j: exact(v) for j, v in zip(ind[s:t], vals[s:t])}
        for s, t in zip(a.start_, a.start_[1:])
    ]
    assert sum(map(len, rows)) == len(ind)
    lo, hi = p.row_lower_, p.row_upper_
    controls = {
        j for j, v in enumerate(p.integrality_) if v == hs.HighsVarType.kInteger
    }
    assert len(controls) == 30 and set(rows[0]) == controls and hi[0] == 1164
    # Vector expansion in original column order. Drop overweight subsets.
    masks = np.zeros(1, dtype=np.int64)
    costs = np.zeros_like(masks)
    switches = {}
    for k, (j, c) in enumerate(rows[0].items()):
        assert c.denominator == 1 and 0 < c < 10000
        keep = costs + int(c) <= hi[0]
        masks = np.r_[masks, masks[keep] + (1 << k)]
        costs = np.r_[costs, costs[keep] + int(c)]
        switches[j] = 1 << k
    print("inputs", len(masks))
    assert len(masks) == 98947
    # In this file every group is a CDF. The cheaper outcomes are
    # successive differences of prefix probabilities. Use upper bounds
    # on the CDFs to obtain a lower bound on expected cost.
    scale = 10**13
    cents = [exact(v) * 100 for v in p.col_cost_]
    assert all(0 <= c <= 12000 and c.denominator == 1 for c in cents)
    assert all(c == 0 or j not in controls for j, c in enumerate(cents))
    # Every gate is a convex mixture. Integer ceilings stay in [0,scale].
    assert sum(cents) * scale < 2**63 - 1
    lower = np.zeros(len(masks), dtype=np.int64)
    groups = []
    i = 1
    while i < len(rows):
        previous = set()
        group = []
        while True:
            if lo[i] == hi[i] == 1 and set(rows[i]) > previous:
                assert set(rows[i].values()) == {1}
                (last,) = set(rows[i]) - previous
                assert cents[last] > 0
                group.append((last, None, []))
                i += 1
                break
            (z,) = rows[i]
            (one,) = rows[i + 1]
            assert (
                rows[i][z] == rows[i + 1][one] == 1
                and lo[i] == hi[i] == 0
                and lo[i + 1] == hi[i + 1] == 1
            )
            i += 2
            assert lo[i] == hi[i] == 0
            (root,) = [j for j, v in rows[i].items() if v == -1]
            current = set(rows[i]) - {root}
            (j,) = current - previous
            assert current > previous and all(
                rows[i][k] == 1 and cents[k] > 0 for k in current
            )
            previous = current
            i += 1
            ops = []
            while i < len(rows) and lo[i] != hi[i]:
                mix, on, opposite, on2 = rows[i : i + 4]
                (switch,) = set(mix) & controls
                (dst,) = [k for k, v in mix.items() if v == 1]
                (b,) = [k for k, v in on.items() if v == -1]
                (a,) = set(mix) - {switch, dst, b}
                assert mix[switch] == -1 and mix[a] + mix[b] == -1 and -1 < mix[a] < 0
                assert (
                    opposite == dict(mix) | {switch: 1}
                    and on == {switch: 1, dst: 1, b: -1}
                    and on2 == dict(on) | {switch: -1}
                )
                assert hi[i] == lo[i + 2] == 0 and hi[i + 1] == 1 and lo[i + 3] == -1
                q = -mix[a]
                assert q.denominator <= 100
                ops.append((dst, switch, a, b, q))
                i += 4
            by_dst = {op[0]: op for op in ops}
            assert len(by_dst) == len(ops)
            ordered = [(z, 0), (one, 1)]
            seen = {z, one}

            def resolve(node):
                if node not in seen:
                    op = by_dst[node]
                    resolve(op[2])
                    resolve(op[3])
                    ordered.append(op)
                    seen.add(node)

            resolve(root)
            assert len(ordered) == len(ops) + 2
            group.append((j, root, ordered))
        groups.append(group)
        lower += scale * int(cents[last])
        for (j, root, ops), (k, _, _) in zip(group, group[1:]):
            assert cents[j] <= cents[k]
            x = dict(ops[:2])
            x = {col: scale * v for col, v in x.items()}
            for dst, switch, a, b, q in ops[2:]:
                r, d = q.numerator, q.denominator
                assert dst not in x
                x[dst] = np.where(
                    masks & switches[switch],
                    x[b],
                    (r * x[a] + (d - r) * x[b] + d - 1) // d,
                )
            lower -= int(cents[k] - cents[j]) * x[root]
    best = int(lower.argmin())
    mask = int(masks[best])
    # Recompute this point exactly, independently of floating-point answers.
    x = {j: Fraction(int(bool(mask & flag))) for j, flag in switches.items()}
    for group in groups:
        prev = 0
        for j, root, ops in group:
            x.update(ops[:2])
            for dst, switch, a, b, q in ops[2:]:
                x[dst] = x[b] if x[switch] else q * x[a] + (1 - q) * x[b]
            value = x[root] if root is not None else 1
            x[j] = value - prev
            prev = value
    assert len(x) == p.num_col_ and all(0 <= v <= 1 for v in x.values())
    assert all(
        c == 0 or j in {k for g in groups for k, _, _ in g} for j, c in enumerate(cents)
    )
    for lower_side, upper_side, row in zip(lo, hi, rows):
        v = sum(x[j] * c for j, c in row.items())
        assert (not np.isfinite(lower_side) or exact(lower_side) <= v) and (
            not np.isfinite(upper_side) or v <= exact(upper_side)
        )
    obj = sum(c * x[j] for j, c in enumerate(cents)) / 100
    runner = Fraction(int(np.partition(lower, 1)[1]), 100 * scale)
    assert Fraction(int(lower[best]), 100 * scale) <= obj < runner
    print("exact", obj, float(obj), "all other inputs >=", float(runner))
    return obj


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    certify()
