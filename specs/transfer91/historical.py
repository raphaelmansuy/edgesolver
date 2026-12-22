"""Extract the seven original regressions without copying target values."""

import csv
import math
import sys
from bench91 import HERE

old = HERE.parent / "transfer90" / "paired" / "runs.csv"


def index(path, tag):
    return {
        (r["instance"], r["seed"]): r
        for r in csv.DictReader(path.open())
        if r["tag"] == tag and r["budget"] == "2"
    }


def worse(r, k, target):
    if not r[k]:
        return True
    value = float(r[k])
    return (not math.isfinite(value)) or (
        not math.isclose(value, target, rel_tol=1e-6, abs_tol=1e-6)
        and ((value > target) == (k == "primal"))
    )


baseline = index(old, "base")
previous = index(old, "edge")
checks = []
for key, r in baseline.items():
    for k in ("primal", "dual"):
        if r[k] and worse(previous[key], k, float(r[k])):
            checks.append((key, k, float(r[k])))
assert len(checks) == 7
for table in sys.argv[1:] or ["runs.csv"]:
    rows = index(HERE / table, "edge")
    passed = 0
    for key, k, target in checks:
        r = rows[key]
        assert r["sha256"] == baseline[key]["sha256"]
        ok = not worse(r, k, target)
        passed += ok
        print(
            *key,
            k,
            target,
            previous[key][k],
            r[k],
            "pass" if ok else "loss",
            "wall",
            r["wall"],
        )
    print(table, passed, "of", len(checks), "restored")
    assert passed == len(checks)
