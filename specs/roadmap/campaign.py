"""Paired executable comparisons with independent witness checks. Run at repository root."""

import argparse
import csv
import itertools
import json
import math
import subprocess
import sys
import tempfile
import zipfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from time import perf_counter

if not __debug__:
    raise RuntimeError("Enable Python assertions for replay")
sys.path.insert(0, str(Path("scripts").resolve()))
sys.path.insert(0, str(Path("specs/assessment").resolve()))
from compare import check_lp, digest
from vendor import check

ROOT = Path("tmp/roadmap")
VENDOR = Path("tmp/vendor")


def run(cmd, seconds):
    start = perf_counter()
    p = subprocess.run(cmd, capture_output=True, timeout=seconds + 30, check=True)
    return json.loads(p.stdout), round(perf_counter() - start, 6)


def shop(item):
    import frontier
    import market

    name, raw, seconds, seed, binaries = item
    result = {}
    with tempfile.TemporaryDirectory() as folder:
        data = Path(folder) / "shop.in"
        data.write_text(raw)
        for label, binary in binaries:
            if binary is None:
                orders = []
                _, elapsed, status, z, lb, *_ = market.schedule(
                    data, seed, seconds, 1, orders
                )
            else:
                out = Path(folder) / label
                d, elapsed = run(
                    [
                        binary,
                        VENDOR / "jobshop.hxm",
                        f"inFileName={data}",
                        f"outFileName={out}",
                        f"hxTimeLimit={seconds}",
                        f"hxSeed={seed}",
                        "hxNbThreads=1",
                    ],
                    seconds,
                )
                check("jobshop", raw, out.read_text(), d)
                status, z, lb = (
                    d["status"],
                    int(d["objectives"][0]),
                    d.get("lower_bound"),
                )
                orders = list(map(frontier.ints, out.read_text().splitlines()))
            if z is not None:
                assert frontier.RECONSTRUCT(raw, orders) <= z and (
                    lb is None or lb <= z
                )
            result.update(
                {
                    label: z,
                    label + "_s": round(elapsed, 6),
                    label + "_lb": lb,
                    label + "_status": status,
                }
            )
        return dict(
            instance=name, seed=seed, seconds=seconds, sha256=digest(data), **result
        )


def instances():
    import frontier

    source, cases, _ = frontier.shops()
    assert source == (VENDOR / "jobshop.hxm").read_bytes()
    return {n: t[2] for n, t in cases.items()}


def main():
    p = argparse.ArgumentParser()
    p.add_argument("suite", choices=["shop", "route", "mip", "lp"])
    p.add_argument("--before", default="tmp/roadmap/before")
    p.add_argument("--after", default="target/release/edgesolver")
    p.add_argument("--seconds", type=int, default=1)
    p.add_argument("--jobs", type=int, default=1)
    p.add_argument("--seed", type=int, default=0)
    p.add_argument("--limit", type=int)
    p.add_argument("--fleet", action="store_true")
    args = p.parse_args()
    cases, worker, peer = {
        "shop": (instances, shop, "cp"),
        "route": (routes, route, "pyvrp"),
        "mip": (linear_models, linear, "highs"),
        "lp": (linear_models, linear, "highs"),
    }[args.suite]
    inputs = cases()

    def tasks():
        for i, (name, raw) in enumerate(list(inputs.items())[: args.limit]):
            binaries = [("before", args.before), ("after", args.after), (peer, None)]
            if i % 2:
                binaries.reverse()
            item = (name, raw, args.seconds, args.seed, binaries)
            if args.suite in ("mip", "lp"):
                item += (args.suite == "lp",)
            if args.suite == "route":
                item += (args.fleet,)
            yield item

    with ProcessPoolExecutor(max_workers=args.jobs) as pool:
        writer = None
        for row in pool.map(worker, tasks()):
            if writer is None:
                writer = csv.DictWriter(
                    sys.stdout, fieldnames=list(row), lineterminator="\n"
                )
                writer.writeheader()
            writer.writerow(row)
            sys.stdout.flush()


def routes():
    with zipfile.ZipFile(ROOT / "instances.zip") as z:
        data = {
            Path(f).stem: z.read(f)
            for f in z.namelist()
            if "/CVRP/X-" in f and f.endswith(".vrp")
        }
    assert len(data) == 100
    return dict(sorted(data.items(), key=lambda v: int(v[0].split("-")[1][1:])))


def route(item):
    import pyvrp
    import pyvrp.stop

    name, raw, seconds, seed, binaries, fleet = item
    with tempfile.TemporaryDirectory() as folder:
        path = Path(folder) / "x.vrp"
        path.write_bytes(raw)
        src = (VENDOR / "cvrp.hxm").read_text()
        assert src.count("minimize nbTrucksUsed;") == 1
        model = path.with_suffix(".hxm")
        model.write_text(src if fleet else src.replace("minimize nbTrucksUsed;", ""))
        data = pyvrp.read(path, round_func="round")
        n = data.num_clients
        lines = [s.strip() for s in path.read_text().splitlines()]
        cap = int(next(v.split(":")[1] for v in lines if v.startswith("CAPACITY")))
        a, b = (lines.index(s) + 1 for s in ("NODE_COORD_SECTION", "DEMAND_SECTION"))
        xy = [tuple(map(int, s.split()[1:])) for s in lines[a : a + n + 1]]
        demand = [int(s.split()[1]) for s in lines[b : b + n + 1]]
        assert data.num_vehicles == n and data.vehicle_type(0).fixed_cost == 0
        result = dict(
            instance=name, seed=seed, seconds=seconds, sha256=digest(path), fleet=fleet
        )
        for label, binary in binaries:
            if binary is None:
                # Lexicographic objective by a fixed cost exceeding any possible distance.
                if fleet:
                    penalty = 2 * n * (1 + int(data.distance_matrix(0).max()))
                    data = data.replace(
                        vehicle_types=[data.vehicle_type(0).replace(fixed_cost=penalty)]
                    )
                start = perf_counter()
                sol = pyvrp.solve(
                    data, pyvrp.stop.MaxRuntime(seconds), seed=seed, collect_stats=False
                )
                elapsed = perf_counter() - start
                if not sol.best.is_feasible():
                    result.update(
                        {
                            label: None,
                            label + "_fleet": None,
                            label + "_s": round(elapsed, 6),
                        }
                    )
                    continue
                tours = [
                    [data.client(a.idx).location for a in route if a.is_client()]
                    for route in sol.best.routes()
                ]
                objective = sol.cost() - (penalty * len(tours) if fleet else 0)
            else:
                out = path.with_suffix("." + label)
                d, elapsed = run(
                    [
                        binary,
                        model,
                        f"inFileName={path}",
                        f"solFileName={out}",
                        "--expansion-limit",
                        "80000000",
                        f"hxTimeLimit={seconds}",
                        f"hxSeed={seed}",
                        "hxNbThreads=1",
                    ],
                    seconds,
                )
                lines = out.read_text().splitlines()
                tours = [[int(i) - 1 for i in row.split()] for row in lines[1:]]
                objective = d["objectives"][-1]
                assert list(map(float, lines[0].split())) == [len(tours), objective]
                if fleet:
                    assert d["objectives"][0] == len(tours)
            assert sorted(v for r in tours for v in r) == list(range(1, n + 1))
            assert all(sum(demand[i] for i in r) <= cap for r in tours)
            actual = sum(
                math.floor(math.dist(xy[i], xy[j]) + 0.5)
                for r in tours
                for i, j in itertools.pairwise([0, *r, 0])
            )
            assert actual == objective
            result.update(
                {
                    label: actual,
                    label + "_fleet": len(tours),
                    label + "_s": round(elapsed, 6),
                }
            )
        return result


def linear_models():
    paths = sorted(
        [
            *Path("tmp/miplib2017").glob("*.mps"),
            *Path("tmp/suites/miplib2017_extra").glob("*.mps"),
        ]
    )
    assert len(paths) == 31
    return {p.stem: p for p in paths}


def linear(item):
    import highspy as hs
    import numpy as np
    from pyscipopt import Model

    name, path, seconds, seed, binaries, relax = item
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) != hs.HighsStatus.kError
    with tempfile.TemporaryDirectory() as tmp:
        if relax:
            n = h.getNumCol()
            h.changeColsIntegrality(
                n, np.arange(n, dtype=np.int32), np.zeros(n, dtype=np.uint8)
            )
            path = Path(tmp) / path.name
            h.writeModel(str(path))
            h.clearModel()
            assert h.readModel(str(path)) != hs.HighsStatus.kError
        lp = h.getLp()
        assert lp.sense_ == hs.ObjSense.kMinimize
        result = dict(instance=name, seconds=seconds, seed=seed, sha256=digest(path))
        labels = []
        if not relax:
            binaries.insert(1, ("scip", None))
        names = lp.col_names_
        for label, binary in binaries:
            labels.append(label)
            nodes = iters = method = None
            if label == "highs":
                for key, val in [
                    ("time_limit", float(seconds)),
                    ("threads", 4),
                    ("random_seed", seed),
                ]:
                    assert h.setOptionValue(key, val) == hs.HighsStatus.kOk
                t = perf_counter()
                h.run()
                elapsed = perf_counter() - t
                info = h.getInfo()
                status = h.modelStatusToString(h.getModelStatus())
                z = (
                    info.objective_function_value
                    if info.primal_solution_status == 2
                    else None
                )
                x = np.array(h.getSolution().col_value) if z is not None else None
                lb = info.mip_dual_bound if not relax else None
                nodes = info.mip_node_count
            elif label == "scip":
                s = Model()
                s.hideOutput()
                s.readProblem(str(path))
                s.setRealParam("limits/time", float(seconds))
                s.setIntParam("parallel/maxnthreads", 4)
                s.setIntParam("randomization/randomseedshift", seed)
                cols = {v.name: v for v in s.getVars(transformed=False)}
                t = perf_counter()
                s.optimize()
                elapsed = perf_counter() - t
                status = str(s.getStatus())
                nodes = s.getNNodes()
                sol = s.getBestSol()
                z = s.getSolObjVal(sol) if sol is not None else None
                x = (
                    np.array([s.getSolVal(sol, cols[k]) for k in names])
                    if sol is not None
                    else None
                )
                lb = s.getDualbound()
                if abs(lb) >= 1e19:
                    lb = None
            else:
                d, elapsed = run(
                    [binary, path, f"hxTimeLimit={seconds}", f"hxSeed={seed}"], seconds
                )
                status, z, lb = d["status"], d["objective"], d["dual_bound"]
                nodes, iters, method = d["nodes"], d["lp_iters"], d["method"]
                x = (
                    np.array([d["decisions"][k] for k in names])
                    if z is not None
                    else None
                )
            err = check_lp(lp, x, z)
            if err is not None and err > 1e-6:
                status = "Rejected/" + status
                z = None
            result.update(
                {
                    label: z,
                    label + "_status": status,
                    label + "_s": round(elapsed, 6),
                    label + "_lb": lb,
                    label + "_error": err,
                    label + "_nodes": nodes,
                    label + "_lp_iters": iters,
                    label + "_method": method,
                }
            )
        incumbents = [result[label] for label in labels if result[label] is not None]
        if not relax:
            with Path("specs/assessment/reference.csv").open() as f:
                incumbents.extend(
                    float(r["miplib_benchmark_objective"])
                    for r in csv.DictReader(f)
                    if r["instance"] == name
                )
        for label in labels:
            lb = result[label + "_lb"]
            if lb is not None and incumbents:
                assert lb <= min(incumbents) + 1e-6 * max(1, abs(min(incumbents))), (
                    name,
                    label,
                    lb,
                    min(incumbents),
                )
        return result


if __name__ == "__main__":
    main()
