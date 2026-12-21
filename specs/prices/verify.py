"""Independent checks on the pinned MPS files. Run from repository root."""

import csv
import itertools
import json
import math
import sys
from pathlib import Path

import highspy as hs
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "roadmap"))
from campaign import check_lp, digest, linear_models, run  # noqa: E402


def matrix(model):
    model.ensureRowwise()
    lp = model.getLp()
    assert lp.offset_ == 0 and lp.sense_ == hs.ObjSense.kMinimize
    a = lp.a_matrix_

    def row(i):
        return [
            (int(a.index_[k]), a.value_[k]) for k in range(a.start_[i], a.start_[i + 1])
        ]

    return lp, row


def common(model):
    lp, row = matrix(model)
    a = np.zeros((195, 270), dtype=np.int64)
    assert np.isneginf(lp.row_lower_).all() and not np.any(lp.col_lower_)
    for i in range(195):
        for j, v in row(i):
            assert int(v) == v
            a[i, j] = v
    assert all(int(k) == int(j >= 20) for j, k in enumerate(lp.integrality_))
    c = lp.col_cost_.astype(np.int64)
    d = np.array(lp.row_upper_).astype(np.int64)
    assert np.array_equal(c, lp.col_cost_) and np.array_equal(d, lp.row_upper_)
    caps = np.array(lp.col_upper_)
    for i in range(75, 195):
        ((j, v),) = row(i)
        assert v == 1
        caps[j] = min(caps[j], d[i])
    assert (a[:75, :20] == -1).all() and (caps[20:95] == 1).all()
    assert (c[:20] >= 0).all() and (caps[:20] % 1 == 0).all()
    assert np.array_equal(a[:75, 195:], -100 * np.eye(75)) and (c[195:] == 100).all()
    b = a[:75, 20:95].diagonal()
    assert np.array_equal(a[:75, 20:95], np.diag(b))
    # Price every row at one. Enumerate the relaxation with no shared
    # production using a separate vector of all marginal purchase prices.
    reduced = c + a[:75].sum(axis=0)
    assert (reduced[:20] >= 0).all() and (reduced[95:195] > 0).all()
    floor = int(
        reduced[95:195].min() + np.minimum(0, reduced[20:95]).sum() - d[:75].sum()
    )
    fees = np.sort(np.repeat(c[:20], caps[:20].astype(int))).cumsum()

    def value(t):
        need = np.maximum(0, (b - t - d[:75] + 99) // 100)
        charges = np.where(need <= caps[195:], c[20:95] + 100 * need, 0)
        return int(np.minimum(0, charges).sum())

    assert (d[:75] >= 0).all()
    z, t = min((int(f) + value(i), i) for i, f in enumerate(np.r_[0, fees]))
    assert floor >= z
    return dict(minimum=z, total=t, other_branch=floor, levels=len(fees) + 1)


def support(model):
    model.setOptionValue("solve_relaxation", True)
    model.run()
    selected = np.flatnonzero(np.array(model.getSolution().col_value[:-1]) > 1e-7)
    lp, row = matrix(model)
    assert row(0) == [(j, 1.0) for j in range(150)] and lp.row_upper_[0] == 15
    a = np.zeros((11, 151))
    for i in range(11):
        for j, v in row(i + 1):
            a[i, j] = v
    assert (
        (a[:, 150] == 1).all()
        and (lp.col_cost_[:150] == 1e-5).all()
        and lp.col_cost_[150] == 1
    )
    sets = np.array(list(itertools.combinations(selected, 15)))
    deficits = np.array(lp.row_lower_[1:])[:, None] - a[:, sets].sum(axis=2)
    z = float(deficits.max(axis=0).min() + 15e-5)
    return dict(support=len(selected), subsets=len(sets), restricted_minimum=z)


def routes(model):
    lp, row = matrix(model)
    # Customer prices in tenths. Certify them by forward time expansion
    # retaining EVERY predecessor. Rust computes backward suffix pairs.
    prices = [
        0,
        -28,
        52,
        23,
        81,
        79,
        20,
        -20,
        18,
        55,
        71,
        42,
        67,
        -18,
        12,
        30,
        36,
        20,
        -5,
        23,
        19,
        98,
        30,
        68,
        58,
        4,
        20,
        44,
        54,
        55,
        135,
        103,
        152,
        68,
        168,
        118,
    ]
    assert (np.array(lp.col_lower_) >= 0).all() and (lp.col_cost_ >= 0).all()
    arcs = {}
    for i in range(45, 225):
        assert lp.row_lower_[i] == lp.row_upper_[i] == 0
        for j, v in row(i):
            assert (
                abs(v) == 1 and int(lp.integrality_[j]) == 1 and lp.col_upper_[j] == 1
            )
            arcs.setdefault(j, {})[int(v)] = i - 45
    for i in range(5, 40):
        assert lp.row_lower_[i] == lp.row_upper_[i] == 1
        assert dict(row(i)) == {j: 1 for j, e in arcs.items() if e[-1] // 5 == i - 4}
    delay = {}
    for i in range(4295, 6770):
        terms = dict(row(i))
        j = next(j for j, v in terms.items() if v == 500)
        u, v = arcs[j][1], arcs[j][-1]
        assert terms == {j: 500, u: 1, v: -1}
        delay[j] = 500 - lp.row_upper_[i]
    graph = [{} for _ in prices]
    for j, e in arcs.items():
        u, v = e[1], e[-1]
        a, b = u // 5, v // 5
        cost = lp.col_cost_[j]
        assert cost == int(cost) and u % 5 == v % 5
        d = delay.get(j, lp.col_lower_[v] - lp.col_upper_[u]) if a and b else 0
        assert int(d) == d and (d > 0 or not a or not b)
        old = graph[a].setdefault(b, (int(10 * cost) - prices[b], int(d)))
        assert old == (int(10 * cost) - prices[b], d)
    lo = np.array(lp.col_lower_[:180]).reshape(-1, 5).min(axis=1)
    hi = np.array(lp.col_upper_[:180]).reshape(-1, 5).max(axis=1)
    assert (lo % 1 == 0).all() and (hi % 1 == 0).all()
    layers = [{} for _ in range(481)]
    for j, (c, _) in graph[0].items():
        layers[int(lo[j])][0, j] = c
    best = math.inf
    for t, states in enumerate(layers):
        for (prev, a), z in states.items():
            for b, (c, d) in graph[a].items():
                if not b:
                    best = min(best, z + c)
                elif b != prev and t + d <= hi[b]:
                    layer = layers[max(t + d, int(lo[b]))]
                    layer[a, b] = min(layer.get((a, b), math.inf), z + c)
    assert best >= 0
    return dict(
        prices=prices[1:],
        tenths=sum(prices),
        least_reduced=best,
        states=sum(map(len, layers)),
        minimum=math.ceil(sum(prices) / 10),
    )


def cyclic(model):
    lp, row = matrix(model)
    # Integer min-plus matrix products, including every start stock.
    # Read the coefficients as decimal hundredths in the pinned MPS.
    assert np.flatnonzero(lp.col_cost_).tolist() == [924, 925, 926]
    assert all(np.array(lp.col_cost_[924:927]) == 1)
    assert all(np.array(lp.col_lower_[:924]) == 0) and all(
        np.array(lp.col_lower_[927:]) == 0
    )
    assert all(int(t) == 1 for t in lp.integrality_[927:])
    g = {}
    for i in range(997, 1193):
        (j, v) = row(i)[-1]
        assert v == -25000 and lp.row_upper_[i] == 0
        for q, c in row(i)[:-1]:
            assert c == 1 and q not in g
            g[q] = j
    gates = sorted(set(g.values()))
    assert all(dict(row(0))[j] == -8000 for j in gates)
    c = dict(row(2))
    assert all(np.array(lp.row_lower_[:3]) == 0) and all(
        np.array(lp.row_upper_[:3]) == 0
    )
    for i in range(3):
        assert dict(row(i))[924 + i] == 1
        assert all(v < 0 for j, v in row(i) if j != 924 + i)
    for j in range(462):
        assert row(73 + j) == [(j, 1), (462 + j, 1)] and lp.row_upper_[73 + j] == 4500
        assert (
            row(535 + j) == [(j, 1), (927 + j, -4500)] and lp.row_upper_[535 + j] == 0
        )
        assert dict(row(1))[927 + j] == -250 and round(-100 * c[j]) / 100 == -c[j]
    demand = {}
    for k in range(1193, 1655):
        j = row(k)[0][0]
        d = -2 * lp.row_lower_[k]
        assert int(d) == d > 0 and lp.row_lower_[k] == lp.row_upper_[k]
        demand[j] = int(d)
    masks = np.arange(1 << len(gates))
    scores = np.array([1600000 * int(m).bit_count() for m in masks])
    beg = 0
    huge = 10**12
    for i in range(1639, 1655):
        end = row(i)[0][0] + 1
        for j in range(beg, end):
            nxt = j + 1 if j + 1 < end else beg
            assert dict(row(i if nxt == beg else 1193 + j - (i - 1639))) == {
                j: -1,
                462 + j: -1,
                462 + nxt: 1,
            }

        def levels(j):
            candidates = {0}
            a, b = 0, 9000
            for k in range(end - beg):
                a += demand[beg + (j + k - beg) % (end - beg)]
                b -= demand[beg + (j - k - 1 - beg) % (end - beg)]
                if a <= 9000 - demand[beg + (j - 1 - beg) % (end - beg)]:
                    candidates.add(a)
                if b >= 0:
                    candidates.add(b)
            return np.array(sorted(candidates))

        opts = sorted({g[j] for j in range(beg, end)})
        idx = sum(((masks >> gates.index(a)) & 1) << j for j, a in enumerate(opts))
        count = 1 << len(opts)
        w = len(levels(beg))
        dp = np.full((count, w, w), huge)
        ix = np.arange(w)
        dp[:, ix, ix] = 0
        for j in range(beg, end):
            q = levels(j + 1)[None, :] - levels(j)[:, None] + demand[j]
            active = (np.arange(count) >> opts.index(g[j])) & 1
            fee = np.where(
                q == 0,
                0,
                np.where(
                    (q > 0) & (active[:, None, None] == 1),
                    50000 + round(-100 * c[j]) * q,
                    huge,
                ),
            )
            dp = np.min(dp[:, :, :, None] + fee[:, None, :, :], axis=2)
        scores += dp[:, ix, ix].min(1)[idx]
        beg = end
    return dict(minimum=int(scores.min()) / 200, masks=len(masks), cycles=16)


def forest(model):
    """Re-root at vertex zero and evaluate all partitions with NumPy."""
    lp, row = matrix(model)
    supply = np.array(lp.row_lower_[:16], dtype=int)
    assert np.array_equal(supply, lp.row_upper_[:16]) and not supply.sum()
    assert np.maximum(supply, 0).sum() == 1000
    cost = lp.col_cost_.astype(np.int64)
    assert np.array_equal(lp.col_cost_, cost) and (cost >= 0).all()
    assert not np.any(lp.col_lower_) and all(
        int(t) == (i >= 240) for i, t in enumerate(lp.integrality_)
    )
    assert np.array_equal(lp.col_upper_, [1000] * 240 + [1] * 240)
    edge = np.zeros((16, 240), dtype=int)
    for i in range(16):
        for j, v in row(i):
            assert abs(v) == 1
            edge[i, j] = v
    fixed = np.full((16, 16), 10**10, dtype=np.int64)
    per = np.zeros_like(fixed)
    for j in range(240):
        assert row(j + 16) == [(j, 1), (j + 240, -1000)] and lp.row_upper_[j + 16] == 0
        (a,) = np.flatnonzero(edge[:, j] == -1)
        (b,) = np.flatnonzero(edge[:, j] == 1)
        assert fixed[a, b] == 10**10
        fixed[a, b], per[a, b] = cost[j + 240], cost[j]
    # The table stores the cheapest cost for all external attachment
    # points. All unordered splits use the side lacking the highest bit.
    dp = np.zeros((32768, 16), dtype=np.int64)
    bits = 1 << np.arange(15)
    subsets = [np.array([0], dtype=int)]
    for mask in range(1, 32768):
        bit = 1 << (mask.bit_length() - 1)
        left = subsets[mask - bit]
        if mask < 16384:
            subsets.append(np.r_[left, left + bit])
        inside = np.flatnonzero(mask & bits) + 1
        load = supply[inside].sum()
        single = dp[mask ^ bits[inside - 1], inside]
        if load:
            links = (
                fixed[:, inside] + abs(load) * per[:, inside]
                if load > 0
                else fixed[inside, :].T - load * per[inside, :].T
            )
            dp[mask] = (links + single).min(axis=1)
        else:
            dp[mask] = single.min()
        if len(left) > 1:
            split = (dp[left[1:]] + dp[mask ^ left[1:]]).min(axis=0)
            dp[mask] = np.minimum(dp[mask], split)
    return dict(minimum=int(dp[-1, 0]), masks=len(dp))


if __name__ == "__main__":
    binary = Path(sys.argv[1])
    report = {"binary": digest(binary)}
    checks = {
        "k16x240b": forest,
        "mas76": support,
        "mik-250-20-75-4": common,
        "neos-1456979": routes,
        "neos-3627168-kasai": cyclic,
    }
    hashes = {
        r["instance"]: r["sha256"]
        for r in csv.DictReader((HERE / "prices0.csv").open())
    }
    for name, verify in checks.items():
        path = linear_models()[name]
        assert digest(path) == hashes[name]
        h = hs.Highs()
        h.silent()
        assert h.readModel(str(path)) == hs.HighsStatus.kOk
        lp = h.getLp()
        verified = verify(h)
        sol, _ = run([binary, path, "hxTimeLimit=2"], 2)
        x = np.array([sol["decisions"][k] for k in lp.col_names_])
        error = check_lp(lp, x, sol["objective"])
        assert error <= 1e-6
        if name == "mas76":
            assert abs(verified["restricted_minimum"] - sol["objective"]) < 1e-6
        else:
            assert sol["status"] == "Optimal"
            assert all(
                abs(sol[k] - verified["minimum"]) < 1e-6
                for k in ("objective", "dual_bound")
            )
        report[name] = dict(verified, sha256=hashes[name], violation=error)
    print(json.dumps(report, indent=2))
