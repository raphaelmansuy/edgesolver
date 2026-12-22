"""Single-thread, root-focused controls on development families only."""

from math import isfinite
import highspy as hs
import numpy as np
from pyscipopt import Model, SCIP_PARAMSETTING
from run83 import DEV, source, emit


def finite(x):
    return x if isfinite(x) and abs(x) < 1e19 else ""


def trials():
    for i, name in enumerate(DEV):
        for mode in (
            ["LP", "default", "no-presolve"]
            if i % 2 == 0
            else ["LP", "no-presolve", "default"]
        ):
            h = hs.Highs()
            h.silent()
            h.setOptionValue("threads", 1)
            h.setOptionValue("time_limit", 15.0 if mode == "LP" else 2.0)
            assert h.readModel(str(source(name))) != hs.HighsStatus.kError
            lp = h.getLp()
            if mode == "LP":
                n = lp.num_col_
                h.changeColsIntegrality(
                    n, np.arange(n, dtype=np.int32), np.zeros(n, dtype=np.uint8)
                )
            else:
                h.setOptionValue("mip_max_nodes", 1)
            if mode == "no-presolve":
                h.setOptionValue("presolve", "off")
            h.run()
            info = h.getInfo()
            bound = (
                (
                    h.getObjectiveValue()
                    if h.getModelStatus() == hs.HighsModelStatus.kOptimal
                    else float("nan")
                )
                if mode == "LP"
                else info.mip_dual_bound
            )
            yield dict(
                instance=name,
                solver="highs",
                mode=mode,
                status=h.modelStatusToString(h.getModelStatus()),
                bound=finite(bound),
                iterations=info.simplex_iteration_count + info.ipm_iteration_count,
                rows="",
                cols="",
                cuts="",
            )
        for mode in (
            ["default", "no-separation"] if i % 2 == 0 else ["no-separation", "default"]
        ):
            s = Model()
            s.hideOutput()
            s.readProblem(str(source(name)))
            s.setRealParam("limits/time", 2.0)
            s.setLongintParam("limits/nodes", 1)
            s.setIntParam("parallel/maxnthreads", 1)
            if mode == "no-separation":
                s.setSeparating(SCIP_PARAMSETTING.OFF)
            s.optimize()
            yield dict(
                instance=name,
                solver="scip",
                mode=mode,
                status=str(s.getStatus()),
                bound=finite(s.getDualbound()),
                iterations=s.getNLPIterations(),
                rows=s.getNConss(),
                cols=s.getNVars(),
                cuts=s.getNCutsApplied(),
            )
            s.freeProb()


if __name__ == "__main__":
    emit(trials())
