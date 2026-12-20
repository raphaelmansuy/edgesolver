"""Run from repo root after building --release and populating the local benchmark cache.
Usage: python specs/assessment/compare.py mip > tmp/mip.csv (or shop, route).
"""

import csv
import hashlib
import json
import math
import subprocess
import sys
import tempfile
import time
from pathlib import Path

if not __debug__:
    raise RuntimeError("Validation requires Python assertions.")
TMP = Path("tmp")
BIN = "target/release/edgesolver"


def edge(model, seconds, seed=0, data=None, workers=4):
    cmd = [BIN, model, f"hxTimeLimit={seconds}", f"hxSeed={seed}"]
    if data:
        cmd += [f"inFileName={data}", f"hxNbThreads={workers}"]
    t = time.perf_counter()
    proc = subprocess.run(cmd, capture_output=True, check=True, timeout=25)
    return json.loads(proc.stdout), round(time.perf_counter() - t, 4)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def check_lp(lp, x, obj):
    import highspy as hs
    import numpy as np

    if obj is None:
        return None
    a = lp.a_matrix_
    assert a.format_ == hs.MatrixFormat.kColwise and len(x) == lp.num_col_
    assert np.isfinite(x).all() and math.isfinite(obj)
    values = np.repeat(x, np.diff(a.start_)) * a.value_
    ax = np.bincount(a.index_, weights=values, minlength=lp.num_row_)
    ints = [j for j, k in enumerate(lp.integrality_) if k == hs.HighsVarType.kInteger]
    assert all(
        k in (hs.HighsVarType.kInteger, hs.HighsVarType.kContinuous)
        for k in lp.integrality_
    )
    err = max(
        0,
        max(lp.row_lower_ - ax),
        max(ax - lp.row_upper_),
        max(lp.col_lower_ - x),
        max(x - lp.col_upper_),
        max(abs(x[ints] - np.rint(x[ints])), default=0),
    )
    recomputed = lp.offset_ + math.fsum(lp.col_cost_ * x)
    assert math.isclose(recomputed, obj, rel_tol=1e-8, abs_tol=1e-6), (recomputed, obj)
    return float(err)


def mip(relax=False):
    import highspy as hs
    import numpy as np

    paths = sorted(
        list(TMP.glob("miplib2017/*.mps"))
        + list(TMP.glob("suites/miplib2017_extra/*.mps"))
    )
    assert len(paths) == 31
    for path in paths:
        h = hs.Highs()
        h.silent()
        h.setOptionValue("threads", 4)
        h.setOptionValue("time_limit", 2.0)
        assert h.readModel(str(path)) != hs.HighsStatus.kError
        if relax:
            n = h.getNumCol()
            assert (
                h.changeColsIntegrality(
                    n, np.arange(n, dtype=np.int32), np.zeros(n, dtype=np.uint8)
                )
                == hs.HighsStatus.kOk
            )
            with tempfile.TemporaryDirectory() as td:
                relaxed = Path(td) / path.name
                assert h.writeModel(str(relaxed)) != hs.HighsStatus.kError
                h.clearModel()
                assert h.readModel(str(relaxed)) != hs.HighsStatus.kError
                assert not any(h.getLp().integrality_)
                model_hash = digest(relaxed)
                d, wall = edge(relaxed, 2)
        else:
            model_hash = digest(path)
            d, wall = edge(path, 2)
        lp = h.getLp()
        assert lp.sense_ == hs.ObjSense.kMinimize
        z = d["objective"]
        x = (
            np.array([d["decisions"][k] for k in lp.col_names_])
            if z is not None
            else None
        )
        ze = check_lp(lp, x, z)
        t = time.perf_counter()
        h.run()
        ht = round(time.perf_counter() - t, 4)
        info = h.getInfo()
        obj = (
            info.objective_function_value if info.primal_solution_status == 2 else None
        )
        he = check_lp(lp, np.array(h.getSolution().col_value), obj)
        yield dict(
            instance=path.stem,
            edge_status=d["status"],
            edge=z,
            edge_lb=d["dual_bound"],
            edge_error=ze,
            edge_wall=wall,
            highs_status=h.modelStatusToString(h.getModelStatus()),
            highs=obj,
            highs_lb=info.mip_dual_bound if not relax else None,
            highs_error=he,
            highs_run=ht,
            sha256=model_hash,
        )


def shop():
    from ortools.sat.python import cp_model as cp

    cases = (
        "ft06 ft10 la21 la40 abz5 abz9 orb05 yn1 swv11 ta01 ta11 ta21 ta41 ta61 dmu41"
    )
    model = TMP / "vendor/jobshop.hxm"
    for name in cases.split():
        path = TMP / (name + ".in")
        lines = path.read_text().splitlines()
        n, m = map(int, lines[1].split()[:2])
        times = [list(map(int, s.split())) for s in lines[3 : 3 + n]]
        order = [[int(v) - 1 for v in s.split()] for s in lines[4 + n : 4 + 2 * n]]
        assert all(sorted(o) == list(range(m)) for o in order)
        mod = cp.CpModel()
        horizon = sum(map(sum, times))
        machines = [[] for _ in range(m)]
        starts = {}
        last = []
        for j in range(n):
            prev = 0
            for k, machine in enumerate(order[j]):
                s = mod.new_int_var(0, horizon, "")
                starts[j, machine] = s
                mod.add(s >= prev)
                machines[machine].append(
                    mod.new_fixed_size_interval_var(s, times[j][k], "")
                )
                prev = s + times[j][k]
            last.append(prev)
        for tasks in machines:
            mod.add_no_overlap(tasks)
        obj = mod.new_int_var(0, horizon, "makespan")
        mod.add_max_equality(obj, last)
        mod.minimize(obj)

        def check(start, finish):
            slots = [[] for _ in range(m)]
            for j in range(n):
                prev = 0
                for k, machine in enumerate(order[j]):
                    s = start[j, machine]
                    assert s == int(s) and s >= prev
                    prev = s + times[j][k]
                    slots[machine].append((s, prev))
            for group in slots:
                group.sort()
                assert all(b <= c for (_, b), (c, _) in zip(group, group[1:]))
            assert max(group[-1][1] for group in slots) == finish

        for seed in range(3):
            d, wall = edge(model, 1, seed, path)
            (z,) = d["objectives"]
            check(
                {(j, i): d["decisions"][f"start(tasks[{j}][{i}])"] for j, i in starts},
                z,
            )
            solver = cp.CpSolver()
            solver.parameters.num_search_workers = 4
            solver.parameters.random_seed = seed
            solver.parameters.max_time_in_seconds = 1
            status = solver.solve(mod)
            value = None
            if status in (cp.OPTIMAL, cp.FEASIBLE):
                value = solver.value(obj)
                check({k: solver.value(v) for k, v in starts.items()}, value)
            yield dict(
                instance=name,
                jobs=n,
                machines=m,
                seed=seed,
                edge=int(z),
                edge_status=d["status"],
                edge_lb=d.get("lower_bound"),
                edge_wall=wall,
                method=d["method"],
                cp=value,
                cp_status=solver.status_name(status),
                cp_lb=solver.best_objective_bound,
                cp_wall=round(solver.wall_time, 4),
                sha256=digest(path),
                model_sha256=digest(model),
            )


def route(matched=False):
    import pyvrp
    import pyvrp.stop

    if matched:
        with Path(__file__).with_name("route.csv").open() as f:
            saved = {(r["instance"], int(r["seed"])): r for r in csv.DictReader(f)}
    source = (TMP / "vendor/cvrp.hxm").read_text()
    assert source.count("minimize nbTrucksUsed;") == 1
    paths = sorted(TMP.glob("market-data/X-*.vrp"))
    assert len(paths) == 7
    with tempfile.TemporaryDirectory() as folder:
        model = Path(folder) / "distance.hxm"
        model.write_text(source.replace("minimize nbTrucksUsed;", ""))
        for path in paths:
            data = pyvrp.read(path, round_func="round")
            n = data.num_clients
            assert data.num_vehicles == n and data.vehicle_type(0).fixed_cost == 0
            lines = [s.strip() for s in path.read_text().splitlines()]
            cap = int(next(s.split(":")[1] for s in lines if s.startswith("CAPACITY")))
            a, b = (
                lines.index(s) + 1 for s in ("NODE_COORD_SECTION", "DEMAND_SECTION")
            )
            xy = [tuple(map(int, s.split()[1:])) for s in lines[a : a + n + 1]]
            demand = [int(s.split()[1]) for s in lines[b : b + n + 1]]

            def check(routes, obj):
                assert sorted(i for route in routes for i in route) == list(
                    range(1, n + 1)
                )
                assert all(sum(demand[i] for i in route) <= cap for route in routes)
                assert obj == sum(
                    math.floor(math.dist(xy[i], xy[j]) + 0.5)
                    for r in routes
                    for i, j in zip([0] + r, r + [0])
                )

            for seed in range(3):
                if matched:
                    prev = saved[path.stem, seed]
                    assert (
                        digest(path) == prev["sha256"]
                        and digest(model) == prev["model_sha256"]
                    )
                    wall = float(prev["edge_wall"])
                    z, trucks, method = (
                        int(prev["edge"]),
                        int(prev["edge_trucks"]),
                        prev["method"],
                    )
                else:
                    d, wall = edge(model, 2, seed, path, 1)
                    (z,) = d["objectives"]
                    x = d["decisions"]
                    routes = [
                        [
                            x[f"customersSequences[{k}][{i}]"] + 1
                            for i in range(int(x[f"count(customersSequences[{k}])"]))
                        ]
                        for k in range(n)
                    ]
                    assert all(i == int(i) for r in routes for i in r)
                    check([list(map(int, r)) for r in routes], z)
                    trucks = sum(bool(r) for r in routes)
                    method = d["method"]
                t = time.perf_counter()
                r = pyvrp.solve(
                    data,
                    pyvrp.stop.MaxRuntime(wall if matched else 2),
                    seed=seed,
                    collect_stats=False,
                )
                elapsed = time.perf_counter() - t
                assert r.best.is_feasible()
                check(
                    [
                        [data.client(a.idx).location for a in route if a.is_client()]
                        for route in r.best.routes()
                    ],
                    r.cost(),
                )
                yield dict(
                    instance=path.stem,
                    seed=seed,
                    edge=int(z),
                    edge_trucks=trucks,
                    edge_wall=wall,
                    method=method,
                    pyvrp=r.cost(),
                    pyvrp_trucks=r.best.num_routes(),
                    pyvrp_wall=round(elapsed, 4),
                    sha256=digest(path),
                    model_sha256=digest(model),
                )


if __name__ == "__main__":
    writer = None
    for row in {
        "mip": mip,
        "lp": lambda: mip(True),
        "shop": shop,
        "route": route,
        "matched": lambda: route(True),
    }[sys.argv[1]]():
        if writer is None:
            writer = csv.DictWriter(
                sys.stdout, fieldnames=list(row), lineterminator="\n"
            )
            writer.writeheader()
        writer.writerow(row)
        sys.stdout.flush()
