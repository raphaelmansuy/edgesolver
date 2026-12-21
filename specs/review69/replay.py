"""Check original MILP solutions independently, including sparse zeros and costs."""

import csv
import gzip
import json
import math
import statistics
import sys
from pathlib import Path

from pyscipopt import Model

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "audit67"))
from score import report  # noqa: E402
from run import digest  # noqa: E402


def shortfall(r, ref, field):
    if not r[field]:
        return 1.0
    return min(1, abs(float(r[field]) - ref) / max(1, abs(ref)))


def replay(pack, serial):
    refs = {
        r["instance"]: r["reference"]
        for r in csv.DictReader((HERE / "panel.csv").open())
    }
    raw = list(
        csv.DictReader((HERE / ("serial.csv" if serial else "results.csv")).open())
    )
    assert len(raw) == (36 if serial else 72) and len(refs) == 12
    archive = HERE / ("serial.json" if serial else "points.json")
    points = {} if pack else json.loads(archive.read_text())
    keys = set()
    by_time = {"2": {}} if serial else {"2": {}, "10": {}}
    prefix = "review69-serial-" if serial else "review69-"
    for name, ref in refs.items():
        path = Path("tmp/review69") / (name + ".mps")
        sha = digest(path)
        m = Model()
        m.hideOutput()
        m.readProblem(str(path))
        cols = {v.name: v for v in m.getVars(transformed=False)}
        rows = [r for r in raw if r["instance"] == name]
        assert len(rows) == 3 * len(by_time)
        upper = min([float(ref)] + [float(r["primal"]) for r in rows if r["primal"]])
        for r in rows:
            budget, solver = r["budget"], r["solver"]
            assert r["sha256"] == sha and r["seed"] == "0"
            group = by_time[budget].setdefault((name, 0), {})
            assert solver not in group
            group[solver] = r
            if r["dual"]:
                lb = float(r["dual"])
                assert lb <= upper or math.isclose(
                    lb, upper, abs_tol=1e-6, rel_tol=1e-6
                )
            if not r["primal"]:
                continue
            key = f"{prefix}{name}-{budget}-0-{solver}"
            keys.add(key)
            if pack:
                points[key] = json.loads(
                    gzip.decompress(
                        (Path("tmp/audit67") / (key + ".json.gz")).read_bytes()
                    )
                )
            sol = m.createOrigSol()
            for j, x in points[key].items():
                m.setSolVal(sol, cols[j], x)
            assert m.checkSol(sol, original=True, completely=True), key
            assert math.isclose(
                m.getSolObjVal(sol, original=True),
                float(r["primal"]),
                abs_tol=1e-6,
                rel_tol=1e-8,
            ), key
            m.freeSol(sol)
    assert keys == points.keys()
    print("Replayed", len(keys))
    for t, d in by_time.items():
        assert len(d) == len(refs)
        print(t, "seconds")
        report(d, refs)
        for s in ("edge", "highs", "scip"):
            print(
                s,
                "mean capped distance, primal and dual",
                *[
                    round(
                        statistics.mean(
                            shortfall(g[s], float(refs[n]), field)
                            for (n, _), g in d.items()
                        ),
                        4,
                    )
                    for field in ("primal", "dual")
                ],
            )
    if pack:
        archive.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    replay("--pack" in sys.argv, "--serial" in sys.argv)
