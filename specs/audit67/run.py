"""Run the frozen audit. From the repo root, redirect stdout to a CSV."""

import csv
import gzip
import json
import math
import subprocess
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from time import perf_counter
import highspy as hs
import numpy as np
from pyscipopt import Model

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "assessment"))
from compare import check_lp, digest  # noqa: E402


def solve(
    job, source=None, prefix="", original=None, binary="target/release/edgesolver"
):
    name, seed, sec, solver = job
    path = source or Path("tmp/audit67/data") / (name + ".mps")
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(original or path)) != hs.HighsStatus.kError
    lp = h.getLp()
    assert lp.sense_ == hs.ObjSense.kMinimize
    r = dict(
        instance=name,
        sha256=digest(path),
        seed=seed,
        budget=sec,
        solver=solver,
        status="",
        seconds="",
        primal="",
        dual="",
        violation="",
        nodes="",
        detail="",
    )
    start = perf_counter()
    try:
        if solver == "edge":
            result = subprocess.run(
                [
                    binary,
                    path,
                    f"hxSeed={seed}",
                    f"hxTimeLimit={sec}",
                ],
                capture_output=True,
                timeout=sec + 30,
                check=True,
            )
            r["seconds"] = perf_counter() - start
            d = json.loads(result.stdout)
            r["detail"] = d["method"]
            r["status"] = d["status"]
            z, lb = d["objective"], d["dual_bound"]
            r["nodes"] = d["nodes"]
            if z is not None:
                x = np.array([d["decisions"][j] for j in lp.col_names_])
        elif solver == "highs":
            for k, v in (
                ("threads", 4),
                ("random_seed", seed),
                ("time_limit", float(sec)),
            ):
                assert h.setOptionValue(k, v) == hs.HighsStatus.kOk
            start = perf_counter()
            h.run()
            r["seconds"] = perf_counter() - start
            r["status"] = h.modelStatusToString(h.getModelStatus())
            info = h.getInfo()
            r["nodes"] = info.mip_node_count
            z = (
                info.objective_function_value
                if info.primal_solution_status == 2
                else None
            )
            lb = info.mip_dual_bound
            if z is not None:
                x = np.array(h.getSolution().col_value)
        else:
            s = Model()
            s.hideOutput()
            s.readProblem(str(path))
            s.setRealParam("limits/time", float(sec))
            s.setIntParam("parallel/maxnthreads", 4)
            s.setIntParam("randomization/randomseedshift", seed)
            cols = {v.name: v for v in s.getVars(transformed=False)}
            start = perf_counter()
            s.optimize()
            r["seconds"] = perf_counter() - start
            r["status"] = str(s.getStatus())
            r["nodes"] = s.getNNodes()
            sol = s.getBestSol()
            z = s.getObjVal() if sol is not None else None
            lb = s.getDualbound()
            if z is not None:
                x = np.array([s.getSolVal(sol, cols[j]) for j in lp.col_names_])
        if lb is not None and math.isfinite(lb) and abs(lb) < 1e19:
            r["dual"] = lb
        if z is not None:
            e = check_lp(lp, x, z)
            r["violation"] = e
            if e <= 1e-6:
                out = (
                    Path("tmp/audit67")
                    / f"{prefix}{name}-{sec}-{seed}-{solver}.json.gz"
                )
                with gzip.open(out, "wt") as f:
                    json.dump(
                        {
                            j: float(v)
                            for j, v in zip(lp.col_names_, x, strict=True)
                            if v
                        },
                        f,
                    )
                r["primal"] = z
            else:
                r["status"] = "Rejected/" + r["status"]
    except Exception as error:
        if not r["seconds"]:
            r["seconds"] = perf_counter() - start
        r["detail"] = repr(error)[:220]
        r["status"] = "Error/" + r["status"]
    r["seconds"] = round(r["seconds"], 6)
    return r


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    panel = list(csv.DictReader((HERE / "panel.csv").open()))
    solvers = ["edge", "highs", "scip"]
    with ProcessPoolExecutor(3) as pool:
        i = 0
        for seconds, seed in [(2, 0), (2, 1), (10, 0)]:
            jobs = [
                (r["instance"], seed, seconds, solvers[(k + j + seed) % 3])
                for start in range(0, len(panel), 3)
                for k in range(3)
                for j, r in enumerate(panel[start : start + 3])
            ]
            for row in pool.map(solve, jobs):
                if not i:
                    w = csv.DictWriter(
                        sys.stdout, fieldnames=list(row), lineterminator="\n"
                    )
                    w.writeheader()
                w.writerow(row)
                sys.stdout.flush()
                i += 1
