"""Independent model-specific check and a common-size replacement for oversized M."""

from pathlib import Path
import highspy as hs
from pyscipopt import Model
import numpy as np

NAME = "bley_xs2"
RAW = Path("tmp/95") / (NAME + ".mps")
SCALED = RAW.with_name(NAME + "-bounded.mps")


def read():
    h = hs.Highs()
    h.silent()
    assert h.setOptionValue("large_matrix_value", 1e25) == hs.HighsStatus.kOk
    assert h.readModel(str(RAW)) != hs.HighsStatus.kError
    return h


def prepare():
    h = read()
    p = h.getLp()
    # Capping all purchased quantities by the same K suffices, even
    # if a customer is the sole provider in every demand row it touches.
    assert min(p.col_lower_) >= 0
    cap = 0
    count = 0
    lo, hi, c = p.row_lower_, p.row_upper_, p.col_cost_
    lower, upper = p.col_lower_, p.col_upper_
    ints = p.integrality_
    for i in range(p.num_row_):
        j, a = h.getRowEntries(i)[1:]
        if max(abs(a)) < 1e15:
            continue
        assert (
            set(a) == {-1.0, 1e20}
            and lo[i] == 0
            and hi[i] == float("inf")
            and sum(a < 0) == 1
        )
        for k in j[a > 0]:
            assert (
                lower[k] == 0 and upper[k] == 1 and ints[k] == hs.HighsVarType.kInteger
            )
            count += 1
        d = j[a < 0][0]
        assert c[d] >= 0 and lower[d] == 0
        for t in h.getColEntries(d)[1]:
            if t == i:
                continue
            js, vs = h.getRowEntries(t)[1:]
            assert (
                float(lo[t]).is_integer()
                and hi[t] == float("inf")
                and vs[js == d][0] >= 1
            )
            assert all(
                upper[k] == 1 and float(v).is_integer() and v >= -1000
                for k, v in zip(js, vs)
                if v < 0
            )
            cap = max(cap, int(lo[t]) + sum(-int(v) for v in vs if v < 0))
    assert (count, cap) == (1333, 168)
    text = RAW.read_bytes()
    assert text.count(b"1e+20") == count
    SCALED.write_bytes(text.replace(b"1e+20", b"  168"))


def check_original(points, check_lp):
    h = read()
    p = h.getLp()
    s = Model()
    s.hideOutput()
    # Validate the stricter bounded model in SCIP at its default infinity.
    # Verify every original row separately with arbitrary-precision integers.
    s.readProblem(str(SCALED))
    lower, upper = p.row_lower_, p.row_upper_
    a = p.a_matrix_
    idx, val, ptr = a.index_, a.value_, a.start_
    assert all(float(v).is_integer() for v in val)
    assert (p.num_col_, p.num_row_) == (s.getNVars(), s.getNConss())
    cols = {v.name: v for v in s.getVars(transformed=False)}
    for point, z in points:
        x = np.array([point.get(k, 0.0) for k in p.col_names_])
        assert check_lp(p, x, z) <= 1e-6
        rounded = [round(v) for v in x]
        assert check_lp(p, np.array(rounded, dtype=float), z) <= 1e-6
        assert all(
            low <= v <= u
            for low, v, u in zip(p.col_lower_, rounded, p.col_upper_, strict=True)
        )
        rows = [0] * p.num_row_
        for j, v in enumerate(rounded):
            for k in range(ptr[j], ptr[j + 1]):
                rows[idx[k]] += int(val[k]) * v
        assert all(low <= v <= u for low, v, u in zip(lower, rows, upper, strict=True))
        sol = s.createOrigSol()
        for k, v in point.items():
            s.setSolVal(sol, cols[k], v)
        assert s.checkSol(sol, original=True, completely=True)
        s.freeSol(sol)
