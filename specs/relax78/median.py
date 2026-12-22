"""Verify a complete site dichotomy with Python integer prices."""

import json
from run78 import HERE, TARGETS
from model import model


def verify(point=None):
    rows, cost, bits, lower = model(TARGETS[1])
    sites, roots, tree = json.loads((HERE / "tree.json").read_text())
    assert set(sites) == bits and len(sites) == len(bits) == 100
    assert (
        set(cost.values()) == {1.0, 576.0}
        and all(cost[j] == 1 for j in bits)
        and min(lower.values()) >= 0
    )
    assert rows[0] == (90.0, 90.0, dict.fromkeys(sites, 1.0))
    parents = {}
    for lo, hi, r in rows[1:]:
        assert hi == 1 and sorted(r.values()) == [-1, 1, 1]
        (z,) = [j for j in r if r[j] == -1]
        assert z not in parents and z not in bits
        parents[z] = {j for j in r if j != z}
    # Read each chain backwards. Each auxiliary must pay its weight when
    # the selected sites miss its entire prefix.
    prefixes = {}

    def support(z):
        if z in bits:
            return {z}
        if z not in prefixes:
            prefixes[z] = set.union(*(support(j) for j in parents[z]))
        return prefixes[z]

    distances = []
    assert set(roots) == {z for z, p in parents.items() if p <= bits}
    groups = {z: [] for z in roots}
    for z in parents:
        k = z
        while parents[k] - bits:
            (k,) = parents[k] - bits
        groups[k].append((support(z), int(cost[z])))
    for z in roots:
        group = sorted(groups.pop(z), key=lambda t: len(t[0]))
        assert all(a[0] <= b[0] for a, b in zip(group, group[1:]))
        distances.append([sum(w for p, w in group if s not in p) for s in sites])
    assert not groups and set(parents) == cost.keys() - bits

    def walk(node, yes, free):
        if len(node) == 3:
            j, left, right = node
            assert j in free
            return walk(left, yes, free - {j}) + walk(right, yes | {j}, free - {j})
        assert len(node) == len(roots) and all(type(v) is int for v in node)
        need = 10 - len(yes)
        assert 0 <= need <= len(free)
        if need in (0, len(free)):
            opened = yes | (free if need else set())
            assert 90 + sum(min(row[j] for j in opened) for row in distances) >= 423
        else:

            def saving(j):
                return sum(max(0, v - 256 * row[j]) for v, row in zip(node, distances))

            discounts = sum(map(saving, yes)) + sum(
                sorted(map(saving, free), reverse=True)[:need]
            )
            assert 90 * 256 + sum(node) - discounts > 422 * 256
        return 1

    leaves = walk(tree, set(), set(range(len(sites))))
    print("median leaves", leaves)
    if point is not None:
        assert set(point) <= cost.keys() and set(point.values()) == {1}
        assert all(
            lo <= sum(v * point.get(j, 0) for j, v in r.items()) <= hi
            for lo, hi, r in rows
        )
        assert sum(int(cost[j]) for j in point) == 423
    return 423


if __name__ == "__main__":
    print(verify())
