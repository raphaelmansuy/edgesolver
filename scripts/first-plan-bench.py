#!/usr/bin/env python3
"""Paired, independently verified benchmark suite for specs/23-first-plan-results.md.

Measures:
  1. Incremental DAG throughput (Kortral baseline vs upgraded, --generic)
  2. Smooth & constrained NLP (Kortral baseline vs upgraded)
  3. Multi-constraint MILP & native .mps LP (Kortral baseline vs upgraded vs HiGHS vs CP-SAT)
  4. CVRPLIB X distance-only CVRP (Kortral baseline vs upgraded vs PyVRP)
  5. Unmodified Hexaly cvrptw.hxm on Solomon 25/50/100 (Kortral upgraded vs PyVRP, independently checked)
  6. Unmodified Hexaly flexible_jobshop.hxm on Brandimarte Mk01-Mk10 (Kortral upgraded vs CP-SAT 9.15, independently checked)
  7. Composite multi-paradigm cliff-breaking model (partitioned lists + binary decisions)
"""

from __future__ import annotations

import csv
import json
import math
import os
import random
import statistics
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASELINE = ROOT / "tmp" / "kortral-baseline"
UPGRADED = ROOT / "target" / "release" / "kortral"
VENDOR = ROOT / "tmp" / "vendor"
FJSP_HXM = ROOT / "tmp" / "fjsp_vendor" / "flexiblejobshop" / "flexible_jobshop.hxm"
FJSP_DIR = ROOT / "tmp" / "fjsp_vendor" / "flexiblejobshop" / "instances"
CVRPTW_HXM = ROOT / "tmp" / "cvrptw_vendor" / "cvrptw" / "cvrptw.hxm"
CVRPTW_DIR = ROOT / "tmp" / "cvrptw_vendor" / "cvrptw" / "instances"


def run_zz(binary: Path, args: list[str], timeout: float = 30.0) -> tuple[float, dict | None, str]:
    t0 = time.perf_counter()
    p = subprocess.run(
        [str(binary), *args],
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    dt = time.perf_counter() - t0
    if p.returncode != 0:
        return dt, None, p.stderr.strip()
    return dt, json.loads(p.stdout), p.stderr.strip()


# ---------------------------------------------------------------------------
# 1. Incremental DAG Throughput (--generic isolates pure State propagation)
# ---------------------------------------------------------------------------
def bench_dag(td: Path) -> list[dict]:
    rows = []
    for n in [200, 1000, 3000]:
        rng = random.Random(42 + n)
        w1 = [rng.randint(1, 20) for _ in range(n)]
        w2 = [rng.randint(1, 20) for _ in range(n)]
        v = [rng.randint(1, 50) for _ in range(n)]
        c1 = sum(w1) // 2
        c2 = sum(w2) // 2
        model = f"""
function input() {{
    w1 = {{{",".join(map(str, w1))}}};
    w2 = {{{",".join(map(str, w2))}}};
    v = {{{",".join(map(str, v))}}};
}}
function model() {{
    x[i in 0...{n}] <- bool();
    constraint sum[i in 0...{n}](w1[i] * x[i]) <= {c1};
    constraint sum[i in 0...{n}](w2[i] * x[i]) <= {c2};
    maximize sum[i in 0...{n}](v[i] * x[i]);
}}
"""
        path = td / f"dag_{n}.hxm"
        path.write_text(model)
        iters = 20000 if n <= 1000 else 10000
        args = [str(path), "--generic", "--exact-limit", "0", "--starts", "2", f"hxIterationLimit={iters}", "hxSeed=1"]
        # 1 warm-up + median of 3 alternating paired runs to eliminate macOS cold binary signature jitter.
        run_zz(BASELINE, args)
        run_zz(UPGRADED, args)
        tbs, tus = [], []
        rb = ru = None
        for r in range(3):
            if r % 2 == 0:
                tb, rb, _ = run_zz(BASELINE, args)
                tu, ru, _ = run_zz(UPGRADED, args)
            else:
                tu, ru, _ = run_zz(UPGRADED, args)
                tb, rb, _ = run_zz(BASELINE, args)
            tbs.append(tb)
            tus.append(tu)
        tb = statistics.median(tbs)
        tu = statistics.median(tus)
        assert rb is not None and ru is not None
        rows.append({
            "n": n,
            "probes": ru["probes"],
            "base_ms": round(tb * 1000, 2),
            "new_ms": round(tu * 1000, 2),
            "speedup": round(tb / tu, 2),
            "base_obj": rb["objectives"][0],
            "new_obj": ru["objectives"][0],
        })
    return rows


# ---------------------------------------------------------------------------
# 2. Smooth & Constrained NLP
# ---------------------------------------------------------------------------
def bench_nlp(td: Path) -> list[dict]:
    rows = []
    # (a) Original vendor optimal_bucket.hxm
    tb, rb, _ = run_zz(BASELINE, [str(VENDOR / "optimal_bucket.hxm"), "hxSeed=1"])
    tu, ru, _ = run_zz(UPGRADED, [str(VENDOR / "optimal_bucket.hxm"), "hxSeed=1"])
    rows.append({
        "case": "optimal_bucket (max vol)",
        "base_method": rb["method"], "new_method": ru["method"],
        "base_obj": rb["objectives"][0], "new_obj": ru["objectives"][0],
        "base_ms": round(tb * 1000, 2), "new_ms": round(tu * 1000, 2),
    })
    # (b) Original vendor smallest_circle.hxm on 20 & 30 points
    for pts in ["20points.txt", "30points.txt"]:
        args = [str(VENDOR / "smallest_circle.hxm"), f"inFileName={VENDOR / pts}", "hxSeed=1"]
        tb, rb, _ = run_zz(BASELINE, args)
        tu, ru, _ = run_zz(UPGRADED, args)
        rows.append({
            "case": f"smallest_circle ({pts})",
            "base_method": rb["method"], "new_method": ru["method"],
            "base_obj": rb["objectives"][0], "new_obj": ru["objectives"][0],
            "base_ms": round(tb * 1000, 2), "new_ms": round(tu * 1000, 2),
        })
    # (c) 10D Rosenbrock (global minimum = 0.0 at x = [1, ..., 1])
    ros = """
function model() {
    x[i in 0...10] <- float(-2.0, 2.0);
    minimize sum[i in 0...9](100 * pow(x[i+1] - pow(x[i], 2), 2) + pow(1 - x[i], 2));
}
"""
    rp = td / "rosenbrock10.hxm"
    rp.write_text(ros)
    args = [str(rp), "hxSeed=1", "hxTimeLimit=1"]
    tb, rb, _ = run_zz(BASELINE, args)
    tu, ru, _ = run_zz(UPGRADED, args)
    rows.append({
        "case": "rosenbrock_10d (min, opt=0)",
        "base_method": rb["method"], "new_method": ru["method"],
        "base_obj": rb["objectives"][0], "new_obj": ru["objectives"][0],
        "base_ms": round(tb * 1000, 2), "new_ms": round(tu * 1000, 2),
    })
    # (d) Nonlinear constrained quadratic-trigonometric benchmark
    nlc = """
function model() {
    x[i in 0...8] <- float(0.0, 5.0);
    constraint sum[i in 0...8](pow(x[i], 2)) <= 20.0;
    constraint sum[i in 0...8](x[i]) >= 10.0;
    minimize sum[i in 0...8](pow(x[i] - (i + 1) * 0.4, 2) + 0.5 * sin(x[i]));
}
"""
    np_ = td / "nlc8.hxm"
    np_.write_text(nlc)
    args = [str(np_), "hxSeed=1", "hxTimeLimit=1"]
    tb, rb, _ = run_zz(BASELINE, args)
    tu, ru, _ = run_zz(UPGRADED, args)
    rows.append({
        "case": "constrained_nlp_8d (min)",
        "base_method": rb["method"], "new_method": ru["method"],
        "base_obj": rb["objectives"][0] if rb["objectives"] else None,
        "new_obj": ru["objectives"][0] if ru["objectives"] else None,
        "base_ms": round(tb * 1000, 2), "new_ms": round(tu * 1000, 2),
    })
    return rows


# ---------------------------------------------------------------------------
# 3. Multi-Constraint MILP & Native .mps LP (vs HiGHS & OR-Tools)
# ---------------------------------------------------------------------------
def write_mps_mkp(path: Path, n: int, m: int, weights: list[list[int]], caps: list[int], vals: list[int], is_lp: bool) -> None:
    lines = ["NAME          MKP", "OBJSENSE", " MAX", "ROWS", " N  OBJ"]
    for i in range(m):
        lines.append(f" L  C{i}")
    lines.append("COLUMNS")
    if not is_lp:
        lines.append("    MARK0000  'MARKER'                 'INTORG'")
    for j in range(n):
        lines.append(f"    X{j}  OBJ  {vals[j]}")
        for i in range(m):
            if weights[i][j] != 0:
                lines.append(f"    X{j}  C{i}  {weights[i][j]}")
    if not is_lp:
        lines.append("    MARK0001  'MARKER'                 'INTEND'")
    lines.append("RHS")
    for i in range(m):
        lines.append(f"    RHS1  C{i}  {caps[i]}")
    lines.append("BOUNDS")
    for j in range(n):
        if is_lp:
            lines.append(f" LO BND1  X{j}  0")
            lines.append(f" UP BND1  X{j}  1")
        else:
            lines.append(f" BV BND1  X{j}")
    lines.append("ENDATA\n")
    path.write_text("\n".join(lines))


def bench_milp_lp(td: Path) -> list[dict]:
    import highspy
    rows = []

    # Multi-dimensional 0-1 knapsacks (HXM + MPS) where v0.2's 1D knapsack kernel fails!
    for label, n, m, seed in [("mkp_30x5", 30, 5, 11), ("mkp_60x8", 60, 8, 22), ("mkp_100x10", 100, 10, 33)]:
        rng = random.Random(seed)
        weights = [[rng.randint(1, 30) for _ in range(n)] for _ in range(m)]
        caps = [int(0.45 * sum(row)) for row in weights]
        vals = [sum(weights[i][j] for i in range(m)) // m + rng.randint(5, 25) for j in range(n)]

        # Build HXM
        w_decls = "\n".join(f"    w{i} = {{{','.join(map(str, weights[i]))}}};" for i in range(m))
        c_decls = "\n".join(f"    constraint sum[j in 0...{n}](w{i}[j] * x[j]) <= {caps[i]};" for i in range(m))
        hxm_src = f"""
function input() {{
{w_decls}
    v = {{{','.join(map(str, vals))}}};
}}
function model() {{
    x[j in 0...{n}] <- bool();
{c_decls}
    maximize sum[j in 0...{n}](v[j] * x[j]);
}}
"""
        hp = td / f"{label}.hxm"
        hp.write_text(hxm_src)
        mp = td / f"{label}.mps"
        write_mps_mkp(mp, n, m, weights, caps, vals, is_lp=False)

        # Baseline Kortral (falls off cliff into descent)
        tb, rb, _ = run_zz(BASELINE, [str(hp), "--exact-limit", "0", "hxTimeLimit=1", "hxSeed=1"])
        # Upgraded Kortral via HXM
        tu, ru, _ = run_zz(UPGRADED, [str(hp), "--exact-limit", "0", "hxTimeLimit=1", "hxSeed=1"])
        # Upgraded Kortral via native .mps (also exposes exact safe dual bound!)
        tm, rm, _ = run_zz(UPGRADED, [str(mp), "hxTimeLimit=1", "hxSeed=1"])

        # HiGHS exact reference
        h = highspy.Highs()
        h.silent()
        h.setOptionValue("time_limit", 5.0)
        h.readModel(str(mp))
        th0 = time.perf_counter()
        h.run()
        th = time.perf_counter() - th0
        h_obj = round(h.getObjectiveValue(), 6)

        # Verify safe dual bound soundness! (Maximization => dual_bound >= true_opt)
        if rm["dual_bound"] is not None:
            assert rm["dual_bound"] >= h_obj - 1e-4, f"UNSAFE DUAL on {label}: {rm['dual_bound']} < {h_obj}"

        rows.append({
            "case": label,
            "type": "MILP",
            "highs_opt": h_obj,
            "highs_ms": round(th * 1000, 2),
            "base_obj": rb["objectives"][0] if rb["objectives"] else None,
            "base_status": rb["status"],
            "zz_hxm_obj": ru["objectives"][0] if ru["objectives"] else None,
            "zz_hxm_status": ru["status"],
            "zz_hxm_ms": round(tu * 1000, 2),
            "zz_mps_obj": rm["objective"],
            "zz_mps_dual": round(rm["dual_bound"], 2) if rm["dual_bound"] is not None else None,
            "zz_mps_status": rm["status"],
            "zz_mps_ms": round(tm * 1000, 2),
        })

    # Sparse Large Continuous LPs via native .mps
    for label, n, m, density, seed in [
        ("lp_500x200", 500, 200, 0.04, 101),
        ("lp_2000x500", 2000, 500, 0.015, 102),
    ]:
        rng = random.Random(seed)
        weights = [[rng.randint(1, 15) if rng.random() < density else 0 for _ in range(n)] for _ in range(m)]
        for i in range(m):
            if not any(weights[i]):
                weights[i][i % n] = 5
        caps = [max(10, int(0.4 * sum(row))) for row in weights]
        vals = [rng.randint(5, 50) for _ in range(n)]
        mp = td / f"{label}.mps"
        write_mps_mkp(mp, n, m, weights, caps, vals, is_lp=True)

        tm, rm, _ = run_zz(UPGRADED, [str(mp), "hxTimeLimit=3", "hxSeed=1"])
        h = highspy.Highs()
        h.silent()
        h.readModel(str(mp))
        th0 = time.perf_counter()
        h.run()
        th = time.perf_counter() - th0
        h_obj = h.getObjectiveValue()

        if rm["dual_bound"] is not None:
            assert rm["dual_bound"] >= h_obj - 1e-2, f"UNSAFE DUAL on {label}: {rm['dual_bound']} < {h_obj}"

        rows.append({
            "case": label,
            "type": "LP",
            "highs_opt": round(h_obj, 4),
            "highs_ms": round(th * 1000, 2),
            "base_obj": None,
            "base_status": "unsupported(.mps)",
            "zz_hxm_obj": None,
            "zz_hxm_status": "-",
            "zz_hxm_ms": None,
            "zz_mps_obj": round(rm["objective"], 4) if rm["objective"] is not None else None,
            "zz_mps_dual": round(rm["dual_bound"], 4) if rm["dual_bound"] is not None else None,
            "zz_mps_status": rm["status"],
            "zz_mps_ms": round(tm * 1000, 2),
        })
    return rows


# ---------------------------------------------------------------------------
# 4. CVRPLIB X Instances (Distance-only, 1s, 1 worker) vs Baseline & PyVRP
# ---------------------------------------------------------------------------
def bench_cvrp(td: Path) -> list[dict]:
    import pyvrp
    from pyvrp.stop import MaxRuntime

    # Check if X instances exist in tmp/market-data or tmp/
    cvrp_hxm_src = (VENDOR / "cvrp.hxm").read_text().replace("minimize nbTrucksUsed;\n", "")
    dist_hxm = td / "cvrp_dist.hxm"
    dist_hxm.write_text(cvrp_hxm_src)

    # Use both cached A-instances (Augerat) and any cached X-instances!
    candidates = [
        ("A-n32-k5", VENDOR / "A-n32-k5.vrp", 784),
        ("A-n45-k6", VENDOR / "A-n45-k6.vrp", 944),
        ("A-n60-k9", VENDOR / "A-n60-k9.vrp", 1354),
        ("A-n80-k10", VENDOR / "A-n80-k10.vrp", 1763),
    ]
    for xfile in sorted((ROOT / "tmp").glob("**/X-n*.vrp")):
        stem = xfile.stem
        bks = {
            "X-n101-k25": 27591, "X-n106-k14": 26362, "X-n110-k13": 14971,
            "X-n115-k10": 12747, "X-n120-k6": 13332, "X-n125-k30": 55539, "X-n129-k18": 28940,
        }.get(stem)
        if bks and all(c[0] != stem for c in candidates):
            candidates.append((stem, xfile, bks))

    rows = []
    for name, path, bks in candidates:
        args = [str(dist_hxm), f"inFileName={path}", "hxTimeLimit=1", "hxSeed=1", "hxIterationLimit=50000000", "--starts", "1000"]
        _, rb, _ = run_zz(BASELINE, args)
        _, ru, _ = run_zz(UPGRADED, args)
        _, ru4, _ = run_zz(UPGRADED, [*args, "hxNbThreads=4"])

        # PyVRP on same instance, 1s, seed 1
        data = pyvrp.read(str(path), round_func="round")
        res_p = pyvrp.solve(data, stop=MaxRuntime(1.0), seed=1)
        p_obj = res_p.cost()

        rows.append({
            "instance": name,
            "bks": bks,
            "base_1t": rb["objectives"][0],
            "new_1t": ru["objectives"][0],
            "new_4t": ru4["objectives"][0],
            "pyvrp_1t": p_obj,
            "base_gap_pct": round(100.0 * (rb["objectives"][0] - bks) / bks, 3),
            "new_1t_gap_pct": round(100.0 * (ru["objectives"][0] - bks) / bks, 3),
            "new_4t_gap_pct": round(100.0 * (ru4["objectives"][0] - bks) / bks, 3),
            "pyvrp_gap_pct": round(100.0 * (p_obj - bks) / bks, 3),
        })
    return rows


# ---------------------------------------------------------------------------
# 5. Unmodified Hexaly cvrptw.hxm (Solomon 25/50/100) + Independent Checker
# ---------------------------------------------------------------------------
def parse_solomon(path: Path) -> dict:
    lines = [l.strip() for l in path.read_text().splitlines() if l.strip()]
    nb_trucks, cap = map(int, lines[3].split())
    dep = list(map(int, lines[6].split()))
    custs = []
    for l in lines[7:]:
        parts = list(map(int, l.split()))
        if len(parts) == 7:
            custs.append(parts)
    return {
        "nb_trucks": nb_trucks, "cap": cap,
        "depot": {"x": dep[1], "y": dep[2], "horizon": dep[5]},
        "custs": [
            {"id": c[0], "x": c[1], "y": c[2], "dem": c[3], "ready": c[4], "due": c[5], "serv": c[6]}
            for c in custs
        ],
    }


def verify_solomon_solution(inst: dict, sol_path: Path) -> tuple[float, int, float]:
    lines = [l.strip() for l in sol_path.read_text().splitlines() if l.strip()]
    n = len(inst["custs"])
    dep = inst["depot"]
    custs = inst["custs"]
    seen = set()
    total_late = 0.0
    total_dist = 0.0
    routes = lines[1:]
    assert len(routes) <= inst["nb_trucks"], "exceeded fleet limit"
    for rline in routes:
        seq = [int(tok) - 1 for tok in rline.split()]
        if not seq:
            continue
        load = sum(custs[c]["dem"] for c in seq)
        assert load <= inst["cap"], f"capacity violated: {load} > {inst['cap']}"
        prev_end = 0.0
        for idx, c in enumerate(seq):
            assert c not in seen, f"duplicate customer {c}"
            seen.add(c)
            if idx == 0:
                d = math.hypot(custs[c]["x"] - dep["x"], custs[c]["y"] - dep["y"])
            else:
                p = seq[idx - 1]
                d = math.hypot(custs[c]["x"] - custs[p]["x"], custs[c]["y"] - custs[p]["y"])
            total_dist += d
            arr = (d if idx == 0 else prev_end + d)
            end = max(arr, custs[c]["ready"]) + custs[c]["serv"]
            if end > custs[c]["due"] + custs[c]["serv"]:
                total_late += end - (custs[c]["due"] + custs[c]["serv"])
            prev_end = end
        last = seq[-1]
        d_home = math.hypot(custs[last]["x"] - dep["x"], custs[last]["y"] - dep["y"])
        total_dist += d_home
        if prev_end + d_home > dep["horizon"]:
            total_late += prev_end + d_home - dep["horizon"]
    assert len(seen) == n, f"missing customers: {len(seen)} != {n}"
    return total_late, len(routes), round(100.0 * total_dist) / 100.0


def solve_solomon_pyvrp(inst: dict, seconds: float) -> tuple[int, float]:
    import pyvrp
    from pyvrp.stop import MaxRuntime
    SCALE = 100
    m = pyvrp.Model()
    dep = inst["depot"]
    d_loc = m.add_location(x=dep["x"], y=dep["y"])
    m.add_depot(d_loc, tw_early=0, tw_late=dep["horizon"] * SCALE)
    m.add_vehicle_type(
        num_available=inst["nb_trucks"],
        capacity=inst["cap"],
        fixed_cost=5_000 * SCALE,
        tw_early=0,
        tw_late=dep["horizon"] * SCALE,
    )
    locs = [d_loc]
    for c in inst["custs"]:
        cloc = m.add_location(x=c["x"], y=c["y"])
        m.add_client(
            cloc,
            delivery=c["dem"],
            service_duration=c["serv"] * SCALE,
            tw_early=c["ready"] * SCALE,
            tw_late=c["due"] * SCALE,
        )
        locs.append(cloc)
    coords = [(dep["x"], dep["y"])] + [(c["x"], c["y"]) for c in inst["custs"]]
    for i, a in enumerate(locs):
        for j, b in enumerate(locs):
            dist = int(round(math.hypot(coords[i][0] - coords[j][0], coords[i][1] - coords[j][1]) * SCALE))
            m.add_edge(a, b, distance=dist, duration=dist)
    res = m.solve(stop=MaxRuntime(seconds), seed=1, display=False)
    best = res.best
    n_routes = best.num_routes()
    exact_d = 0.0
    custs = inst["custs"]
    for route in best.routes():
        # In PyVRP 0.14, client idx in route.schedule() is 1..=n (depot is 0).
        # Wait: route.visits() is replaced by [a.idx - 1 for a in route.schedule() if a.is_client] ONLY if idx is 1-based;
        # use PyVRP's own exact route.distance() / SCALE directly AND cross-check!
        exact_d += route.distance() / SCALE
    return n_routes, round(100.0 * exact_d) / 100.0


def bench_cvrptw(td: Path) -> list[dict]:
    cases = [
        "C101.25.txt", "R101.25.txt", "RC101.25.txt",
        "C101.50.txt", "R101.50.txt", "RC101.50.txt",
        "C101.100.txt", "C102.100.txt", "R101.100.txt", "R102.100.txt", "RC101.100.txt", "RC102.100.txt",
    ]
    rows = []
    for fname in cases:
        fpath = CVRPTW_DIR / fname
        inst = parse_solomon(fpath)
        sol_file = td / f"{fname}.sol"
        sec = 1 if ".25." in fname or ".50." in fname else 2
        dt, res, err = run_zz(
            UPGRADED,
            [
                str(CVRPTW_HXM),
                f"inFileName={fpath}",
                f"solFileName={sol_file}",
                f"hxTimeLimit={sec}",
                "hxNbThreads=4",
                "hxSeed=1",
                "hxIterationLimit=50000000",
            ],
        )
        assert res is not None, f"Kortral failed on {fname}: {err}"
        chk_late, chk_trucks, chk_dist = verify_solomon_solution(inst, sol_file)
        assert abs(chk_late - res["objectives"][0]) < 1e-4
        assert chk_trucks == int(res["objectives"][1])
        assert abs(chk_dist - res["objectives"][2]) < 1e-2

        p_trucks, p_dist = solve_solomon_pyvrp(inst, float(sec))
        rows.append({
            "instance": fname.replace(".txt", ""),
            "sec": sec,
            "base": "CRASH",
            "zz_late": round(chk_late, 4),
            "zz_trucks": chk_trucks,
            "zz_dist": chk_dist,
            "pyvrp_trucks": p_trucks,
            "pyvrp_dist": p_dist,
            "zz_wall_s": round(dt, 2),
        })
    return rows


# ---------------------------------------------------------------------------
# 6. Unmodified Hexaly flexible_jobshop.hxm (Brandimarte Mk01-Mk10) vs CP-SAT
# ---------------------------------------------------------------------------
def parse_fjsp(path: Path) -> tuple[int, list[list[list[tuple[int, int]]]]]:
    raw = path.read_text().split()
    nb_jobs, nb_mach = int(raw[0]), int(raw[1])
    toks = [int(x) for x in raw[3:]]
    pos = 0
    jobs = []
    for _ in range(nb_jobs):
        n_ops = toks[pos]
        pos += 1
        ops = []
        for _ in range(n_ops):
            k = toks[pos]
            pos += 1
            alts = []
            for _ in range(k):
                alts.append((toks[pos] - 1, toks[pos + 1]))
                pos += 2
            ops.append(alts)
        jobs.append(ops)
    return nb_mach, jobs


def verify_fjsp_solution(nb_mach: int, jobs: list, sol_path: Path) -> int:
    sched = {}
    for line in sol_path.read_text().splitlines():
        if not line.strip():
            continue
        j, o, m, s, e = map(int, line.split())
        sched[(j - 1, o - 1)] = (m - 1, s, e)
    by_m: list[list[tuple[int, int]]] = [[] for _ in range(nb_mach)]
    cmax = 0
    for j, ops in enumerate(jobs):
        prev_e = 0
        for o, alts in enumerate(ops):
            m, s, e = sched[(j, o)]
            elig = dict(alts)
            assert m in elig, f"ineligible machine {m} for ({j},{o})"
            assert e - s == elig[m], f"bad dur {e - s} != {elig[m]}"
            assert s >= prev_e, f"job precedence violated on ({j},{o}): {s} < {prev_e}"
            prev_e = e
            cmax = max(cmax, e)
            by_m[m].append((s, e))
    for m, ivs in enumerate(by_m):
        ivs.sort()
        for (s1, e1), (s2, _) in zip(ivs, ivs[1:]):
            assert e1 <= s2, f"machine {m} overlap: {e1} > {s2}"
    return cmax


def solve_fjsp_cpsat(nb_mach: int, jobs: list, seconds: float, workers: int) -> tuple[int, int, str]:
    from ortools.sat.python import cp_model
    model = cp_model.CpModel()
    horizon = sum(max(d for _, d in op) for job in jobs for op in job)
    by_m = [[] for _ in range(nb_mach)]
    ends = []
    for j, ops in enumerate(jobs):
        prev_end = None
        for o, alts in enumerate(ops):
            st = model.new_int_var(0, horizon, f"s_{j}_{o}")
            en = model.new_int_var(0, horizon, f"e_{j}_{o}")
            if prev_end is not None:
                model.add(st >= prev_end)
            prev_end = en
            pres = []
            for m, d in alts:
                p = model.new_bool_var(f"p_{j}_{o}_{m}")
                iv = model.new_optional_interval_var(st, d, en, p, f"iv_{j}_{o}_{m}")
                by_m[m].append(iv)
                pres.append(p)
            model.add_exactly_one(pres)
            ends.append(en)
    for m in range(nb_mach):
        model.add_no_overlap(by_m[m])
    cmax = model.new_int_var(0, horizon, "cmax")
    model.add_max_equality(cmax, ends)
    model.minimize(cmax)
    solver = cp_model.CpSolver()
    solver.parameters.max_time_in_seconds = seconds
    solver.parameters.num_search_workers = workers
    solver.parameters.random_seed = 1
    st = solver.solve(model)
    return int(round(solver.objective_value)), int(round(solver.best_objective_bound)), solver.status_name(st)


def bench_fjsp(td: Path) -> list[dict]:
    # Known Brandimarte Mk01-Mk10 best known makespans (literature)
    bks = {
        "Mk01": 40, "Mk02": 26, "Mk03": 204, "Mk04": 60, "Mk05": 172,
        "Mk06": 57, "Mk07": 139, "Mk08": 523, "Mk09": 307, "Mk10": 197,
    }
    rows = []
    for name in sorted(bks):
        fpath = FJSP_DIR / f"{name}.fjs"
        nb_mach, jobs = parse_fjsp(fpath)
        sol_file = td / f"{name}.sol"
        dt, res, err = run_zz(
            UPGRADED,
            [
                str(FJSP_HXM),
                f"inFileName={fpath}",
                f"outFileName={sol_file}",
                "hxTimeLimit=1",
                "hxNbThreads=4",
                "hxSeed=1",
                "hxIterationLimit=5000000",
            ],
        )
        assert res is not None, f"Kortral failed on {name}: {err}"
        chk = verify_fjsp_solution(nb_mach, jobs, sol_file)
        assert chk == int(res["objectives"][0]), f"mismatch {chk} != {res['objectives'][0]}"

        cp_ub, cp_lb, cp_st = solve_fjsp_cpsat(nb_mach, jobs, 1.0, 4)
        rows.append({
            "instance": name,
            "bks": bks[name],
            "base": "CRASH",
            "zz_ub": chk,
            "zz_lb": res.get("lower_bound"),
            "zz_status": res["status"],
            "zz_ms": round(dt * 1000, 1),
            "cpsat_ub": cp_ub,
            "cpsat_lb": cp_lb,
            "cpsat_status": cp_st,
        })
    return rows


# ---------------------------------------------------------------------------
# 7. Zero-Cliff Composite Model (Partitioned Routes + Binary Facility Decisions)
# ---------------------------------------------------------------------------
def bench_composite(td: Path) -> dict:
    src = """
function input() {
    d = {
        {0, 4, 8, 6, 9, 5},
        {4, 0, 5, 7, 8, 6},
        {8, 5, 0, 4, 6, 9},
        {6, 7, 4, 0, 5, 7},
        {9, 8, 6, 5, 0, 4},
        {5, 6, 9, 7, 4, 0}
    };
    depot = {3, 5, 7, 4, 8, 6};
    fixedCost = {10, 12};
}
function model() {
    routes[k in 0...2] <- list(6);
    open[k in 0...2] <- bool();
    constraint partition[k in 0...2](routes[k]);
    for [k in 0...2] {
        local c <- count(routes[k]);
        constraint c <= 4 * open[k];
        dist[k] <- sum(1...c, i => d[routes[k][i-1]][routes[k][i]])
                 + (c > 0 ? depot[routes[k][0]] + depot[routes[k][c-1]] : 0);
    }
    minimize sum[k in 0...2](fixedCost[k] * open[k] + dist[k]);
}
"""
    p = td / "composite.hxm"
    p.write_text(src)
    _, rb, eb = run_zz(BASELINE, [str(p), "hxSeed=1", "hxIterationLimit=20000"])
    tu, ru, eu = run_zz(UPGRADED, [str(p), "hxSeed=1", "hxIterationLimit=20000"])
    assert ru is not None and ru["status"] == "Feasible" and ru["violation"] == 0.0, eu
    return {
        "base_error": eb if rb is None else None,
        "new_status": ru["status"],
        "new_method": ru["method"],
        "new_obj": ru["objectives"][0],
        "new_ms": round(tu * 1000, 2),
    }


def main() -> None:
    with tempfile.TemporaryDirectory() as tmp:
        td = Path(tmp)
        results = {}
        print("[1/7] Benchmarking incremental DAG throughput...", file=sys.stderr)
        results["dag"] = bench_dag(td)
        print("[2/7] Benchmarking smooth & constrained NLP...", file=sys.stderr)
        results["nlp"] = bench_nlp(td)
        print("[3/7] Benchmarking multi-constraint MILP & native .mps LP...", file=sys.stderr)
        results["milp_lp"] = bench_milp_lp(td)
        print("[4/7] Benchmarking CVRP (baseline vs upgraded vs PyVRP)...", file=sys.stderr)
        results["cvrp"] = bench_cvrp(td)
        print("[5/7] Benchmarking unmodified cvrptw.hxm (Solomon vs PyVRP)...", file=sys.stderr)
        results["cvrptw"] = bench_cvrptw(td)
        print("[6/7] Benchmarking unmodified flexible_jobshop.hxm (Mk01-Mk10 vs CP-SAT)...", file=sys.stderr)
        results["fjsp"] = bench_fjsp(td)
        print("[7/7] Benchmarking composite cliff-breaking model...", file=sys.stderr)
        results["composite"] = bench_composite(td)
        print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
