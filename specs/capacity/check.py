"""Independent expanded LP checks on the original matrices of three MIPLIB inputs."""

import json
import sys
from pathlib import Path

import highspy as hs
import numpy as np
from scipy import sparse
from scipy.sparse.csgraph import breadth_first_order, maximum_flow

SPECS = Path(__file__).resolve().parents[1]
for d in ["roadmap", "dual"]:
    sys.path.insert(0, str(SPECS / d))
from campaign import digest, linear_models  # noqa: E402
from witness import read, objective  # noqa: E402


def matrix(lp):
    a = lp.a_matrix_
    return sparse.csr_matrix(
        (a.value_, a.index_, a.start_), shape=(lp.num_row_, lp.num_col_)
    )


def solve(h):
    h.run()
    assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
    h.ensureRowwise()
    lp = h.getLp()
    x = np.asarray(h.getSolution().col_value)
    ax = matrix(lp) @ x
    v = max(
        0.0,
        max(lp.row_lower_ - ax),
        max(ax - lp.row_upper_),
        max(lp.col_lower_ - x),
        max(x - lp.col_upper_),
    )
    cost = float(lp.offset_ + np.dot(x, lp.col_cost_))
    assert v < 1e-6 and abs(h.getObjectiveValue() - cost) < 1e-6
    return x, dict(objective=cost, residual=float(v), rows=lp.num_row_)


def shores(B, limit):
    # Grow connected vertex sets directly from the undirected incidence graph.
    nbr = [set(np.flatnonzero(row < 0)) for row in B @ B.T]
    level = {frozenset([i]) for i in range(len(nbr))}
    for _ in range(limit):
        yield from sorted(map(sorted, level))
        level = {s | {i} for s in level for j in s for i in nbr[j] - s}


def covers(d, c):
    # Integer capacities can be truncated at the demand. Rescale ordinary
    # cover MIR coefficients back to integers before passing them to HiGHS.
    c = np.asarray(c)
    for u in [d, *c]:
        q, r = divmod(d, int(u))
        if not r:
            yield d, np.minimum(c, d)
        else:
            b = (q + 1) * r
            yield b, np.minimum(b, r * (c // u) + np.minimum(c % u, r))


def relax(h, name, projected=False):
    lp = h.getLp()
    A = matrix(lp)
    rhs = np.asarray(lp.row_lower_)
    start = []
    cols = []
    val = []
    lower = []

    def add(b, j, v):
        start.append(len(val))
        lower.append(b)
        cols.extend(j)
        val.extend(v)

    if name == "n5-3":
        # Independent full formulation. Keep all original commodity flows,
        # aggregate capacities and auxiliary definitions. No path potentials.
        assert A.shape == (1062, 2550)
        D = rhs[:893].reshape(19, 47).astype(int)
        assert np.array_equal(D.ravel(), rhs[:893])
        assert np.array_equal(D.ravel(), lp.row_upper_[:893])
        assert np.all(D.sum(axis=0) == 0) and np.all(np.count_nonzero(D, axis=0) == 2)
        assert np.array_equal(lp.col_cost_[2400:], np.tile([100, 200, 300], 50))
        B = A[:893:47, :2350:47].toarray().astype(int)
        assert np.all(
            (sparse.kron(B, sparse.eye(47), format="csr") != A[:893, :2350]).getnnz(
                axis=0
            )
            == 0
        )
        cap = [7, 31, 255]
        for i in range(50):
            y = np.arange(2400 + 3 * i, 2403 + 3 * i)
            load = A[893 + i]
            assert np.array_equal(load.indices, np.r_[47 * i : 47 * i + 47, y])
            assert np.array_equal(load.data, np.r_[np.ones(47), -np.array(cap)])
            assert lp.row_upper_[893 + i] == 0
            for k, d in enumerate(D.max(axis=0)):
                add(0, [47 * i + k, *y], [-1, *np.minimum(cap, d)])
        if projected:
            # Isolate the actual master relaxation, retaining the flow
            # columns instead of eliminating them by shortest-path cuts.
            assert (
                h.deleteRows(169, np.arange(893, 1062, dtype=np.int32))
                == hs.HighsStatus.kOk
            )
        for S in shores(B, 9):
            if projected:
                complement = np.delete(B, S, axis=0)
                adj = sparse.csr_matrix((complement @ complement.T) < 0)
                if sparse.csgraph.connected_components(adj, directed=False)[0] != 1:
                    continue
            for sign in (1, -1):
                d = int(np.maximum(0, sign * D[S].sum(0)).sum())
                if not d:
                    continue
                links = np.flatnonzero(B[S].sum(0) == sign)
                y = (2400 + 3 * links[:, None] + np.arange(3)).ravel()
                # Three price units buy capacity 255. A remainder costs
                # one, two or three units according to the available sizes.
                q, r = divmod(d, 255)
                add(
                    3 * q + (r > 0) + (r > 7) + (r > 31),
                    y,
                    np.tile([1, 2, 3], len(links)),
                )
                for b, v in covers(d, cap):
                    add(b, y, np.tile(v, len(links)))
    else:
        assert A.shape == (233, 2013)
        flow = [A[i].indices[-2:] for i in range(50, 233)]
        B = A[:50, [v[0] for v in flow]].toarray().astype(int)
        assert np.array_equal(-B, A[:50, [v[1] for v in flow]].toarray())
        caps = -A[50].data[:9].astype(int)
        for i in range(183):
            assert np.array_equal(A[i + 50].indices[:9], np.arange(9 * i, 9 * i + 9))
            assert np.array_equal(-A[i + 50].data[:9], caps)
        for S in shores(B, 3):
            d = int(abs(rhs[S].sum()))
            if not d:
                continue
            links = np.flatnonzero(B[S].sum(0))
            y = (9 * links[:, None] + np.arange(9)).ravel()
            for b, v in covers(d, caps):
                add(b, y, np.tile(v, len(links)))
    assert (
        h.addRows(len(lower), lower, [np.inf] * len(lower), len(val), start, cols, val)
        == hs.HighsStatus.kOk
    )
    return solve(h)[1]


def routes(h):
    # Keep all five vehicle copies. Separate directed cuts in the original
    # arc space using SciPy's maximum flow on the aggregated LP solution.
    A = matrix(h.getLp())
    assert A.shape == (6770, 4605)
    targets = {j: i - 5 for i in range(5, 40) for j in A[i].indices}
    sources = {
        j: (i - 50) // 5 if i >= 50 else 35
        for i in range(45, 225)
        for j, a in zip(A[i].indices, A[i].data)
        if a == 1
    }
    assert set(sources) == set(range(180, 4425))
    for _ in range(32):
        x, info = solve(h)
        graph = np.zeros((36, 36))
        for j, a in sources.items():
            graph[a, targets.get(j, 35)] += x[j]
        weights = np.rint(graph * 10**7).astype(np.int64)
        cuts = set()
        for i in range(35):
            f = maximum_flow(sparse.csr_matrix(weights), i, 35)
            if f.flow_value < 10**7 - 10:
                s = breadth_first_order(
                    sparse.csr_matrix(weights - f.flow.toarray()),
                    i,
                    return_predecessors=False,
                )
                cuts.add(frozenset(s))
        if not cuts:
            return info
        for s in cuts:
            j = [
                j for j, a in sources.items() if a in s and targets.get(j, 35) not in s
            ]
            assert h.addRow(1, np.inf, len(j), j, np.ones(len(j))) == hs.HighsStatus.kOk
    raise AssertionError("separation limit")


def continuous(path):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) == hs.HighsStatus.kOk
    n = h.getNumCol()
    first = {"n5-3": 2400, "50v-10": 0, "neos-1456979": 180}[path.stem]
    last = {"n5-3": 2550, "50v-10": 1647, "neos-1456979": 4425}[path.stem]
    assert all(
        t == hs.HighsVarType.kInteger for t in h.getLp().integrality_[first:last]
    )
    assert (
        h.changeColsIntegrality(
            n, np.arange(n, dtype=np.int32), np.zeros(n, dtype=np.uint8)
        )
        == hs.HighsStatus.kOk
    )
    h.ensureRowwise()
    return h


def integer_replay(path):
    # The network input has integral coefficients and the returned flow
    # is integral even on continuous columns. Use Python integers throughout.
    data = json.loads(Path(__file__).with_name("network.json").read_text())
    assert digest(path) == data["sha256"]
    h = continuous(path)
    lp = h.getLp()
    a = matrix(lp)
    assert set(data["nonzero"]) <= set(lp.col_names_)
    x = [data["nonzero"].get(name, 0) for name in lp.col_names_]
    assert all(
        type(v) is int and lo <= v <= hi
        for v, lo, hi in zip(x, lp.col_lower_, lp.col_upper_)
    )

    def exact(v):
        assert v == int(v)
        return int(v)

    for i in range(lp.num_row_):
        row = a[i]
        lhs = sum(x[j] * exact(v) for j, v in zip(row.indices, row.data))
        assert lp.row_lower_[i] <= lhs <= lp.row_upper_[i]
    assert (
        exact(lp.offset_) + sum(v * exact(c) for v, c in zip(x, lp.col_cost_))
        == data["objective"]
    )


def verify(name):
    path = linear_models()[name]
    h = continuous(path)
    info = routes(h) if name == "neos-1456979" else relax(h, name)
    if name == "n5-3":
        integer_replay(path)
        master = continuous(path)
        info["projected"] = relax(master, name, True)
    return dict(**info, sha256=digest(path), solver=h.version())


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    for label in ("initial-witness", "witness", "final-witness"):
        witness = Path(__file__).with_name(label + ".json")
        for name, data in json.loads(witness.read_text())["models"].items():
            path = linear_models()[name]
            assert digest(path) == data["sha256"]
            model = read(path)
            for w in data["assignments"]:
                z = objective(*model, w["x"])
                assert str(z) == w["exact"] and float(z) == w["objective"]
    print(
        json.dumps({n: verify(n) for n in ["n5-3", "50v-10", "neos-1456979"]}, indent=2)
    )
