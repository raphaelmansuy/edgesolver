"""Recheck every accepted point on original models, including the permuted results."""

import csv
import gzip
import json
import math
import sys
from fractions import Fraction as F
from pyscipopt import Model
from proof import HERE, read_mps

sys.path.insert(0, str(HERE.parent / "unseen"))
from verify import schedule, check

sys.path.insert(0, str(HERE.parent / "audit67"))
from order import ROOTS, DATA  # noqa: E402
from run import digest  # noqa: E402
from score import read, compare, panel  # noqa: E402


def main(pack, folder):
    results = list(csv.DictReader((folder / "results.csv").open()))
    assert len(results) == 100
    refs = {r["instance"]: r["sha256"] for r in read("results")}
    refs.update(
        {r["instance"]: r["sha256"] for r in read("order") if r["order"] == "0"}
    )
    archive = folder / "points.json"
    points = {} if pack else json.loads(archive.read_text())
    seen = set()
    models = {}
    original = ROOTS[1] / "ns1208400.mps"
    decimal = read_mps(original, refs[original.stem])
    schedule(decimal)
    rational = decimal._replace(
        rows={
            i: (
                s,
                {j: F(1, 3) if v == F("0.3333333333") else v for j, v in row.items()},
            )
            for i, (s, row) in decimal.rows.items()
        }
    )
    layouts = []
    for r in results:
        name = r["instance"]
        layout = r["layout"]
        solver = r["solver"]
        assert r["status"].lower() not in ("error", "rejected")
        if layout in ["panel", "0"]:
            assert r["sha256"] == refs[name]
        if name == "neos859080":
            assert not r["primal"]
            if solver == "edge":
                assert r["status"] == "Infeasible" and r["nodes"] == "0", r
        if name == "ns1208400" and solver == "edge":
            assert r["status"] == "Optimal" and float(r["dual"]) == 2, r
            layouts.append(layout)
        if not r["primal"]:
            continue
        key = f"iter68-{layout}-{solver}-{name}-2-0-{'edge' if solver == 'base' else solver}"
        if pack:
            points[key] = json.loads(
                gzip.decompress((DATA / (key + ".json.gz")).read_bytes())
            )
        assert key not in seen
        seen.add(key)
        p = points[key]
        if name not in models:
            path = (
                original if name == original.stem else DATA / "data" / (name + ".mps")
            )
            assert digest(path) == refs[name]
            m = Model()
            m.hideOutput()
            m.readProblem(str(path))
            models[name] = m, {v.name: v for v in m.getVars(transformed=False)}
        m, cols = models[name]
        sol = m.createOrigSol()
        for col, x in p.items():
            m.setSolVal(sol, cols[col], x)
        assert m.checkSol(sol, original=True, completely=True), key
        assert math.isclose(
            m.getSolObjVal(sol, original=True),
            float(r["primal"]),
            abs_tol=1e-6,
            rel_tol=1e-8,
        )
        m.freeSol(sol)
        if name == "ns1208400" and solver == "edge":
            record = dict(nonzero=p, columns=len(cols), objective=2)
            assert check(decimal, record, F(1, 10**7)) == (2, 1e-10)
            assert check(rational, record) == (2, 0)
    assert seen == points.keys() and len(set(layouts)) == 15
    print("replayed", len(seen), "league", len(layouts))
    if pack:
        archive.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )
    main_rows = [r for r in results if r["layout"] == "panel"]
    panel([r for r in main_rows if r["solver"] != "base"])
    d = {}
    for r in main_rows:
        if r["instance"] not in ["neos859080", "fhnw-binpack4-4"]:
            d.setdefault(r["instance"], {})[r["solver"]] = r
    print("vs base", *[compare(d.values(), "base", s) for s in ["primal", "dual"]])


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    main(
        "--pack" in sys.argv,
        HERE / "intermediate" if "--intermediate" in sys.argv else HERE,
    )
