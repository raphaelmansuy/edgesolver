"""Exact price, parity and LP checks beyond the first witness archive."""

import csv
import gzip
import json
import math
import sys
from fractions import Fraction as Q

import highspy as hs
from bench90 import HERE, bench, source
import prove as previous


def parity(h):
    """With each payment at zero, a pair of rows forces an XOR.
    Every inconsistent component needs at least one distinct payment.
    """
    h.ensureRowwise()
    p = h.getLp()
    assert p.offset_ == 0 and p.sense_ == hs.ObjSense.kMinimize
    assert all(t == hs.HighsVarType.kInteger for t in p.integrality_)
    assert all(
        lo == 0 and u == 1 for lo, u in zip(p.col_lower_, p.col_upper_, strict=True)
    )
    paid = {j for j, c in enumerate(p.col_cost_) if c}
    assert all(c in (0, 1) for c in p.col_cost_)
    a = p.a_matrix_
    cols, vals, ptr = a.index_, a.value_, a.start_
    relations = {}
    for i, (lo, hi) in enumerate(zip(p.row_lower_, p.row_upper_, strict=True)):
        row = {cols[k]: int(vals[k]) for k in range(ptr[i], ptr[i + 1])}
        assert len(row) == ptr[i + 1] - ptr[i] == 3 and all(
            abs(vals[k]) == 1 for k in range(ptr[i], ptr[i + 1])
        )
        (payment,) = paid.intersection(row)
        j, k = sorted(row.keys() - {payment})
        allowed = relations.setdefault((payment, j, k), set(range(4)))
        allowed.intersection_update(
            x + 2 * y
            for x in (0, 1)
            for y in (0, 1)
            if lo <= row[j] * x + row[k] * y <= hi
        )
    assert len(relations) == len(paid) == len({q for q, _, _ in relations})
    edges = []
    for (_, j, k), allowed in relations.items():
        assert allowed in ({0, 3}, {1, 2})
        edges.append((j, k, int(0 not in allowed)))
    # For a pivot relation j--k look for an alternate path j--u--v--k
    # of opposite parity. Remove all four payments from further use.
    # Edge multiplicities preserve distinct parallel payments.
    from collections import Counter

    ids = {v: i for i, v in enumerate(sorted({v for j, k, _ in edges for v in (j, k)}))}
    edge_list = [(ids[j], ids[k], d) for j, k, d in edges]
    masks = [[0, 0] for _ in ids]
    counts = Counter()
    for j, k, d in edge_list:
        counts[min(j, k), max(j, k), d] += 1
        masks[j][d] |= 1 << k
        masks[k][d] |= 1 << j

    def take(j, k, d):
        key = (min(j, k), max(j, k), d)
        assert counts[key] > 0
        counts[key] -= 1
        if not counts[key]:
            masks[j][d] &= ~(1 << k)
            masks[k][d] &= ~(1 << j)

    count = 0

    def path(j, k, d):
        for a in (0, 1):
            neighbors = masks[j][a] & ~(1 << k)
            while neighbors:
                u = (neighbors & -neighbors).bit_length() - 1
                neighbors &= neighbors - 1
                for b in (0, 1):
                    c = 1 ^ d ^ a ^ b
                    common = masks[u][b] & masks[k][c] & ~(1 << j)
                    if common:
                        v = (common & -common).bit_length() - 1
                        assert len({j, k, u, v}) == 4
                        return [(j, u, a), (u, v, b), (v, k, c)]
        return []

    for j, k, d in edge_list:
        if not masks[j][d] & (1 << k):
            continue
        witness = [(j, k, 1 - d)] if masks[j][1 - d] & (1 << k) else path(j, k, d)
        if witness:
            take(j, k, d)
            for edge in witness:
                take(*edge)
            count += 1
    return count


def price(h, n, build):
    p = h.getLp()
    arc = HERE / "more.json.gz"
    if build:
        h.setOptionValue("threads", 1)
        h.setOptionValue("time_limit", 60.0)
        h.setOptionValue("solve_relaxation", True)
        h.setOptionValue("solver", "ipm")
        node = previous.tree(p, h, 0, {})
        arc.write_bytes(
            gzip.compress(json.dumps([bench.digest(source(n)), node]).encode(), mtime=0)
        )
    digest, node = json.loads(gzip.decompress(arc.read_bytes()))
    assert digest == bench.digest(source(n))
    lower = previous.verify(p, node, {})
    assert float(p.offset_).is_integer()
    for c, lo, hi, kind in zip(
        p.col_cost_, p.col_lower_, p.col_upper_, p.integrality_, strict=True
    ):
        if not c:
            continue
        if lo == hi:
            assert (Q(float(c)) * Q(float(lo))).denominator == 1
        else:
            assert kind == hs.HighsVarType.kInteger and float(c).is_integer()
    return math.ceil(lower)


def main():
    rows = list(
        csv.DictReader(
            (HERE / ("paired" if "--paired" in sys.argv else ".") / "runs.csv").open()
        )
    )
    for n in ["ns1111636", "tanglegram4", "30_70_45_05_100"]:
        h = hs.Highs()
        h.silent()
        assert h.readModel(str(source(n))) != hs.HighsStatus.kError
        p = h.getLp()
        if n == "ns1111636":
            # A free objective column needs zero reduced cost. Price
            # one incident row for each, then check every column.
            a = p.a_matrix_
            y = [0] * p.num_row_
            for j, c in enumerate(p.col_cost_):
                if c:
                    k = a.start_[j]
                    y[a.index_[k]] = round(previous.D * c / a.value_[k])
            z = previous.price(p, y)
        elif n == "tanglegram4":
            z = parity(h)
        else:
            z = price(h, n, "--build" in sys.argv)
        group = [r for r in rows if r["instance"] == n and r["tag"] == "edge"]
        assert len(group) == 3 and all(
            r["sha256"] == bench.digest(source(n)) for r in group
        )
        print(
            n,
            float(z),
            "covers",
            sum(Q(r["dual"]) <= z for r in group),
            "of",
            len(group),
            flush=True,
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main()
