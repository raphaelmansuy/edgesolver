"""Independently check the saved assignments and summarize paired results."""

from pathlib import Path
import csv
import gzip
import sys
import json
import math
from pyscipopt import Model
import highspy as hs
import numpy as np
from order import original, variant, signature

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "audit67"))
from run import digest, check_lp  # noqa: E402
from score import compare, close  # noqa: E402


def read(name):
    return list(csv.DictReader((HERE / name).open()))


def check(path, group, ref, points, pack, prefix="audit71"):
    m = Model()
    m.hideOutput()
    m.readProblem(str(path))
    cols = {v.name: v for v in m.getVars(transformed=False)}
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) != hs.HighsStatus.kError
    lp = h.getLp()
    assert lp.sense_ == hs.ObjSense.kMinimize
    upper = min([float(ref)] + [float(r["primal"]) for r in group if r["primal"]])
    used = set()
    verified = {path}
    original_signature = None
    for r in group:
        name = r["instance"]
        source = variant(name, r["layout"]) if "layout" in r else path
        assert r["sha256"] == digest(source)
        if source not in verified:
            if original_signature is None:
                original_signature = signature(path)
            assert signature(source) == original_signature
            verified.add(source)
        assert (
            not r["status"].lower().startswith(("error", "infeasible", "rejected"))
        ), r
        if r["dual"]:
            v = float(r["dual"])
            assert math.isfinite(v) and (v <= upper or close(v, upper)), r
        if r["status"].lower() == "optimal":
            assert close(float(r["primal"]), float(ref)) and close(
                float(r["dual"]), float(ref)
            ), r
        if not r["primal"]:
            continue
        solver = r["solver"]
        key = f"{prefix}-{r['tag']}-{name}-{r['budget']}-{r['seed']}-{'edge' if solver == 'base' else solver}"
        if pack:
            points[key] = json.loads(
                gzip.decompress((Path("tmp/audit67") / (key + ".json.gz")).read_bytes())
            )
        assert key not in used
        used.add(key)
        sol = m.createOrigSol()
        for j, v in points[key].items():
            m.setSolVal(sol, cols[j], v)
        assert m.checkSol(sol, original=True, completely=True), key
        z = float(r["primal"])
        assert math.isclose(
            m.getSolObjVal(sol, original=True), z, abs_tol=1e-6, rel_tol=1e-8
        )
        m.freeSol(sol)
        x = np.array([points[key].get(j, 0.0) for j in lp.col_names_])
        assert check_lp(lp, x, z) <= 1e-6
    return used


def score(rows, refs, labels):
    groups = {}
    for r in rows:
        key = r["instance"]
        lab = r.get("layout", r["solver"])
        assert key in refs and lab in labels and r["seed"] == "0"
        g = groups.setdefault(key, {})
        assert lab not in g
        g[lab] = r
    assert groups.keys() == refs.keys() and all(
        g.keys() == set(labels) for g in groups.values()
    )
    for lab in labels:
        g = [(r[lab], float(refs[k])) for k, r in groups.items()]
        print(
            lab,
            "points, optimal, finite dual, >110% time",
            sum(bool(r["primal"]) for r, _ in g),
            sum(r["status"].lower() == "optimal" for r, _ in g),
            sum(bool(r["dual"]) for r, _ in g),
            sum(float(r["seconds"]) > 1.1 * float(r["budget"]) for r, _ in g),
        )
        for metric in ["primal", "dual"]:
            dist = [
                abs(float(r[metric]) - v) / max(1, abs(v)) if r[metric] else math.inf
                for r, v in g
            ]
            print(
                metric,
                "1%,5%,10%,mean clipped",
                *[sum(x <= t for x in dist) for t in [0.01, 0.05, 0.10]],
                round(sum(min(1, x) for x in dist) / len(dist), 4),
            )
    for lab in labels[1:]:
        pairs = [dict(edge=r[labels[0]], **{lab: r[lab]}) for r in groups.values()]
        print(
            labels[0],
            "vs",
            lab,
            compare(pairs, lab, "primal"),
            compare(pairs, lab, "dual"),
        )


def main(pack):
    archive = HERE / "points.json"
    points = {} if pack else json.loads(archive.read_text())
    used = set()
    refs = {r["instance"]: r["reference"] for r in read("panel.csv")}
    prev = {r["instance"]: r["reference"] for r in read("../review69/panel.csv")}
    assert len(refs) == len(prev) == 12 and refs.keys().isdisjoint(prev)
    fresh = []
    for file, tag, budgets, labels in [
        ("results.csv", "frozen", ["2", "10"], ["edge", "base", "highs", "scip"]),
        ("serial.csv", "serial", ["2"], ["edge", "highs", "scip"]),
    ]:
        rows = read(file)
        assert all(r["budget"] in budgets for r in rows)
        for b in budgets:
            print(tag, b)
            score([r for r in rows if r["budget"] == b], refs, labels)
        fresh.extend(dict(r, tag=tag + "-" + r["solver"]) for r in rows)
    print("development panel order sensitivity")
    order = read("order.csv")
    score(order, prev, ["original", "rows", "columns"])
    for r in order:
        assert r["budget"] == "2" and r["solver"] == "edge"
        r["tag"] = r["layout"]
    for name, ref in {**refs, **prev}.items():
        path = Path("tmp/71") / (name + ".mps") if name in refs else original(name)
        used.update(
            check(
                path,
                [r for r in fresh + order if r["instance"] == name],
                ref,
                points,
                pack,
            )
        )
    assert used == points.keys()
    print("replayed", len(used), "assignments from", len(fresh + order), "calls")
    if pack:
        archive.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--pack" in sys.argv)
