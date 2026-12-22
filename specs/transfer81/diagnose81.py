"""Post-freeze oracle diagnostic. Is primal recovery just a continuous repair?"""

import highspy as hs
import numpy as np
from run81 import NEW, source, emit
from replay import check, digest


def joint_repair(n, fixed, vals, out, mode):
    # A restricted MILP is a source of feasible points only.
    h = hs.Highs()
    h.silent()
    h.setOptionValue("threads", 1)
    h.setOptionValue("time_limit", 2.0)
    assert h.readModel(str(source(n))) != hs.HighsStatus.kError
    assert h.changeColsBounds(len(fixed), fixed, vals, vals) == hs.HighsStatus.kOk
    h.run()
    out[mode + "_status"] = h.modelStatusToString(h.getModelStatus())
    if h.getInfo().primal_solution_status != hs.SolutionStatus.kSolutionStatusFeasible:
        return
    z = h.getObjectiveValue()
    x = {j: v for j, v in zip(h.getLp().col_names_, h.getSolution().col_value) if v}
    r = dict(
        tag="core",
        instance=n,
        solver="highs",
        budget="2",
        seed="0",
        sha256=digest(source(n)),
        primal=z,
        dual="",
        status="Feasible",
    )
    points = {f"oracle-core-{n}-2-0-highs": x}
    assert check(source(n), [r], NEW[n], points, False, "oracle") == points.keys()
    out[mode + "_cost"] = round(z, 7)


def investigate(n):
    h = hs.Highs()
    h.silent()
    h.setOptionValue("threads", 1)
    h.setOptionValue("time_limit", 20.0)
    assert h.readModel(str(source(n))) != hs.HighsStatus.kError
    lp = h.getLp()
    ints = np.flatnonzero(
        [t == hs.HighsVarType.kInteger for t in lp.integrality_]
    ).astype(np.int32)
    assert all(
        t in (hs.HighsVarType.kInteger, hs.HighsVarType.kContinuous)
        for t in lp.integrality_
    )
    m = len(ints)
    assert (
        h.changeColsIntegrality(m, ints, np.zeros(m, dtype=np.uint8))
        == hs.HighsStatus.kOk
    )
    h.run()
    out = dict(
        instance=n,
        integer=m,
        rows=lp.num_row_,
        equalities=int(np.sum(np.array(lp.row_lower_) == lp.row_upper_)),
        lp_status=h.modelStatusToString(h.getModelStatus()),
        lp="",
        ref=NEW[n],
        fractional="",
        violated_rows="",
        repair="",
        repaired_cost="",
        core_status="",
        core_cost="",
        released="",
        expanded_status="",
        expanded_cost="",
    )
    if h.getModelStatus() != hs.HighsModelStatus.kOptimal:
        return out
    out["lp"] = round(h.getObjectiveValue(), 7)
    x = np.array(h.getSolution().col_value)
    rounded = np.rint(x[ints])
    out["fractional"] = int(np.sum(np.abs(rounded - x[ints]) > 1e-6))
    rounded = np.clip(
        rounded,
        np.ceil(np.array(lp.col_lower_)[ints]),
        np.floor(np.array(lp.col_upper_)[ints]),
    )
    fixed = np.abs(rounded - x[ints]) <= 1e-6
    x[ints] = rounded
    h.ensureRowwise()
    mat = h.getLp().a_matrix_
    activity = np.bincount(
        np.repeat(np.arange(lp.num_row_), np.diff(mat.start_)),
        weights=np.array(mat.value_) * x[mat.index_],
        minlength=lp.num_row_,
    )
    violated = (activity < np.array(lp.row_lower_) - 1e-6) | (
        activity > np.array(lp.row_upper_) + 1e-6
    )
    out["violated_rows"] = int(np.sum(violated))
    incident = np.zeros(lp.num_col_, dtype=bool)
    incident[np.array(mat.index_)[np.repeat(violated, np.diff(mat.start_))]] = True
    expanded = fixed & ~incident[ints]
    out["released"] = int(fixed.sum() - expanded.sum())
    assert h.changeColsBounds(m, ints, rounded, rounded) == hs.HighsStatus.kOk
    h.run()
    out["repair"] = h.modelStatusToString(h.getModelStatus())
    if h.getModelStatus() == hs.HighsModelStatus.kOptimal:
        out["repaired_cost"] = round(h.getObjectiveValue(), 7)
    joint_repair(n, ints[fixed], rounded[fixed], out, "core")
    joint_repair(n, ints[expanded], rounded[expanded], out, "expanded")
    return out


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    emit(investigate(n) for n in NEW)
