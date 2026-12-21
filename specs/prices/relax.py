"""Independent cut generation on two pinned MPS graphs, solved with HiGHS."""

from collections import defaultdict
import json
import csv
import highspy as hs
import numpy as np
from verify import HERE, matrix, digest, linear_models


def add(model, rows):
    for terms, rhs in rows:
        assert (
            model.addRow(
                rhs,
                hs.kHighsInf,
                len(terms),
                [j for j, _ in terms],
                [v for _, v in terms],
            )
            == hs.HighsStatus.kOk
        )
    model.run()
    assert model.getModelStatus() == hs.HighsModelStatus.kOptimal


def timetable(model):
    lp, row = matrix(model)
    arcs = []
    res = lp.col_cost_.copy()
    graph = defaultdict(list)
    for i in range(0, 1046, 2):
        assert row(i) == row(i + 1)
        cols = {c: j for j, c in row(i)}
        u, v, z = cols[-1], cols[1], cols[60]
        w = int(lp.col_cost_[z] / 60)
        lo, hi = lp.row_lower_[i], lp.row_upper_[i + 1]
        assert int(lo) == lo and int(hi) == hi and int(lp.integrality_[z]) == 1
        arcs.append((u, v, int(lo), int(hi), w))
        for j, c in row(i):
            res[j] -= w * c
        if w or lo == hi:
            graph[u].append((v, i // 2, 1))
            graph[v].append((u, i // 2, -1))
    assert not np.any(res)
    h = hs.Highs()
    h.setOptionValue("threads", 1)
    h.silent()
    for u, v, d, b, w in arcs:
        h.addCol(w, 0, b - d, 0, [], [])
    rows = set()

    def walk(a, target, closing, seen, total, edges):
        u, v, d, b, w = arcs[closing]
        if a == target:
            if w or d == b:
                total -= d
                edges = edges + [(closing, -1)]
                d = b = 0
            if (total - d) % 60 <= b - d:
                return
            plus = (d - total) % 60
            minus = (total - b) % 60
            pos = sum(arcs[j][3] - arcs[j][2] for j, s in edges if s == 1)
            neg = sum(arcs[j][3] - arcs[j][2] for j, s in edges if s == -1)
            if neg < minus:
                co, rhs = edges, plus
            elif pos < plus:
                co, rhs = [(j, -s) for j, s in edges], minus
            else:
                co, rhs = (
                    [(j, minus if s == 1 else plus) for j, s in edges],
                    plus * minus,
                )
            rows.add((tuple(sorted((j, c) for j, c in co if arcs[j][4])), rhs))
        elif len(edges) < 13:
            for nxt, j, s in graph[a]:
                if nxt not in seen and j != closing and (j > closing or b - d > 10):
                    walk(
                        nxt,
                        target,
                        closing,
                        seen | {nxt},
                        total + s * arcs[j][2],
                        edges + [(j, s)],
                    )

    for i, (u, v, *_) in enumerate(arcs):
        walk(u, v, i, {u}, 0, [])
    add(h, sorted(rows))
    return dict(
        cuts=len(rows),
        lower=sum(w * d for u, v, d, b, w in arcs) + h.getObjectiveValue(),
    )


def network(h):
    lp, row = matrix(h)
    assert lp.num_col_ == 2013 and lp.num_row_ == 233
    balances = np.array(lp.row_lower_[:50], int)
    assert np.array_equal(balances, lp.row_upper_[:50])
    ends = defaultdict(dict)
    for i in range(50):
        for j, c in row(i):
            assert abs(c) == 1
            ends[j][int(c)] = i
    caps = np.array([6, 12, 24, 36, 48, 72, 96, 144, 216])
    arcs = []
    for i in range(183):
        r = row(50 + i)
        assert lp.row_upper_[50 + i] == 0 and [c for _, c in r] == list(-caps) + [1, 1]
        assert [j for j, c in r[:-2]] == list(range(i * 9, i * 9 + 9))
        x, y = r[-2][0], r[-1][0]
        a, b = ends[x][-1], ends[x][1]
        assert ends[y] == {-1: b, 1: a}
        arcs.append((a, b, x, y))
    assert all(int(t) == int(j < 1647) for j, t in enumerate(lp.integrality_))
    assert np.min(lp.col_lower_) >= 0
    n = lp.num_col_
    h.changeColsIntegrality(
        n, np.arange(n, dtype=np.int32), np.zeros(n, dtype=np.uint8)
    )
    h.setOptionValue("threads", 1)
    add(h, [])
    added = set()
    trace = []
    for _ in range(25):
        x = np.array(h.getSolution().col_value)
        loads = x[:1647].reshape(-1, 9)
        graph = defaultdict(set)
        for a, b, f, g in arcs:
            if x[f] + x[g] > 1e-5:
                graph[a].add(b)
                graph[b].add(a)
        candidates = []
        seen = set()
        queue = [frozenset([i]) for i in range(50)]
        prices = {}
        for shore in queue:
            if len(seen) >= 1500:
                break
            if shore in seen:
                continue
            seen.add(shore)
            if len(shore) < 10:
                for v in sorted(set.union(*(graph[i] for i in shore)) - shore):
                    queue.append(shore | {v})
            net = sum(balances[i] for i in shore)
            d = abs(int(net))
            if not d:
                continue
            if d not in prices:
                units = np.unique(np.r_[caps, d])[:, None]
                rem = (d - 1) % units + 1
                rhs = ((d - 1) // units + 1) * rem
                co = np.minimum(
                    rhs, caps // units * rem + np.minimum(rem, caps % units)
                )
                prices[d] = co, rhs.ravel(), co @ loads.T
            co, rhs, fee = prices[d]
            links = [
                (i, f if (b in shore) == (net > 0) else g)
                for i, (a, b, f, g) in enumerate(arcs)
                if (a in shore) != (b in shore)
            ]
            if not links:
                continue
            idx, flows = zip(*links)
            costs = fee[:, idx]
            use = x[list(flows)]
            violation = rhs - np.minimum(costs, use).sum(axis=1)
            for k in np.flatnonzero(violation > 1e-6):
                chosen = tuple((i, f if x[f] < fee[k, i] else None) for i, f in links)
                key = d, k, chosen
                if key not in added:
                    candidates.append((violation[k] / rhs[k], key))
        cuts = []
        for _, key in sorted(candidates, key=lambda t: -t[0]):
            if key in added:
                continue
            added.add(key)
            d, k, chosen = key
            co, rhs, _ = prices[d]
            terms = []
            for i, f in chosen:
                if f is not None:
                    terms.append((f, 1))
                else:
                    terms.extend((i * 9 + j, c) for j, c in enumerate(co[k]))
            cuts.append((terms, rhs[k]))
            if len(cuts) >= 120:
                break
        if not cuts:
            break
        add(h, cuts)
        trace.append(h.getObjectiveValue())
        if trace[-1] >= 3238:
            break
    return dict(cuts=len(added), lower=h.getObjectiveValue(), trace=trace)


if __name__ == "__main__":
    result = {}
    for name, check in [("ic97_potential", timetable), ("50v-10", network)]:
        path = linear_models()[name]
        rows = [
            r
            for r in csv.DictReader((HERE / "forest0.csv").open())
            if r["instance"] == name
        ]
        assert digest(path) == rows[0]["sha256"]
        m = hs.Highs()
        m.silent()
        assert m.readModel(str(path)) == hs.HighsStatus.kOk
        result[name] = check(m)
        assert result[name]["lower"] >= float(rows[0]["forest_lb"]) - 1e-6
    print(json.dumps(result, indent=2))
