"""Post hoc SCIP controls. Change one setting at a time and cap the tree at one node."""

import csv
import sys
from pyscipopt import Model, SCIP_PARAMSETTING
from audit import source, digest, HERE, hs

path = source("opt1217")
assert digest(path) == next(csv.DictReader((HERE / "runs.csv").open()))["sha256"]
w = csv.writer(sys.stdout, lineterminator="\n")
w.writerow("mode status primal lower iterations cuts_applied nodes".split())
h = hs.Highs()
h.silent()
assert h.readModel(str(path)) != hs.HighsStatus.kError
h.setOptionValue("solve_relaxation", True)
h.run()
assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
w.writerow(
    [
        "HiGHS continuous",
        "Optimal",
        "",
        h.getObjectiveValue(),
        h.getInfo().simplex_iteration_count,
        "",
        "",
    ]
)
for mode in ("standard", "no separation", "no presolve", "neither"):
    s = Model()
    s.hideOutput()
    s.readProblem(str(path))
    s.setLongintParam("limits/nodes", 1)
    s.setRealParam("limits/time", 5.0)
    s.setIntParam("parallel/maxnthreads", 4)
    if mode in ("no separation", "neither"):
        s.setSeparating(SCIP_PARAMSETTING.OFF)
    if mode in ("no presolve", "neither"):
        s.setPresolve(SCIP_PARAMSETTING.OFF)
    s.optimize()
    w.writerow(
        [
            mode,
            s.getStatus(),
            s.getPrimalbound(),
            s.getDualbound(),
            s.getNLPIterations(),
            s.getNCutsApplied(),
            s.getNNodes(),
        ]
    )
