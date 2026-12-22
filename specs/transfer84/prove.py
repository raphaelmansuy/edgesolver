"""Independent exact proof for binary set partitioning. Only the MPS and a witness are trusted inputs."""

from run84 import source, HERE
import gzip
import json
import highspy as hs
import numpy as np
import sys


def certify(path, chosen):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) != hs.HighsStatus.kError
    h.ensureColwise()
    lp = h.getLp()
    assert lp.sense_ == hs.ObjSense.kMinimize and lp.offset_ == 0
    n, m = lp.num_col_, lp.num_row_
    assert (
        all(t == hs.HighsVarType.kInteger for t in lp.integrality_)
        and len(lp.integrality_) == n
    )
    assert all(v == 0 for v in lp.col_lower_) and all(v == 1 for v in lp.col_upper_)
    assert all(v == 1 for v in lp.row_lower_) and all(v == 1 for v in lp.row_upper_)
    mat = lp.a_matrix_
    assert all(a == 1 for a in mat.value_)
    assert all(float(c).is_integer() and c >= 0 for c in lp.col_cost_)
    c = list(map(int, lp.col_cost_))
    idx, ptr = mat.index_, mat.start_
    support = [tuple(map(int, idx[ptr[j] : ptr[j + 1]])) for j in range(n)]
    assert all(len(set(r)) == len(r) > 0 for r in support)
    names = {s: j for j, s in enumerate(lp.col_names_)}
    assert len(names) == n and all(x == 1 for x in chosen.values())
    witness = [names[s] for s in chosen]
    assert sorted(i for j in witness for i in support[j]) == list(range(m))
    upper = sum(c[j] for j in witness)
    # Independent prices. Any integers work, optimality of this LP is irrelevant.
    h.setOptionValue("threads", 1)
    h.changeColsIntegrality(
        n, np.arange(n, dtype=np.int32), np.zeros(n, dtype=np.uint8)
    )
    # In a partition every column hits a unit row, hence its upper
    # bound is redundant. Drop these bounds to get pure row prices.
    h.changeColsBounds(
        n, np.arange(n, dtype=np.int32), np.zeros(n), np.full(n, hs.kHighsInf)
    )
    h.run()
    unit = 1000000
    y = [round(float(v) * unit) for v in h.getSolution().row_dual]
    assert len(y) == m
    # Repair rounded prices by decreasing a row. This cannot create
    # a violation in any other column. Every cover decomposes exactly
    # into the sum of all prices plus the selected residuals.
    for a, cost in zip(support, c, strict=True):
        y[a[0]] -= max(0, sum(y[i] for i in a) - cost * unit)
    r = [unit * c[j] - sum(y[i] for i in a) for j, a in enumerate(support)]
    assert min(r) >= 0
    floor = sum(y)
    cap = (upper - 1) * unit - floor
    # Dynamic programming by uncovered row set. Equal residual states
    # reached at higher cost are dominated. Branch on a fixed scarcity
    # order and enumerate every compatible option under the cap.
    opts = [[] for _ in range(m)]
    for j, a in enumerate(support):
        d = r[j]
        if d > cap:
            continue
        mask = sum(1 << i for i in a)
        for i in a:
            opts[i].append((d, mask))
    order = sorted(range(m), key=lambda i: len(opts[i]))
    for row in opts:
        row.sort()
    seen = {}

    def exclude(left, budget):
        if budget < 0:
            return
        assert left, "a cheaper partition is possible"
        if seen.get(left, -1) >= budget:
            return
        seen[left] = budget
        i = next(i for i in order if (left >> i) & 1)
        for d, mask in opts[i]:
            if d > budget:
                break
            if mask & left == mask:
                exclude(left ^ mask, budget - d)

    exclude((1 << m) - 1, cap)
    print(
        "cost",
        upper,
        "checked columns",
        n,
        "integer price floor",
        floor,
        "scale",
        unit,
        "states",
        len(seen),
    )
    print("no exact cover of cost at most", upper - 1)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if len(sys.argv) > 1:
        chosen = {
            k: v for k, v in json.load(open(sys.argv[1]))["decisions"].items() if v
        }
    else:
        chosen = json.loads(gzip.decompress((HERE / "points.json.gz").read_bytes()))[
            "transfer84-edge-nw04-2-0-edge"
        ]
    with source("nw04") as path:
        certify(path, chosen)
