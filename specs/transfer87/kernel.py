"""Both exchange passes start from each identical archived point, with no time limit."""

import csv
import gzip
import json
import math
import sys
from contextlib import nullcontext
import subprocess
from collections import Counter
import highspy as hs
from pyscipopt import Model
import numpy as np
from bench87 import HERE, source, digest
from run import check_lp


def compare(path, points):
    m = Model()
    m.hideOutput()
    m.readProblem(str(path))
    cols = {v.name: v for v in m.getVars(transformed=False)}
    h = hs.Highs()
    h.silent()
    h.readModel(str(path))
    lp = h.getLp()
    names = lp.col_names_
    for key, values in points.items():
        output = subprocess.check_output(
            ["tmp/87/kernel", path],
            text=True,
            input="".join(f"{j}\t{x}\n" for j, x in values.items()),
        )
        original, rest = output.split("\n", 1)
        check_lp_input = check_lp(
            lp, np.array([values.get(j, 0.0) for j in names]), float(original)
        )
        assert check_lp_input <= 1e-6
        old, new, empty = rest.split("\n\n")
        assert not empty
        objs = []
        for sol in (old, new):
            first, *parts = sol.splitlines()
            z = float(first)
            objs.append(z)
            d = {j: float(v) for j, v in (line.split("\t") for line in parts)}
            assert check_lp(lp, np.array([d.get(j, 0.0) for j in names]), z) <= 1e-6
            candidate = m.createOrigSol()
            for j, x in d.items():
                m.setSolVal(candidate, cols[j], x)
            assert m.checkSol(candidate, original=True, completely=True)
            assert math.isclose(
                m.getSolObjVal(candidate, original=True), z, abs_tol=1e-6, rel_tol=1e-8
            )
            m.freeSol(candidate)
        yield key, original, *objs


def current():
    all_points = json.loads(gzip.decompress((HERE / "points.json.gz").read_bytes()))
    groups = {}
    for table in ("runs", "repeat"):
        for r in csv.DictReader((HERE / f"{table}.csv").open()):
            if r["primal"]:
                n = r["instance"]
                key = (
                    f"transfer87-{r['tag']}-{n}-{r['budget']}-{r['seed']}-{r['solver']}"
                )
                groups.setdefault(n, {})[key] = all_points[key]
    return groups, lambda n: nullcontext(source(n))


def history():
    folder = HERE.parent / "transfer85"
    sys.path.insert(0, str(folder))
    from run85 import source as old

    archive = json.loads(gzip.decompress((folder / "proved.json.gz").read_bytes()))
    groups = {}
    for r in csv.DictReader((folder / "proved.csv").open()):
        if r["tag"] == "provededge" and r["primal"]:
            n = r["instance"]
            key = f"transfer85-provededge-{n}-2-0-edge"
            groups[n] = {key: archive[key]}
            with old(n) as path:
                assert digest(path) == r["sha256"]
    return groups, old


def evaluate(groups, get_source):
    totals = Counter()
    for n, points in groups.items():
        with get_source(n) as path:
            verified = list(compare(path, points))
        for key, original, a, b in verified:
            totals[
                "tie"
                if math.isclose(a, b, abs_tol=1e-6, rel_tol=1e-6)
                else "win"
                if b < a
                else "loss"
            ] += 1
            if float(original) != a or a != b:
                print(key, original, a, b)
    print("all starts", sum(totals.values()), dict(totals))


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    evaluate(*(history() if "--history" in sys.argv else current()))
