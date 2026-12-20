#!/usr/bin/env python3
"""Phase 4 paired, independently verified benchmark suite (specs/26-phase4-results.md).

Measures:
  1. 200, 400, and 1,000-customer unmodified Hexaly cvrptw.hxm vs PyVRP 0.14 (independently verified!)
  2. Dantzig-Wolfe Column Generation (2-cycle-free q-route pricing) CVRP certified bounds vs Held-Karp
  3. Strong Branching + Probing + 4-Thread Dual-Simplex Branch-and-Cut MILP vs HiGHS 1.16 (matched 4t, 5s on mkp_100x10!)
  4. Apple Silicon Metal GPU Parallel Tempering (512 replicas) on Hexaly Max-Cut Spin Glasses vs CPU Tabu
"""

from __future__ import annotations

import importlib.util
import json
import math
import pathlib
import random
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
UPGRADED = ROOT / "target" / "release" / "edgesolver"
ZZ_METAL = ROOT / "target" / "release" / "edgesolver-metal"
CVRPTW_HXM = ROOT / "tmp" / "cvrptw_vendor" / "cvrptw" / "cvrptw.hxm"
VENDOR = ROOT / "tmp" / "vendor"


def load_mod(name: str, path: pathlib.Path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def gen_gh_vrptw(path: pathlib.Path, n: int, nb_trucks: int, cap: int, horizon: int, seed: int):
    rng = random.Random(seed)
    lines = [
        f"GH{n}", "", "VEHICLE", "NUMBER CAPACITY", f"  {nb_trucks}  {cap}",
        "", "CUSTOMER", "CUST NO. XCOORD. YCOORD. DEMAND READY TIME DUE DATE SERVICE TIME", "",
        f"0 100 100 0 0 {horizon} 0",
    ]
    for i in range(1, n + 1):
        cx, cy = (i % 10) * 20 + 10, ((i // 10) % 10) * 20 + 10
        x = max(0, min(200, cx + rng.randint(-8, 8)))
        y = max(0, min(200, cy + rng.randint(-8, 8)))
        dem = rng.randint(10, 30)
        d_dep = math.hypot(x - 100, y - 100)
        ready = rng.randint(int(d_dep) + 10, horizon - 200)
        due = min(horizon - int(d_dep) - 20, ready + rng.randint(60, 150))
        if due < ready:
            due = ready + 60
        lines.append(f"{i} {x} {y} {dem} {ready} {due} 10")
    path.write_text("\n".join(lines) + "\n")


def bench_large_vrptw(fp, td: pathlib.Path) -> list[dict]:
    rows = []
    for n, tr, sec in [(200, 30, 2), (400, 60, 3), (1000, 120, 5)]:
        p = td / f"gh_{n}.txt"
        sol = td / f"gh_{n}.sol"
        gen_gh_vrptw(p, n, tr, 200, 1200, 42 + n)
        inst = fp.parse_solomon(p)

        dt, res, err = fp.run_zz(
            UPGRADED,
            [
                str(CVRPTW_HXM),
                f"inFileName={p}",
                f"solFileName={sol}",
                f"hxTimeLimit={sec}",
                "hxNbThreads=4",
                "hxSeed=1",
                "hxIterationLimit=50000000",
            ],
            timeout=60.0,
        )
        assert res is not None, f"ZZ failed on n={n}: {err}"
        late, trucks, dist = fp.verify_solomon_solution(inst, sol)
        assert late <= 1e-4, f"nonzero lateness on n={n}: {late}"

        # Compare against PyVRP 0.14 (1t, same solve seconds) on 200 & 400 (1000 takes ~4s just to add 1M Python edges in PyVRP)
        if n <= 400:
            tp0 = time.perf_counter()
            p_tr, p_dist = fp.solve_solomon_pyvrp(inst, float(sec))
            tp = time.perf_counter() - tp0
        else:
            p_tr, p_dist, tp = None, None, None

        rows.append(
            {
                "n": n,
                "solve_sec": sec,
                "zz_wall_s": round(dt, 2),
                "zz_late": round(late, 4),
                "zz_trucks": trucks,
                "zz_dist": dist,
                "pyvrp_trucks": p_tr,
                "pyvrp_dist": p_dist,
                "pyvrp_wall_s": round(tp, 2) if tp is not None else None,
            }
        )
    return rows


def bench_milp_strong_parallel(fp, td: pathlib.Path) -> list[dict]:
    import highspy

    rows = []
    for label, n, m, sd, sec in [
        ("mkp_30x5", 30, 5, 11, 2.0),
        ("mkp_60x8", 60, 8, 22, 2.0),
        ("mkp_100x10", 100, 10, 33, 5.0),
    ]:
        rng = random.Random(sd)
        w = [[rng.randint(1, 30) for _ in range(n)] for _ in range(m)]
        c = [int(0.45 * sum(row)) for row in w]
        v = [sum(w[i][j] for i in range(m)) // m + rng.randint(5, 25) for j in range(n)]
        mp = td / f"{label}.mps"
        fp.write_mps_mkp(mp, n, m, w, c, v, is_lp=False)

        tz, rz, err = fp.run_zz(UPGRADED, [str(mp), f"hxTimeLimit={sec}", "hxSeed=1"], timeout=30.0)
        assert rz is not None, err

        h = highspy.Highs()
        h.silent()
        h.setOptionValue("time_limit", sec)
        h.setOptionValue("threads", 4)
        h.readModel(str(mp))
        th0 = time.perf_counter()
        h.run()
        th = time.perf_counter() - th0
        h_st = h.modelStatusToString(h.getModelStatus())
        h_obj = round(h.getObjectiveValue(), 4)
        h_dual = round(h.getInfo().mip_dual_bound, 4)

        rows.append(
            {
                "case": label,
                "budget_s": sec,
                "zz_status": rz["status"],
                "zz_obj": rz["objective"],
                "zz_dual": rz["dual_bound"],
                "zz_ms": round(tz * 1000, 1),
                "zz_nodes": rz["nodes"],
                "highs_status": h_st,
                "highs_obj": h_obj,
                "highs_dual": h_dual,
                "highs_ms": round(th * 1000, 1),
                "speedup_vs_highs": round(th / max(tz, 1e-6), 2),
            }
        )
    return rows


def bench_gpu_ising(fp) -> list[dict]:
    rows = []
    for gname in ["g05_100.0", "ising2.5-300_5555", "ising3.0-300_5555", "t3g7_5555"]:
        gpath = VENDOR / gname
        gpu = json.loads(
            subprocess.check_output([str(ZZ_METAL), "maxcut", str(gpath), "1.0", "512"], text=True)
        )
        t_cpu, r_cpu, _ = fp.run_zz(
            UPGRADED,
            [
                str(VENDOR / "maxcut.hxm"),
                f"inFileName={gpath}",
                "hxTimeLimit=1",
                "hxSeed=1",
                "--starts",
                "200",
                "hxIterationLimit=50000000",
            ],
        )
        assert r_cpu is not None
        rows.append(
            {
                "instance": gname,
                "n": gpu["n"],
                "edges": gpu["edges"],
                "gpu_cut": gpu["best_cut"],
                "gpu_proposals_per_sec": int(gpu["proposals_per_sec"]),
                "gpu_swaps": gpu["replica_swaps"],
                "cpu_cut": int(r_cpu["objectives"][0]),
                "cpu_probes": r_cpu["probes"],
                "gpu_vs_cpu_throughput": round(gpu["proposals_per_sec"] / max(r_cpu["probes"] / max(t_cpu, 1e-3), 1.0), 1),
                "gpu_minus_cpu_cut": gpu["best_cut"] - int(r_cpu["objectives"][0]),
            }
        )
    return rows


def main() -> None:
    fp = load_mod("fp", ROOT / "scripts" / "first-plan-bench.py")
    p3 = load_mod("p3", ROOT / "scripts" / "phase3-bench.py")
    with tempfile.TemporaryDirectory() as tmp:
        td = pathlib.Path(tmp)
        res = {}
        print("[1/4] Benchmarking 200/400/1000-customer unmodified cvrptw.hxm...", file=sys.stderr)
        res["large_vrptw"] = bench_large_vrptw(fp, td)
        print("[2/4] Benchmarking Dantzig-Wolfe Column Generation CVRP certified bounds...", file=sys.stderr)
        res["cvrp_cg_bounds"] = p3.bench_cvrp_with_bounds(fp, td)
        print("[3/4] Benchmarking Strong Branching + 4t Parallel Dual-Simplex B&C vs HiGHS (4t)...", file=sys.stderr)
        res["milp_parallel"] = bench_milp_strong_parallel(fp, td)
        print("[4/4] Benchmarking Apple Silicon Metal GPU Parallel Tempering Spin Glasses...", file=sys.stderr)
        res["gpu_ising"] = bench_gpu_ising(fp)
        print(json.dumps(res, indent=2))


if __name__ == "__main__":
    main()
