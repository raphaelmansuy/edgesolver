"""Second read of original MPS and sparse points with SCIP, including HiGHS points."""

import csv
import gzip
import json
import math
import sys
from pyscipopt import Model
from order import ROOTS, DATA
from run import HERE, digest

if not __debug__:
    raise RuntimeError("Enable assertions")
archive = HERE / "witnesses.json"
pack = sys.argv[1:] == ["--pack"]
points = {} if pack else json.loads(archive.read_text())
used = set()
for table in ["results", "order", "serial"]:
    rows = list(csv.DictReader((HERE / f"{table}.csv").open()))
    models = {}
    count = 0
    for r in sorted(rows, key=lambda r: r["instance"]):
        if not r["primal"]:
            continue
        name = r["instance"]
        if name not in models:
            path = next(
                p / (name + ".mps")
                for p in [DATA / "data", *ROOTS]
                if (p / (name + ".mps")).exists()
            )
            base = rows
            if table == "serial" and name == "ns1208400":
                base = list(csv.DictReader((HERE / "order.csv").open()))
            assert digest(path) == next(
                q["sha256"]
                for q in base
                if q["instance"] == name and q.get("order", "0") == "0"
            )
            m = Model()
            m.hideOutput()
            m.readProblem(str(path))
            m.setRealParam("numerics/feastol", 1e-6)
            cols = {v.name: v for v in m.getVars(transformed=False)}
            assert len(cols) == m.getNVars()
            models[name] = m, cols
        m, cols = models[name]
        prefix = (
            r["order"] + "-"
            if table == "order"
            else r["test"] + "-"
            if table == "serial"
            else ""
        )
        key = f"{prefix}{name}-{r['budget']}-{r['seed']}-{r['solver']}"
        if pack:
            points[key] = json.loads(
                gzip.decompress((DATA / (key + ".json.gz")).read_bytes())
            )
        sol = m.createOrigSol()
        for col, x in points[key].items():
            m.setSolVal(sol, cols[col], x)
        assert m.checkSol(sol, original=True, completely=True), key
        assert math.isclose(
            m.getSolObjVal(sol, original=True),
            float(r["primal"]),
            abs_tol=1e-6,
            rel_tol=1e-8,
        ), key
        m.freeSol(sol)
        assert key not in used
        used.add(key)
        count += 1
    print(table, count)
assert used == points.keys()
if pack:
    archive.write_text(
        "{\n"
        + ",\n".join(
            json.dumps(k) + ": " + json.dumps(v, sort_keys=True, separators=(",", ":"))
            for k, v in sorted(points.items())
        )
        + "\n}\n"
    )
