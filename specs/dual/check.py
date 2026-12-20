"""Independent complete LP formulations for the two cut families."""

import itertools
import json
import sys
from pathlib import Path

import highspy as hs
import numpy as np

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "roadmap"))
from campaign import digest, linear_models


def expand(name):
    path = linear_models()[name]
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) == hs.HighsStatus.kOk
    h.ensureRowwise()
    lp = h.getLp()
    n = lp.num_col_
    rows = []
    for i in range(lp.num_row_):
        _, idx, val = h.getRowEntries(i)
        rows.append(dict(zip(map(int, idx), map(float, val))))
    ints = {j for j, v in enumerate(lp.integrality_) if v == hs.HighsVarType.kInteger}
    assert (
        h.changeColsIntegrality(
            n, np.arange(n, dtype=np.int32), np.zeros(n, dtype=np.uint8)
        )
        == hs.HighsStatus.kOk
    )
    start = [0]
    index = []
    values = []
    lower = []
    upper = []

    def add(terms, lo=-np.inf, hi=np.inf):
        for j, v in terms:
            index.append(j)
            values.append(v)
        start.append(len(index))
        lower.append(lo)
        upper.append(hi)

    aux = n
    if name == "pg5_34":
        # A zero gate forces every item to zero by nonnegativity.
        for i, row in enumerate(rows):
            if lp.row_upper_[i] != 0:
                continue
            (gate,) = [j for j, v in row.items() if v < 0]
            assert (
                gate in ints and lp.col_lower_[gate] == 0 and lp.col_upper_[gate] == 1
            )
            for j, w in row.items():
                if j != gate:
                    assert w > 0 and lp.col_lower_[j] == 0 and lp.col_upper_[j] == 1
                    add([(j, 1), (gate, -1)], hi=0)
        assert len(lower) == 2500
    else:
        # Generate the hypograph of the concave cut over every one-
        # and two-vertex shore, without consulting the EdgeSolver LP point.
        balance = [i for i in range(len(rows)) if lp.row_lower_[i] == lp.row_upper_[i]]
        gate = {}
        for i, row in enumerate(rows):
            if i in balance:
                continue
            flow, y = sorted(row)
            assert (
                y in ints
                and row[flow] == 1
                and row[y] == -1000
                and lp.row_upper_[i] == 0
            )
            assert lp.col_lower_[flow] == lp.col_lower_[y] == 0
            gate[flow] = y
        assert len(balance) == 16 and len(gate) == 240
        for size in (1, 2):
            for subset in itertools.combinations(balance, size):
                d = sum(lp.row_lower_[i] for i in subset)
                if d == 0:
                    continue
                a = {
                    j: sum(rows[i].get(j, 0.0) for i in subset) * np.sign(d)
                    for j in gate
                }
                assert set(a.values()) <= {-1.0, 0.0, 1.0}
                q, r = divmod(abs(d), 1000)
                add(
                    [(gate[j], 1) for j, v in a.items() if v > 0],
                    lo=np.ceil(abs(d) / 1000),
                )
                if not r:
                    continue
                terms = []
                for j, v in a.items():
                    if v == 0:
                        continue
                    terms.append((aux, 1))
                    if v > 0:
                        add([(aux, 1), (j, -1)], hi=0)
                        add([(aux, 1), (gate[j], -r)], hi=0)
                    else:
                        add([(aux, 1)], hi=0)
                        add([(aux, 1), (gate[j], r - 1000), (j, 1)], hi=0)
                    aux += 1
                add(terms, lo=(q + 1) * r)
    if aux > n:
        assert (
            h.addVars(aux - n, np.full(aux - n, -np.inf), np.full(aux - n, np.inf))
            == hs.HighsStatus.kOk
        )
    assert (
        h.addRows(len(lower), lower, upper, len(index), start, index, values)
        == hs.HighsStatus.kOk
    )
    h.run()
    assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
    x = np.asarray(h.getSolution().col_value)
    err = 0.0
    for i, row in enumerate(rows):
        value = sum(x[j] * a for j, a in row.items())
        err = max(err, lp.row_lower_[i] - value, value - lp.row_upper_[i])
    ax = np.add.reduceat(np.asarray(values) * x[index], start[:-1])
    err = max(
        err,
        max(lower - ax),
        max(ax - upper),
        max(lp.col_lower_ - x[:n]),
        max(x[:n] - lp.col_upper_),
    )
    obj = float(np.dot(x[:n], lp.col_cost_) + lp.offset_)
    assert err < 1e-6 and abs(obj - h.getObjectiveValue()) < 1e-6
    return dict(
        sha256=digest(path),
        added_rows=len(lower),
        auxiliary=aux - n,
        objective=obj,
        residual=err,
        solver=h.version(),
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Run with assertions enabled")
    print(json.dumps({name: expand(name) for name in ["pg5_34", "k16x240b"]}, indent=2))
