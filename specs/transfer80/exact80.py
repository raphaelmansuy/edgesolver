"""Re-solve each distinct zero-cost circulation support in exact arithmetic."""

from collections import defaultdict, deque
from fractions import Fraction as F
import gzip
import json
from math import inf
import highspy as hs
from bounds80 import model, HERE


def certify(lp, rows, point):
    cols = lp.col_names_
    lo, hi = lp.col_lower_, lp.col_upper_
    x = [0] * len(cols)
    active = {}
    for j, t in enumerate(lp.integrality_):
        value = point.get(cols[j], 0)
        if t == hs.HighsVarType.kInteger:
            assert value in (0, 1)
            x[j] = int(value)
        elif value:
            active[j] = [F(lo[j]), F(hi[j])]
    incident = defaultdict(list)
    equations = defaultdict(list)
    rl, ru = lp.row_lower_, lp.row_upper_
    for i, r in enumerate(rows):
        free = [j for j in r if j in active]
        if not free:
            continue
        const = sum(F(c) * x[j] for j, c in r.items() if x[j])
        if rl[i] == ru[i] == 0:
            assert const == 0
            for j in free:
                assert abs(r[j]) == 1
                incident[j].append(i)
                equations[i].append(j)
        else:
            (j,) = free
            assert r[j] == 1
            if rl[i] != -inf:
                active[j][0] = max(active[j][0], F(rl[i]) - const)
            if ru[i] != inf:
                active[j][1] = min(active[j][1], F(ru[i]) - const)
    signs = {}
    for root in equations:
        if root in signs:
            continue
        signs[root] = 1
        q = [root]
        for i in q:
            for j in equations[i]:
                a, b = incident[j]
                v = a + b - i
                s = -signs[i] * int(rows[i][j] * rows[v][j])
                if v not in signs:
                    signs[v] = s
                    q.append(v)
                assert signs[v] == s
    # All column endpoints are dyadic. Subtract the exact lower flows,
    # then saturate super-source demands in arbitrary precision integers.
    scale = max(v.denominator for pair in active.values() for v in pair)
    adj = defaultdict(list)
    cap = []

    def add(u, v, c):
        ref = len(cap)
        adj[u].append((v, ref))
        adj[v].append((u, ref + 1))
        cap.extend([c, 0])
        return ref

    balance = defaultdict(int)
    arcs = {}
    for j, (a, b) in active.items():
        assert a <= b and scale % a.denominator == scale % b.denominator == 0
        u, v = incident[j]
        if signs[u] * rows[u][j] < 0:
            u, v = v, u
        f = int(a * scale)
        balance[u] -= f
        balance[v] += f
        arcs[j] = add(u, v, int((b - a) * scale))
    for u, r in balance.items():
        if r > 0:
            add(-1, u, r)
        if r < 0:
            add(u, -2, -r)
    while True:
        prev = {-1: None}
        q = deque([-1])
        while q and -2 not in prev:
            u = q.popleft()
            for v, k in adj[u]:
                if v not in prev and cap[k]:
                    prev[v] = u, k
                    q.append(v)
        if -2 not in prev:
            break
        v = -2
        path = []
        while v != -1:
            v, k = prev[v]
            path.append(k)
        d = min(cap[k] for k in path)
        for k in path:
            cap[k] -= d
            cap[k ^ 1] += d
    assert all(cap[k] == 0 for _, k in adj[-1])
    for j, k in arcs.items():
        x[j] = active[j][0] + F(cap[k ^ 1], scale)
    assert all(a <= v <= b for a, v, b in zip(lo, x, hi))
    assert sum(F(c) * v for c, v in zip(lp.col_cost_, x)) == 0
    for a, r, b in zip(rl, rows, ru):
        assert a <= sum(F(c) * x[j] for j, c in r.items() if x[j]) <= b


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    lp, rows = model("cbs-cta")
    seen = set()
    for name in ["points", "strict"]:
        data = json.loads(gzip.decompress((HERE / (name + ".json.gz")).read_bytes()))
        for key, point in data.items():
            if "-cbs-cta-" in key and key.endswith("-edge") and "base" not in key:
                support = frozenset(point)
                if support not in seen:
                    certify(lp, rows, point)
                    seen.add(support)
    assert seen
    print("Exact feasible zero-cost solutions on", len(seen), "distinct supports")
