"""Separate longer solver checks outside the timed panel."""

from pathlib import Path
import json
import hashlib
import highspy as hs
from pyscipopt import Model


def solve(file):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(file)) == hs.HighsStatus.kOk
    for k, v in [("threads", 4), ("time_limit", 60.0), ("mip_rel_gap", 0.0)]:
        assert h.setOptionValue(k, v) == hs.HighsStatus.kOk
    h.run()
    sc = Model()
    sc.hideOutput()
    sc.readProblem(str(file))
    sc.setRealParam("limits/time", 60.0)
    sc.optimize()
    return dict(
        sha256=hashlib.sha256(file.read_bytes()).hexdigest(),
        highs=[
            h.modelStatusToString(h.getModelStatus()),
            h.getObjectiveValue(),
            h.getInfo().mip_dual_bound,
            h.getRunTime(),
        ],
        scip=[
            str(sc.getStatus()),
            sc.getObjVal(),
            sc.getDualbound(),
            sc.getSolvingTime(),
        ],
    )


if __name__ == "__main__":
    print(json.dumps(solve(Path("tmp/unseen/neos5.mps")), indent=2))
