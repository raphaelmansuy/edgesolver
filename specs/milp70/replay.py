"""Recheck every saved assignment in the independent SCIP original model."""

from pathlib import Path
import csv
import gzip
import sys
import json
import math
from pyscipopt import Model
import highspy as hs
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "audit67"))
from run import digest, check_lp  # noqa: E402
from score import compare, report, close  # noqa: E402


def read(name):
    return list(csv.DictReader((HERE / name).open()))


def main(pack):
    refs = {r["instance"]: r["reference"] for r in read("../review69/panel.csv")}
    rows = read("final.csv")
    assert len(rows) == 96 and len(refs) == 12
    archive = HERE / "points.json"
    points = {} if pack else json.loads(archive.read_text())
    seen = set()
    full = {}
    for r in rows:
        group = full.setdefault((r["budget"], r["instance"]), {})
        assert r["solver"] not in group and r["seed"] == "0"
        group[r["solver"]] = r
    assert len(full) == 24 and all(
        set(g) == {"base", "edge", "highs", "scip"} for g in full.values()
    )
    for r in rows:
        r["label"] = "release"
    rows.extend(dict(r, label="campaign") for r in read("v13.csv"))
    rows.extend(dict(r, label="final") for r in read("v10.csv"))
    rows.extend(dict(r, label="run") for r in read("results.csv"))
    rows += read("steps.csv")
    assert len(rows) == 449
    assert all(
        r["instance"] in refs and r["budget"] in {"2", "10"} and r["seed"] == "0"
        for r in rows
    )
    assert len(
        {(r["instance"], r["budget"], r["label"], r["solver"]) for r in rows}
    ) == len(rows)
    for name, ref in refs.items():
        path = Path("tmp/review69") / (name + ".mps")
        expected = digest(path)
        m = Model()
        m.hideOutput()
        m.readProblem(str(path))
        cols = {v.name: v for v in m.getVars(transformed=False)}
        h = hs.Highs()
        h.silent()
        assert h.readModel(str(path)) != hs.HighsStatus.kError
        lp = h.getLp()
        group = [r for r in rows if r["instance"] == name]
        upper = min([float(ref)] + [float(r["primal"]) for r in group if r["primal"]])
        for r in group:
            assert r["sha256"] == expected and not r["status"].lower().startswith(
                ("error", "rejected", "infeasible")
            )
            if r["dual"]:
                lb = float(r["dual"])
                assert math.isfinite(lb) and (lb <= upper or close(lb, upper))
            if r["status"].lower() == "optimal" and r["solver"] not in [
                "highs",
                "scip",
            ]:
                assert close(float(r["primal"]), float(ref)) and close(
                    float(r["dual"]), float(ref)
                )
            if not r["primal"]:
                continue
            solver = r["solver"]
            engine = solver if solver in ["highs", "scip"] else "edge"
            key = f"iter70-{r['label']}-{solver}-{name}-{r['budget']}-{r['seed']}-{engine}"
            if pack:
                points[key] = json.loads(
                    gzip.decompress(
                        (Path("tmp/audit67") / (key + ".json.gz")).read_bytes()
                    )
                )
            assert key not in seen
            seen.add(key)
            sol = m.createOrigSol()
            for j, x in points[key].items():
                m.setSolVal(sol, cols[j], x)
            assert m.checkSol(sol, original=True, completely=True), key
            assert math.isclose(
                m.getSolObjVal(sol, original=True),
                float(r["primal"]),
                abs_tol=1e-6,
                rel_tol=1e-8,
            )
            m.freeSol(sol)
            x = np.array([points[key].get(j, 0) for j in lp.col_names_])
            assert check_lp(lp, x, float(r["primal"])) <= 1e-6
    assert seen == points.keys()
    print("replayed", len(seen), "of", len(rows), "calls")
    for t in ["2", "10"]:
        d = {
            (name, 0): dict(
                edge=full[t, name]["edge"],
                **{j: full[t, name][j] for j in ["highs", "scip"]},
            )
            for name in refs
        }
        print(t, "seconds")
        report(d, refs)
        paired = [
            dict(edge=g["edge"], base=full[t, name]["base"])
            for (name, _), g in d.items()
        ]
        print(
            "vs base",
            *[compare(paired, "base", metric) for metric in ["primal", "dual"]],
        )
    if pack:
        archive.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    main("--pack" in sys.argv)
