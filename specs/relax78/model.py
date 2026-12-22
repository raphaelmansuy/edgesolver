"""Named original rows from a parser independent of EdgeSolver."""

import highspy as hs
from run78 import source


def model(name):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(name))) == hs.HighsStatus.kOk
    h.ensureRowwise()
    lp = h.getLp()
    assert lp.sense_ == hs.ObjSense.kMinimize and lp.offset_ == 0
    cols = lp.col_names_
    assert len(cols) == len(set(cols))
    costs = dict(zip(cols, map(float, lp.col_cost_)))
    it, lower_limit, u = lp.integrality_, lp.col_lower_, lp.col_upper_
    bits = {
        j
        for j in range(len(cols))
        if it[j] == hs.HighsVarType.kInteger and lower_limit[j] == 0 and u[j] == 1
    }
    rows = []
    a = lp.a_matrix_
    indices, vals, lo, hi = a.index_, a.value_, lp.row_lower_, lp.row_upper_
    for i, (start, stop) in enumerate(zip(a.start_, a.start_[1:])):
        r = {cols[j]: float(v) for j, v in zip(indices[start:stop], vals[start:stop])}
        assert len(r) == stop - start
        rows.append((float(lo[i]), float(hi[i]), r))
    return rows, costs, {cols[j] for j in bits}, dict(zip(cols, lp.col_lower_))
