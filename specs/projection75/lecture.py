"""Check an integer lower bound by exhaustive local truth tables, without search."""

from collections import defaultdict
from itertools import product
import json
from pathlib import Path
import highspy as hs
import numpy as np


def verify():
    h = hs.Highs()
    h.silent()
    assert h.readModel("tmp/71/lectsched-5-obj.mps") != hs.HighsStatus.kError
    h.ensureRowwise()
    p = h.getLp()
    assert p.offset_ == 0 and p.sense_ == hs.ObjSense.kMinimize
    assert all(t == hs.HighsVarType.kInteger for t in p.integrality_)
    assert all(np.asarray(p.col_lower_) == 0)
    cost = np.asarray(p.col_cost_)
    assert set(cost) == {0, 1}
    assert all(cost[np.asarray(p.col_upper_) > 1] == 0)
    a = p.a_matrix_
    ind, val, ptr = a.index_, np.asarray(a.value_), a.start_
    assert max(abs(val)) <= 10000 and np.equal(val, val.astype(int)).all()
    assert all(np.asarray(p.col_upper_) <= 64)
    domains = [list(range(int(v) + 1)) for v in p.col_upper_]
    rows = []
    for s, t, lo, hi in zip(ptr, ptr[1:], p.row_lower_, p.row_upper_):
        assert t - s <= 12
        row = [(int(j), int(w)) for j, w in zip(ind[s:t], val[s:t])]
        if len(row) == 1:
            j, w = row[0]
            domains[j] = [v for v in domains[j] if lo <= w * v <= hi]
            assert domains[j]
        else:
            rows.append((row, lo, hi))
    fixed = {j: d[0] for j, d in enumerate(domains) if len(d) == 1}
    certificate = json.loads(Path(__file__).with_name("cores.json").read_text())
    groups = certificate["groups"]
    owner = {v: i for i, g in enumerate(groups) for v in g}
    assert len(owner) == sum(map(len, groups))
    assert set(owner) == {
        j for j, u in enumerate(p.col_upper_) if u > 1 and j not in fixed
    }
    # Each set of private switches is priced once. This instance has
    # identical switch sets on both sides of every disjunction.
    buckets = defaultdict(list)
    seen = {}
    for row, lo, hi in rows:
        bits = tuple(sorted(j for j, _ in row if j not in owner and j not in fixed))
        for j in bits:
            assert domains[j] == [0, 1] and seen.setdefault(j, bits) == bits
        buckets[bits or ("plain", len(buckets))].append((row, lo, hi))
    parts = defaultdict(list)
    for bits, rs in buckets.items():
        ids = tuple(
            sorted({owner[j] for row, _, _ in rs for j, _ in row if j in owner})
        )
        parts[ids].append((bits if bits[0] != "plain" else (), rs))

    def fees(ids, assignment, size):
        total = np.zeros(size, dtype=np.int64)
        for bits, rs in parts[ids]:
            charge = np.full(size, 100000, dtype=np.int64)
            for vals in product((0, 1), repeat=len(bits)):
                choices = dict(zip(bits, vals))
                ok = np.ones(size, dtype=bool)
                for r, lo, hi in rs:
                    value = sum(
                        w
                        * (
                            fixed[j]
                            if j in fixed
                            else choices[j]
                            if j in choices
                            else assignment[j]
                        )
                        for j, w in r
                    )
                    ok &= (lo <= value) & (value <= hi)
                charge[ok] = np.minimum(
                    charge[ok], sum(int(cost[j]) * v for j, v in choices.items())
                )
            total += charge
        return total

    lower = sum(int(cost[j]) * v for j, v in fixed.items()) + int(fees((), {}, 1)[0])
    winners = []
    for i, group in enumerate(groups):
        table = np.array(list(product(*(domains[j] for j in group))), dtype=np.int64)
        z = fees((i,), dict(zip(group, table.T)), len(table))
        lower += int(z.min())
        winners.append(table[z == z.min()])
    assert lower == 15
    # Enumerate the Cartesian product of the unary minimizers in each
    # certificate block. No propagation or conflict attribution is reused.
    used = set()
    sizes = []
    for block in certificate["disjoint"]:
        assert not used.intersection(block) and len(block) == len(set(block))
        used.update(block)
        indices = np.indices(tuple(len(winners[i]) for i in block)).reshape(
            len(block), -1
        )
        size = indices.shape[1]
        assignments = {}
        for i, ix in zip(block, indices):
            assignments.update(zip(groups[i], winners[i][ix].T))
        total = sum(
            fees(ids, assignments, size)
            for ids in parts
            if len(ids) >= 2 and set(ids) <= set(block)
        )
        assert np.min(total) >= 1
        sizes.append(size)
        lower += 1
    print("lecture certificate", lower, "joint minima checked", sizes)
    return lower


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    verify()
