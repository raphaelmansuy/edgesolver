"""Tiny independently soluble LP cases. Record answers even when incorrect."""

import csv
import json
import subprocess
import sys
from pyscipopt import Model
import highspy as hs
from pathlib import Path

HERE = Path(__file__).resolve().parent

writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(["file", "solver", "status", "objective", "X", "expected"])
for path in sorted((HERE / "probes").glob("*.lp")):
    expected = 2
    r = json.loads(
        subprocess.check_output(["target/release/edgesolver", path, "hxTimeLimit=2"])
    )
    writer.writerow(
        [path.name, "edge", r["status"], r["objective"], r["decisions"]["X"], expected]
    )
    h = hs.Highs()
    h.silent()
    h.readModel(str(path))
    h.run()
    writer.writerow(
        [
            path.name,
            "highs",
            h.modelStatusToString(h.getModelStatus()),
            h.getObjectiveValue(),
            h.getSolution().col_value[h.getLp().col_names_.index("X")],
            expected,
        ]
    )
    s = Model()
    s.hideOutput()
    s.readProblem(str(path))
    s.optimize()
    writer.writerow(
        [
            path.name,
            "scip",
            s.getStatus(),
            s.getObjVal(),
            s.getVal(next(v for v in s.getVars(transformed=False) if v.name == "X")),
            expected,
        ]
    )
