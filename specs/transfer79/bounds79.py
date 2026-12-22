"""Independent exact checks of the color obstruction and minimum hydraulic work."""

from fractions import Fraction as F
from itertools import combinations, product
from math import inf
import run79  # noqa: F401
from model import model


def coloring():
    rows, c, bits, _ = model("chromaticindex1024-7")
    labels = {f"c{k}" for k in range(4)}
    assert bits == set(c) and {j: w for j, w in c.items() if w} == dict.fromkeys(
        labels, 1
    )
    matching = set()
    packing = set()
    for a, b, r in rows:
        if a == b == 1 and set(r.values()) == {1}:
            matching.add(frozenset(r))
        if b == 0 and set(r.values()) == {-1, 1}:
            neg = [j for j in r if r[j] == -1]
            if len(neg) == 1:
                packing.add((neg[0], frozenset(r) - set(neg)))
    # Small obstruction found in the original model. Check every covering
    # equation and all four replicated conflicts for this witness.
    edges = []
    for i, j in combinations(range(12), 2):
        if frozenset(f"x{i}_{j}_{k}" for k in range(4)) in matching:
            edges.append((i, j))
    assert len(edges) == 17
    for k in range(4):
        stars = {
            frozenset(f"x{i}_{j}_{k}" for i, j in edges if v in (i, j))
            for v in range(12)
        }
        covered = {
            s & {f"x{i}_{j}_{k}" for i, j in edges}
            for label, s in packing
            if label == f"c{k}"
        }
        assert stars <= covered
    # In three colors each of the ten full-degree vertices uses every
    # color once. By parity both deficient vertices miss the same color.
    # Complete that edge and enumerate all perfect matchings. A valid
    # coloring would split into three disjoint perfect matchings.
    degree = [sum(v in e for e in edges) for v in range(12)]
    assert sorted(degree) == [2] * 2 + [3] * 10
    edges.append(tuple(v for v, d in enumerate(degree) if d == 2))
    sets = [
        set(m)
        for m in combinations(range(18), 6)
        if len(set().union(*(edges[i] for i in m))) == 12
    ]
    assert sets and all(a & b for a, b in combinations(sets, 2))
    print("color obstruction", len(sets), "pairwise intersecting perfect matchings")
    return 4


def energy():
    rows, c, bits, lower = model("dws008-01")
    assert min(lower.values()) >= 0 and min(c.values()) >= 0

    def var(j):
        return "VAR" + str(j)

    def r(i):
        return {int(j[3:]): a for j, a in rows[i][2].items()}

    def require(i, lo, hi, terms):
        assert rows[i][:2] == (lo, hi) and r(i) == terms, i

    arcs = list(combinations(range(8), 2))
    charged = set()

    def pay(j):
        assert j not in charged
        charged.add(j)
        return F(c[var(j)])

    rate = F(10**9)
    incoming = [[] for _ in range(8)]
    balances = [{} for _ in range(8)]
    require(5720, 22, 22, {309: 1})
    for e, (i, j) in enumerate(arcs):
        flow = 281 + e
        gate = 317 + e
        assert var(gate) in bits
        require(784 + e, -inf, 0, {flow: 1, gate: -30})
        balances[i][flow] = 1
        balances[j][flow] = -1
        row = 5722 + 2 * e
        rise = 90 - F(rows[row][1])
        assert 0 < rise < 90
        require(
            row,
            -inf,
            90 - rise,
            {
                gate: 90,
                309 + i: -1,
                309 + j: 1,
                513 + e: r(row)[513 + e],
                **{197 + 3 * e + t: -1 for t in range(3)},
            },
        )
        assert r(row)[513 + e] > 0
        incoming[j].append((i, F(rise), pay(gate)))
        for k in range(3):
            unit = 3 * e + k
            run = 429 + unit
            buy = 345 + unit
            assert var(run) in bits
            fixed = pay(buy)
            watt = pay(1 + unit)
            require(5787 + 10 * e + 3 * k, -inf, 0, {run: 1, buy: -1})
            start = 820 + 175 * e
            weights = range(961 + 49 * unit, 961 + 49 * (unit + 1))
            flags = range(5077 + 72 * unit, 5077 + 72 * (unit + 1))
            assert all(var(z) in bits for z in flags)
            require(start + k, 0, 0, {run: -1, **dict.fromkeys(weights, 1)})
            require(start + 18 + k, 0, 0, {run: -1, **dict.fromkeys(flags, 1)})
            gain = r(start + 12 + k)
            power = r(start + 15 + k)
            f = r(start + 6 + 2 * k)
            for index, terms, out in [
                (start + 12 + k, gain, 197 + unit),
                (start + 15 + k, power, 1 + unit),
            ]:
                assert (
                    rows[index][:2] == (0, 0)
                    and terms.pop(out) == -1
                    and terms.keys() <= set(weights)
                )
            assert rows[start + 6 + 2 * k][:2] == (-inf, 30)
            assert f.pop(flow) == -1 and f.pop(run) == 30 and f.keys() <= set(weights)
            require(start + 7 + 2 * k, -30, inf, {flow: -1, run: -30, **f})
            triangles = {z: [] for z in flags}
            for t, v in enumerate(weights):
                a = start + 21 + 3 * t + k
                gate_row = r(a)
                assert rows[a][:2] == (-inf, 0) and gate_row.pop(v) == 1
                for z, w in gate_row.items():
                    assert w == -1
                    triangles[z].append(v)
            # Verify every degree-two Bernstein coefficient exactly.
            for tri in triangles.values():
                assert len(tri) == 3
                for a, b in product(tri, repeat=2):
                    numerator = 2 * fixed + watt * (
                        F(power.get(a, 0)) + F(power.get(b, 0))
                    )
                    denominator = F(f.get(a, 0)) * F(gain.get(b, 0)) + F(
                        f.get(b, 0)
                    ) * F(gain.get(a, 0))
                    assert numerator >= 0
                    if denominator > 0:
                        rate = min(rate, numerator / denominator)
    height = [F(0)]
    work = pipe = F(0)
    for j in range(1, 8):
        require(5776 + j, 22, inf, {309 + j: 1})
        require(812 + j, -1.67, -1.67, balances[j])
        height.append(min(height[i] + dh for i, dh, _ in incoming[j]))
        pipe += min(cost for _, _, cost in incoming[j])
        work += F(1.67) * height[j]
    result = pipe + rate * work
    print(
        "hydraulic rate, work, inlets, lower bound",
        float(rate),
        float(work),
        float(pipe),
        float(result),
    )
    return result


if __name__ == "__main__":
    print(coloring())
    print(energy())
