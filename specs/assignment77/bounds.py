"""Reconstruct both lower bounds independently on the original MPS rows."""

from collections import defaultdict
import json
from itertools import combinations
import highspy as hs
import numpy as np
from run77 import HERE, NAMES, source
from run import check_lp


def matrix(name):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(name))) == hs.HighsStatus.kOk
    h.ensureRowwise()
    lp = h.getLp()
    assert lp.offset_ == 0 and lp.sense_ == hs.ObjSense.kMinimize
    assert set(lp.col_lower_) == {0}
    cn = lp.col_names_
    assert len(set(cn)) == len(cn)
    a = lp.a_matrix_
    ptr, idx, val = a.start_, a.index_, a.value_
    rows = []
    for lo, hi, s, t in zip(lp.row_lower_, lp.row_upper_, ptr, ptr[1:]):
        terms = {cn[idx[k]]: val[k] for k in range(s, t)}
        assert len(terms) == t - s
        rows.append((lo, hi, terms))
    assert all(float(v).is_integer() for v in lp.col_cost_)
    h.ensureColwise()
    return (
        h.getLp(),
        rows,
        dict(zip(cn, map(int, lp.col_cost_))),
        {c for c, t in zip(cn, lp.integrality_) if t == hs.HighsVarType.kInteger},
    )


def tree():
    lp, rows, cost, switches = matrix(NAMES[0])
    assert all(v == 1 for c, v in zip(lp.col_names_, lp.col_upper_) if c in switches)
    assert min(cost.values()) >= 0
    active = set()
    tails, heads, fees = {}, {}, {}
    paid = set()
    roots = []
    for i, (lo, hi, r) in enumerate(rows):
        if lo == hi:
            if lo < 0:
                roots.append(i)
            if lo != 0:
                active.add(i)
            for j, a in r.items():
                assert j not in switches and a in (1, -1)
                side = heads if a == 1 else tails
                assert j not in side
                side[j] = i
        else:
            assert len(r) == 2 and hi == 0
            (y,) = r.keys() & switches
            (x,) = r.keys() - switches
            assert x not in fees and y not in paid and r[x] == 1 and r[y] < 0
            fees[x] = cost[y]
            paid.add(y)
    assert (
        paid == switches
        and heads.keys() == tails.keys() == fees.keys() == cost.keys() - switches
    )
    (root,) = roots
    inbound = defaultdict(set)
    for x, v in heads.items():
        inbound[v].add(x)
    # Ascend on the original directed graph. Save every cut, then
    # recompute the charge on every arc using the original prices.
    residual = fees.copy()
    cuts = []
    while active != {root}:
        for t in sorted(active - {root}):
            nodes = {t}
            while True:
                reach = {
                    tails[x] for i in nodes for x in inbound[i] if residual[x] == 0
                }
                if reach <= nodes:
                    break
                nodes.update(reach)
            if len(nodes & active) > 1:
                active.remove(t)
                continue
            entering = {x for i in nodes for x in inbound[i] if tails[x] not in nodes}
            price = min(residual[x] for x in entering)
            assert (
                price > 0 and root not in nodes and sum(rows[i][0] for i in nodes) > 0
            )
            cuts.append((nodes, price))
            for x in entering:
                residual[x] -= price
    for x, w in fees.items():
        assert sum(p for s, p in cuts if heads[x] in s and tails[x] not in s) <= w
    total = sum(p for _, p in cuts)
    print("directed cuts", len(cuts), "value", total)
    return total


def patterns():
    lp, rows, cost, binary = matrix(NAMES[1])
    assert set(lp.col_upper_) == {1}
    assert all(set(row.values()) == {1} for _, _, row in rows)
    assert all(w >= 0 for j, w in cost.items() if j not in binary)
    cert = json.loads((HERE / "witness.json").read_text())
    byvar = defaultdict(list)
    conflicts = set()
    for i, (_, hi, r) in enumerate(rows):
        if hi == 1:
            conflicts.update(combinations(sorted(binary & r.keys()), 2))
        for j in r:
            byvar[j].append(i)
    scale = 65536
    paid = set()
    bits = {}
    domains = []
    for (slack, cols), weights in zip(cert["group"], cert["bits"], strict=True):
        (i,) = byvar[slack]
        lo, _, r = rows[i]
        assert slack not in binary | paid and lo == 1 and r.keys() == {slack, *cols}
        paid.add(slack)
        local = {0: 0}
        for j, b in zip(cols, weights, strict=True):
            assert (
                j in binary - bits.keys()
                and b in (1, 2, 4, 8, 16, 32)
                and b not in local
            )
            bits[j] = b
            local.update({mask + b: v + scale * cost[j] for mask, v in local.items()})
        local[0] = scale * cost[slack]
        domains.append(local)
    assert bits.keys() == binary
    fees = {tuple(ids): [0] * 64 for ids in cert["factor"]}
    assert len(fees) == len(cert["factor"])

    def slots(ids):
        assert len(ids) == len(set(ids)) and all(0 <= i < len(domains) for i in ids)
        return {j for i in ids for j in cert["group"][i][1]}

    for penalty, ids in cert["map"]:
        assert penalty not in binary | paid
        paid.add(penalty)
        (i,) = byvar[penalty]
        lo, _, r = rows[i]
        assert lo == 1
        (flag,) = r.keys() - binary - {penalty}
        (k,) = set(byvar[flag]) - {i}
        lower, upper, current = rows[k]
        assert lower == upper == 1 and current.keys() - binary == {flag}
        # An occupied current slot forces flag to zero. All neighbors
        # absent then forces the priced variable to one.
        cells = slots(ids)
        a = current.keys() & binary
        b = r.keys() & binary
        (here,) = {bits[j] for j in a}
        near = {bits[j] for j in b}
        assert a == {j for j in cells if bits[j] == here}
        assert b == {j for j in cells if bits[j] in near}
        for mask in range(64):
            if mask & here and not mask & sum(near):
                fees[tuple(ids)][mask] += scale * cost[penalty]
    total = 0
    for ids, prices in zip(cert["factor"], cert["prices"], strict=True):
        for j, k in combinations(sorted(slots(ids)), 2):
            assert bits[j] != bits[k] or (j, k) in conflicts
        # Recompute each local minimum by assigning groups in reverse.
        # Every message is credited once and subtracted once.
        states = {0: 0}
        for i, p in reversed(list(zip(ids, prices, strict=True))):
            assert len(p) == 64 and all(type(v) is int for v in p)
            adj = domains[i]
            for s in adj:
                adj[s] -= p[s]
            nxt = {}
            for mask, v in states.items():
                for s in adj:
                    if mask & s:
                        continue
                    w = v + p[s]
                    if mask + s not in nxt or w < nxt[mask + s]:
                        nxt[mask + s] = w
            states = nxt
        total += min(v + fees[tuple(ids)][s] for s, v in states.items())
    total += sum(min(d.values()) for d in domains)
    assert total == cert["bound"][-1][2]
    for (_, _, z), point in zip(cert["search"], cert["point"], strict=True):
        selected = set(point)
        assert selected <= cost.keys()
        assert (
            check_lp(lp, np.array([float(j in selected) for j in lp.col_names_]), z)
            == 0
        )
    print("factor prices", total, "/", scale, "=", total / scale)
    # For fixed binary slots all private penalties attain integral
    # minima. Equivalently, the projected lower estimator is integral.
    return -(-total // scale)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    print(tree(), patterns())
