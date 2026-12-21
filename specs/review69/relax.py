"""Compare reported MILP bounds with independently solved plain LP relaxations."""

import csv
from pathlib import Path
import sys

import highspy as hs
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "assessment"))
from compare import digest, check_lp  # noqa: E402


def solve(row):
    path = Path("tmp/review69") / (row["instance"] + ".mps")
    assert digest(path) == row["sha256"]
    h = hs.Highs()
    h.silent()
    for k, v in [("threads", 1), ("time_limit", 30.0)]:
        assert h.setOptionValue(k, v) == hs.HighsStatus.kOk
    assert h.readModel(str(path)) != hs.HighsStatus.kError
    n = h.getNumCol()
    assert (
        h.changeColsIntegrality(
            n, np.arange(n, dtype=np.int32), np.zeros(n, dtype=np.uint8)
        )
        == hs.HighsStatus.kOk
    )
    lp = h.getLp()
    assert not any(lp.integrality_)
    h.run()
    status = h.getModelStatus()
    obj = err = None
    if status == hs.HighsModelStatus.kOptimal:
        obj = h.getObjectiveValue()
        err = check_lp(lp, np.array(h.getSolution().col_value), obj)
        assert err <= 1e-6
    return [
        row["instance"],
        h.modelStatusToString(status),
        h.getRunTime(),
        obj,
        err,
        row["dual"],
    ]


if __name__ == "__main__":
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        [
            "instance",
            "status",
            "highs_s",
            "relaxation",
            "violation",
            "edge_mip_dual_10s",
        ]
    )
    for r in csv.DictReader((HERE / "results.csv").open()):
        if r["budget"] == "10" and r["solver"] == "edge":
            w.writerow(solve(r))
            sys.stdout.flush()
