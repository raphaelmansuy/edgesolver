"""Derive a necessary cut relaxation directly from the archived MPS matrix."""

from itertools import combinations
from pathlib import Path
import subprocess
import tempfile
import highspy as hs


def extract():
    h = hs.Highs()
    h.silent()
    assert h.readModel("tmp/71/rococoC11-011100.mps") == hs.HighsStatus.kOk
    h.ensureRowwise()
    p = h.getLp()
    assert p.sense_ == hs.ObjSense.kMinimize and p.offset_ == 0
    assert p.col_cost_[0] == 1 and not any(p.col_cost_[1:])
    assert set(p.col_lower_) == {0.0} and set(p.integrality_) == {
        hs.HighsVarType.kInteger
    }
    a = p.a_matrix_
    idx, val = a.index_, a.value_
    assert all(v.is_integer() for v in val)
    rows = [
        dict(zip(idx[i:j], map(int, val[i:j]))) for i, j in zip(a.start_, a.start_[1:])
    ]
    assert sum(map(len, rows)) == len(val)

    def eq(i, b=0):
        assert p.row_lower_[i] == p.row_upper_[i] == b
        return rows[i]

    pairs = list(combinations(range(11), 2))
    assert eq(2200) == {0: 1} | {6058 + 8 * k: -1 for k in range(55)}
    capacity = []
    fees = []
    for k in range(55):
        j = 6051 + 8 * k
        i = 1650 + 10 * k
        assert p.col_upper_[j] == 1
        for t in range(3):
            assert eq(i + 4 + t) == {j + t: 1, j + t + 1: -1}
        fee = -eq(i + 9)[j]
        assert eq(i + 9) == {j: -fee, j + 7: 1} and fee > 0
        fees.append(fee)
        slot = []
        for r, c in [(i + 7, 2201 + k), (i + 8, 2256 + k)]:
            expr = eq(r)
            cap = j + r - i - 2
            assert expr[cap] == 1 and set(expr) - {cap} <= set(range(j, j + 4))
            assert sum(expr.values()) - 1 == -2048
            assert p.row_lower_[c] == 0 and rows[c][cap] == 1
            slot.append({col: -v for col, v in rows[c].items() if col != cap})
            assert min(slot[-1].values()) > 0
        capacity.append(slot)

    # Check the local signed flow equations against a common complete
    # graph. Each direction has its own volume on every physical link.
    def edge(j):
        (e,) = [k for k, (a, b) in enumerate(capacity) if j in a or j in b]
        return e

    incidence = [{k for k, e in enumerate(pairs) if u in e} for u in range(11)]
    traffic = {}
    for k in range(55):
        start = 19 + 30 * k
        balance = [eq(start + i, int(i < 2)) for i in range(11)]
        nodes = [incidence.index({edge(j) for j in row}) for row in balance]
        assert len(set(nodes)) == 11
        src, dst = nodes[:2]
        (direct,) = set(balance[0]) & set(balance[1])
        label = edge(direct)
        q, r = [row.get(direct, 0) for row in capacity[label]]
        if src > dst:
            q, r = r, q
        traffic[label] = (q, r)
        # Balance at the origin is +1. Flip other rows as needed.
        arcs = {}
        for t, (u, terms) in enumerate(zip(nodes, balance)):
            sign = 1
            if t:
                (shared,) = set(terms) & set(balance[0])
                sign = -terms[shared]
            for j, v in terms.items():
                assert 110 * k < j <= 110 * (k + 1) and abs(v) == 1
                arcs.setdefault(j, {})[sign * v] = u
        for j, ends in arcs.items():
            assert len(ends) == 2
            u, v = ends[1], ends[-1]
            e = edge(j)
            assert pairs[e] == tuple(sorted((u, v)))
            f, b = [row.get(j, 0) for row in capacity[e]]
            assert (f, b) == ((q, r) if u < v else (r, q))
        hops = 2311 + k
        assert (
            rows[hops] == dict.fromkeys(range(110 * k + 1, 110 * (k + 1) + 1), 1)
            and p.row_upper_[hops] == 4
        )
    assert len(traffic) == 55
    return [(*pair, fees[k], *traffic[k]) for k, pair in enumerate(pairs)]


def certify():
    data = "".join(" ".join(map(str, line)) + "\n" for line in extract())
    with tempfile.TemporaryDirectory() as work:
        prog = Path(work) / "check"
        subprocess.run(
            [
                "c++",
                "-std=c++17",
                "-O3",
                Path(__file__).with_name("check_network.cpp"),
                "-o",
                prog,
            ],
            check=True,
        )
        subprocess.run([prog], input=data, text=True, check=True)
    return 20889


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    print("lower bound", certify())
