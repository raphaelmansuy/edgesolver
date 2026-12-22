"""Apply integer actions literally, leaving continuous values unchanged."""

import csv
import gzip
import json
import math
import sys
from pathlib import Path
from audit import HERE, source, hs, np, check_lp, edge, digest


def test(r, point, f):
    assert digest(f) == r["sha256"]
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(f)) != hs.HighsStatus.kError
    p = h.getLp()
    x = np.array([point.get(k, 0.0) for k in p.col_names_])
    v = check_lp(p, x, float(r["primal"]))
    idx = [j for j, t in enumerate(p.integrality_) if t == hs.HighsVarType.kInteger]
    delta = max(abs(x[idx] - np.rint(x[idx])), default=0.0)
    x[idx] = np.rint(x[idx])
    z = p.offset_ + math.fsum(p.col_cost_ * x)
    return [
        r["instance"],
        r["solver"],
        r["budget"],
        r["primal"],
        v,
        delta,
        check_lp(p, x, z),
        z,
    ]


if __name__ == "__main__":
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        "instance solver budget objective original_error integer_delta rounded_error rounded_objective".split()
    )
    for suffix in ("", "-long"):
        pts = json.loads(
            gzip.decompress((HERE / f"points{suffix}.json.gz").read_bytes())
        )
        for r in csv.DictReader((HERE / f"runs{suffix}.csv").open()):
            if r["primal"]:
                n, s, b = r["instance"], r["solver"], r["budget"]
                w.writerow(test(r, pts[f"assessment94-{s}-{n}-{b}-0-{s}"], source(n)))
    f = Path("tmp/94/beavma.mps")
    original = next(
        r
        for r in csv.DictReader((HERE.parent / "assessment86/runs.csv").open())
        if r["instance"] == "beavma"
    )
    assert digest(f) == original["sha256"]
    if "--build" in sys.argv:
        r = edge("beavma")
        point = json.loads(
            gzip.decompress(
                Path(
                    "tmp/audit67/assessment94-edge-beavma-5-0-edge.json.gz"
                ).read_bytes()
            )
        )
        (HERE / "beavma.json").write_text(json.dumps([r, point], sort_keys=True) + "\n")
    r, point = json.loads((HERE / "beavma.json").read_text())
    w.writerow(test(r, point, f))
