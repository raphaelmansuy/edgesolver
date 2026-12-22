"""Validate the targeted lower bounds from original MPS data and rational prices."""

from pathlib import Path
import json
import math
import sys

import highspy as hs
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "assessment71"))
from box import lower_bound  # noqa: E402


def model(name):
    h = hs.Highs()
    h.silent()
    assert h.readModel("tmp/71/" + name + ".mps") != hs.HighsStatus.kError
    return h


def reprice(h, y):
    assert len(y) == h.getNumRow()
    return lower_bound(h.getLp(), {str(i): str(v) for i, v in enumerate(y) if v})


def cover_bound():
    h = model("seymour")
    cuts, y = json.loads((HERE / "sets.json").read_text())
    h.ensureRowwise()
    p = h.getLp()
    assert p.offset_ == 0 and all(v == 1 for v in p.col_cost_)
    assert (
        all(v == hs.HighsVarType.kInteger for v in p.integrality_)
        and len(p.integrality_) == p.num_col_
    )
    assert all(v == 0 for v in p.col_lower_) and all(v == 1 for v in p.col_upper_)
    a = p.a_matrix_
    assert all(v == 1 for v in p.row_lower_) and all(v == 1 for v in a.value_)
    idx = a.index_
    rows = [set(idx[i:j]) for i, j in zip(a.start_, a.start_[1:])]
    assert sum(map(len, rows)) == len(idx)
    for cut in cuts:
        cols = set(cut)
        assert len(cols) == len(cut) and cols <= set(range(p.num_col_))
        # One selected column would have to hit every demand whose
        # entire support lies in the proposed cut.
        common = cols.copy()
        for row in rows:
            if row <= cols:
                common.intersection_update(row)
                if not common:
                    break
        assert not common and cols
        assert (
            h.addRow(
                2.0, hs.kHighsInf, len(cut), np.array(cut, np.int32), np.ones(len(cut))
            )
            == hs.HighsStatus.kOk
        )
    h.ensureColwise()
    z = reprice(h, y)
    print("seymour", len(cuts), "cuts", z, float(z), "rounded", math.ceil(z))
    return math.ceil(z)


def bounds():
    z = reprice(model("tbfp-network"), json.loads((HERE / "net.json").read_text()))
    print("tbfp-network", z, float(z))
    prices = json.loads((HERE.parent / "assessment71/prices.json").read_text())[
        "trento1"
    ]
    tr = lower_bound(model("trento1").getLp(), prices)
    print("trento1", tr, float(tr))
    return {"seymour": cover_bound(), "tbfp-network": z, "trento1": tr, "deleted": tr}


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    bounds()
