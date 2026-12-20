"""Controlled local 0.2 benchmark. Run with scripts/market-requirements.txt."""

import argparse
import csv
import hashlib
import json
import os
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path
from time import perf_counter as clock

# ruff: noqa: E402
# Configure native libraries before importing them.
if not __debug__:
    raise RuntimeError("Benchmarks require Python assertions")

for key in ("OMP_NUM_THREADS", "OPENBLAS_NUM_THREADS", "VECLIB_MAXIMUM_THREADS"):
    os.environ[key] = "1"

import highspy as hp
import numpy as np
import pyvrp
from ortools.algorithms.python import knapsack_solver as ks
from ortools.sat.python import cp_model as cp
from vendor import ROOT, check, ints

HERE = ROOT / "specs/market"
INPUTS = json.loads((HERE / "inputs.json").read_text())
REV = "7474b068a8effa7f39448b241314b615c9271525"
ADAPTER = ROOT / "target/release/examples/market"


def fetch_file(path, url, fetch):
    if not path.exists() and fetch:
        path.parent.mkdir(exist_ok=True, parents=True)
        subprocess.run(
            ["curl", "--proto", "=https", "-fsSL", url, "-o", path], check=True
        )


def prepare(work, fetch):
    for name, files in INPUTS.items():
        if name != "X":
            archive = ROOT / f"tmp/vendor/{name}.zip"
            fetch_file(
                archive, f"https://www.hexaly.com/examples/last/{name}.zip", fetch
            )
        for member, digest in files.items():
            if name == "X":
                path = ROOT / "tmp/market-data" / member
                fetch_file(
                    path,
                    f"https://raw.githubusercontent.com/PyVRP/Instances/{REV}/CVRP/{member}",
                    fetch,
                )
                raw = path.read_bytes()
            else:
                with zipfile.ZipFile(archive) as z:
                    item = z.getinfo(f"{name}/{member}")
                    assert item.file_size < 10_000_000
                    raw = z.read(item)
            assert hashlib.sha256(raw).hexdigest() == digest, member
            (work / Path(member).name).write_bytes(raw)
    # Standard CVRPLIB minimizes distance. Keep the original reader, route
    # constraints and two-column output. Only remove the fleet objective.
    src = (work / "cvrp.hxm").read_bytes()
    drop = b"minimize nbTrucksUsed;"
    assert src.count(drop) == 1
    (work / "distance.hxm").write_bytes(src.replace(drop, b""))


def zz(work, name, path, seed, budget):
    model = "distance" if name == "cvrp" else name
    out = work / "witness"
    if out.exists():
        out.unlink()
    raw = subprocess.check_output(
        [ADAPTER, work / (model + ".hxm"), path, str(seed), str(budget), out],
        timeout=budget + 45,
    )
    report = json.loads(raw)
    s = report["solution"]
    obj = s["objectives"]
    if not obj:
        return report["setup"], report["elapsed"], s["status"], None, None, None, ""
    (score,) = obj
    text = out.read_text()
    vehicles = None
    if name == "cvrp":
        vehicles = ints(text.splitlines()[0])[0]
        s["objectives"] = [vehicles, score]
    check(name, path.read_text(), text, s, require_exact=False)
    bound = score if s["status"] == "Optimal" else None
    return (
        report["setup"],
        report["elapsed"],
        s["status"],
        score,
        bound,
        vehicles,
        s["method"],
    )


def routing(path, seed, budget):
    t = clock()
    data = pyvrp.read(path, round_func="round")
    assert (
        data.num_vehicles == data.num_clients and data.vehicle_type(0).fixed_cost == 0
    )
    setup = clock() - t
    t = clock()
    result = pyvrp.solve(
        data, pyvrp.stop.MaxRuntime(budget), seed=seed, collect_stats=False
    )
    elapsed = clock() - t
    if not result.best.is_feasible():
        return setup, elapsed, "Unknown", None, None, None, "ILS"
    n = result.best.num_routes()
    cost = result.best.distance()
    assert cost == result.cost()
    routes = [
        [
            data.client(a.idx).location + 1
            for a in r
            if a.type == pyvrp.ActivityType.CLIENT
        ]
        for r in result.best.routes()
    ]
    text = f"{n} {cost}\n" + "\n".join(" ".join(map(str, r)) for r in routes)
    check(
        "cvrp",
        path.read_text(),
        text,
        dict(decisions={}, status="Feasible", objectives=[n, cost], violation=0),
    )
    return setup, elapsed, "Feasible", cost, None, n, "ILS"


def schedule(path, seed, budget, workers=1, capture=None):
    t = clock()
    data = path.read_text()
    lines = data.splitlines()
    jobs, machines = ints(lines[1])[:2]
    durations = list(map(ints, lines[3 : 3 + jobs]))
    order = list(map(ints, lines[4 + jobs : 4 + jobs * 2]))
    horizon = sum(map(sum, durations))
    model = cp.CpModel()
    starts, ends = {}, {}
    tasks = [[] for _ in range(machines)]
    makespan = model.new_int_var(0, horizon, "makespan")
    for j, ops in enumerate(order):
        prev = 0
        for idx, dur in zip(ops, durations[j]):
            m = idx - 1
            a = starts[j, m] = model.new_int_var(0, horizon, "")
            z = ends[j, m] = model.new_int_var(0, horizon, "")
            tasks[m].append(model.new_interval_var(a, dur, z, ""))
            model.add(a >= prev)
            prev = z
        model.add(makespan >= prev)
    for machine in tasks:
        model.add_no_overlap(machine)
    model.minimize(makespan)
    solver = cp.CpSolver()
    solver.parameters.num_search_workers = workers
    solver.parameters.max_time_in_seconds = budget
    solver.parameters.random_seed = seed
    setup = clock() - t
    t = clock()
    status = solver.solve(model)
    elapsed = clock() - t
    bound = solver.best_objective_bound
    if status not in (cp.OPTIMAL, cp.FEASIBLE):
        return (
            setup,
            elapsed,
            solver.status_name(status),
            None,
            bound,
            None,
            "no-overlap",
        )
    x = {
        f"{tag}(tasks[{j}][{m}])": solver.value(v)
        for tag, values in (("start", starts), ("end", ends))
        for (j, m), v in values.items()
    }
    seq = [
        " ".join(
            map(
                str,
                sorted(
                    range(jobs),
                    key=lambda j: (
                        solver.value(starts[j, m]),
                        solver.value(ends[j, m]),
                    ),
                ),
            )
        )
        for m in range(machines)
    ]
    if capture is not None:
        capture.extend(map(ints, seq))
    # A feasible (interrupted) solution can leave slack in the objective
    # variable. Measure actual completion while preserving the solver bound.
    score = max(map(solver.value, ends.values()))
    assert score <= solver.value(makespan)
    if status == cp.OPTIMAL:
        assert score == solver.value(makespan)
    status = "Optimal" if status == cp.OPTIMAL else "Feasible"
    check(
        "jobshop",
        data,
        "\n".join(seq),
        dict(status=status, decisions=x, objectives=[score], violation=0),
    )
    return setup, elapsed, status, score, bound, None, "no-overlap"


def capacity(path, seed, budget, engine):
    t = clock()
    data = path.read_text()
    n, *a, cap = ints(data)
    w, v = a[:n], a[n:]
    if engine.startswith("HiGHS"):
        solver = hp.Highs()
        for key, val in [
            ("output_flag", False),
            ("threads", 1),
            ("time_limit", float(budget)),
            ("mip_rel_gap", 0.0),
            ("mip_abs_gap", 0.0),
            ("random_seed", seed),
        ]:
            assert solver.setOptionValue(key, val) == hp.HighsStatus.kOk
        if engine.endswith("-raw"):
            assert solver.setOptionValue("presolve", "off") == hp.HighsStatus.kOk
        ids = np.arange(n, dtype=np.int32)
        ok = hp.HighsStatus.kOk
        assert solver.addVars(n, np.zeros(n), np.ones(n)) == ok
        assert solver.changeColsCost(n, ids, np.array(v, dtype=float)) == ok
        assert solver.changeColsIntegrality(n, ids, np.ones(n, dtype=np.uint8)) == ok
        assert solver.addRow(-hp.kHighsInf, cap, n, ids, np.array(w, dtype=float)) == ok
        solver.setMaximize()
        setup = clock() - t
        t = clock()
        solver.run()
        elapsed = clock() - t
        info = solver.getInfo()
        if not solver.getSolution().value_valid:
            return setup, elapsed, "Unknown", None, info.mip_dual_bound, None, "MILP"
        chosen = [i for i, x in enumerate(solver.getSolution().col_value) if x > 0.5]
        score = solver.getObjectiveValue()
        proven = solver.getModelStatus() == hp.HighsModelStatus.kOptimal
        bound = info.mip_dual_bound
        method = "MILP"
    else:
        solver = ks.KnapsackSolver(
            ks.SolverType.KNAPSACK_MULTIDIMENSION_BRANCH_AND_BOUND_SOLVER, "kp"
        )
        if engine.endswith("-raw"):
            solver.set_use_reduction(False)
        solver.init(v, [w], [cap])
        solver.set_time_limit(budget)
        setup = clock() - t
        t = clock()
        score = solver.solve()
        elapsed = clock() - t
        chosen = [i for i in range(n) if solver.best_solution_contains(i)]
        proven = solver.is_solution_optimal()
        bound = score if proven else None
        method = "B&B"
    status = "Optimal" if proven else "Feasible"
    check(
        "knapsack",
        data,
        f"{round(score)}\n" + " ".join(map(str, chosen)),
        dict(status=status, decisions={}, objectives=[score], violation=0),
        require_exact=False,
    )
    return setup, elapsed, status, round(score), bound, None, method


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--fetch", action="store_true")
    parser.add_argument("--seeds", type=int, default=3)
    parser.add_argument("--seconds", type=int, default=1)
    parser.add_argument("--family", choices=["knapsack", "jobshop", "cvrp"])
    parser.add_argument("--only", help="one input file basename")
    parser.add_argument(
        "--controls",
        action="store_true",
        help="knapsack only, disable baseline presolve/reduction",
    )
    args = parser.parse_args()
    if args.controls:
        args.family = "knapsack"
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(
        "family,instance,engine,seed,limit_s,setup_ms,solve_ms,status,objective,bound,vehicles,method".split(
            ","
        )
    )
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        prepare(work, args.fetch)
        for name, rivals in [
            ("jobshop", ["CP-SAT"]),
            ("cvrp", ["PyVRP"]),
            ("knapsack", ["HiGHS", "OR-KP"]),
        ]:
            if args.family and name != args.family:
                continue
            paths = INPUTS["X" if name == "cvrp" else name]
            for idx, member in enumerate(paths):
                path = work / Path(member).name
                if member.endswith(".hxm") or (args.only and path.name != args.only):
                    continue
                engines = (
                    ["HiGHS-raw", "OR-KP-raw"] if args.controls else ["ZZ", *rivals]
                )
                for seed in range(1, args.seeds + 1):
                    shift = (idx + seed) % len(engines)
                    for engine in engines[shift:] + engines[:shift]:
                        if engine == "ZZ":
                            result = zz(work, name, path, seed, args.seconds)
                        elif engine == "PyVRP":
                            result = routing(path, seed, args.seconds)
                        elif engine == "CP-SAT":
                            result = schedule(path, seed, args.seconds)
                        else:
                            result = capacity(path, seed, args.seconds, engine)
                        setup, elapsed, *metrics = result
                        writer.writerow(
                            [
                                name,
                                path.name,
                                engine,
                                seed,
                                args.seconds,
                                round(setup * 1000, 5),
                                round(elapsed * 1000, 5),
                                *metrics,
                            ]
                        )
                        sys.stdout.flush()


if __name__ == "__main__":
    main()
