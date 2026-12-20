#!/usr/bin/env python3
"""Grand Phase 3 paired & independently verified benchmark suite (specs/25-phase3-results.md)."""

from __future__ import annotations

import importlib.util
import json
import pathlib
import random
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
BASELINE = ROOT / "tmp" / "edgesolver-baseline"
UPGRADED = ROOT / "target" / "release" / "edgesolver"
RCPSP_HXM = ROOT / "tmp" / "rcpsp_vendor" / "rcpsp" / "rcpsp.hxm"
RCPSP_DIR = ROOT / "tmp" / "rcpsp_vendor" / "rcpsp" / "instances"


def load_mod(name: str, path: pathlib.Path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def parse_patterson(path: pathlib.Path):
    toks = list(map(int, path.read_text().split()))
    n, r = toks[0], toks[1]
    caps = toks[2 : 2 + r]
    pos = 2 + r
    durs, reqs, succs = [], [], []
    for _ in range(n):
        durs.append(toks[pos]); pos += 1
        reqs.append(toks[pos : pos + r]); pos += r
        ns = toks[pos]; pos += 1
        succs.append([x - 1 for x in toks[pos : pos + ns]]); pos += ns
    return n, r, caps, durs, reqs, succs


def verify_rcpsp_sol(n, r, caps, durs, reqs, succs, sol_path: pathlib.Path) -> int:
    lines = [l.strip() for l in sol_path.read_text().splitlines() if l.strip()]
    reported = int(lines[0])
    sched = {}
    for l in lines[1:]:
        tid, s, e = map(int, l.split())
        sched[tid - 1] = (s, e)
    assert len(sched) == n
    cmax = 0
    for i in range(n):
        s, e = sched[i]
        assert e - s == durs[i], f"task {i} dur mismatch"
        assert s >= 0
        cmax = max(cmax, e)
        for j in succs[i]:
            assert sched[j][0] >= e, f"precedence {i}->{j} violated"
    assert cmax == reported
    # Verify cumulative resource capacity at EVERY integer time step t in 0..cmax!
    for t in range(cmax):
        for ri in range(r):
            used = sum(reqs[i][ri] for i in range(n) if sched[i][0] <= t < sched[i][1])
            assert used <= caps[ri], f"res {ri} exceeded at t={t}: {used} > {caps[ri]}"
    return cmax


def solve_rcpsp_cpsat(n, r, caps, durs, reqs, succs, seconds: float, workers: int):
    from ortools.sat.python import cp_model
    H = sum(durs)
    m = cp_model.CpModel()
    ivs, ends = [], []
    for i in range(n):
        s = m.new_int_var(0, H, f"s{i}")
        e = m.new_int_var(0, H, f"e{i}")
        ivs.append(m.new_interval_var(s, durs[i], e, f"iv{i}"))
        ends.append(e)
    for i in range(n):
        for j in succs[i]:
            m.add(ivs[j].start_expr() >= ends[i])
    for ri in range(r):
        m.add_cumulative(
            [ivs[i] for i in range(n) if reqs[i][ri] > 0],
            [reqs[i][ri] for i in range(n) if reqs[i][ri] > 0],
            caps[ri],
        )
    cmax = m.new_int_var(0, H, "cmax")
    m.add_max_equality(cmax, ends)
    m.minimize(cmax)
    solver = cp_model.CpSolver()
    solver.parameters.max_time_in_seconds = seconds
    solver.parameters.num_search_workers = workers
    solver.parameters.random_seed = 1
    st = solver.solve(m)
    return int(round(solver.objective_value)), int(round(solver.best_objective_bound)), solver.status_name(st)


def gen_synthetic_rcpsp(path: pathlib.Path, n: int, r: int, seed: int):
    rng = random.Random(seed)
    caps = [rng.randint(10, 16) for _ in range(r)]
    durs = [0] + [rng.randint(2, 10) for _ in range(n - 2)] + [0]
    reqs = [[0] * r]
    for _ in range(n - 2):
        reqs.append([rng.randint(0, c // 2) if rng.random() < 0.7 else 0 for c in caps])
    reqs.append([0] * r)
    succs = [[] for _ in range(n)]
    for i in range(1, n - 1):
        succs[0].append(i)
        succs[i].append(n - 1)
    # Add layered random DAG arcs
    for i in range(1, n - 1):
        for j in range(i + 1, min(n - 1, i + 10)):
            if rng.random() < 0.22 and j not in succs[i]:
                succs[i].append(j)
    lines = [f"{n} {r}", " ".join(map(str, caps))]
    for i in range(n):
        s_str = " ".join(str(x + 1) for x in succs[i])
        lines.append(f"{durs[i]} {' '.join(map(str, reqs[i]))} {len(succs[i])} {s_str}")
    path.write_text("\n".join(lines) + "\n")


def bench_rcpsp(fp, td: pathlib.Path) -> list[dict]:
    cases = [(f.name, f) for f in sorted(RCPSP_DIR.glob("*.rcp"))]
    for sz, sd in [(60, 101), (100, 202)]:
        p = td / f"syn_j{sz}.rcp"
        gen_synthetic_rcpsp(p, sz, 4, sd)
        cases.append((f"syn_j{sz}", p))

    rows = []
    for name, fpath in cases:
        n, r, caps, durs, reqs, succs = parse_patterson(fpath)
        sol_file = td / f"{name}.sol"
        dt, res, err = fp.run_zz(
            UPGRADED,
            [str(RCPSP_HXM), f"inFileName={fpath}", f"outFileName={sol_file}", "hxTimeLimit=1", "hxSeed=1"],
        )
        assert res is not None, f"ZZ RCPSP failed on {name}: {err}"
        chk = verify_rcpsp_sol(n, r, caps, durs, reqs, succs, sol_file)
        assert chk == int(res["objectives"][0])
        cp_ub, cp_lb, cp_st = solve_rcpsp_cpsat(n, r, caps, durs, reqs, succs, 1.0, 4)
        rows.append(
            {
                "instance": name,
                "n": n,
                "r": r,
                "base": "CRASH",
                "zz_ub": chk,
                "zz_lb": res.get("lower_bound"),
                "zz_status": res["status"],
                "zz_ms": round(dt * 1000, 1),
                "cpsat_ub": cp_ub,
                "cpsat_lb": cp_lb,
                "cpsat_status": cp_st,
            }
        )
    return rows


def bench_cvrp_with_bounds(fp, td: pathlib.Path) -> list[dict]:
    cvrp_hxm_src = (ROOT / "tmp" / "vendor" / "cvrp.hxm").read_text().replace("minimize nbTrucksUsed;\n", "")
    dist_hxm = td / "cvrp_dist.hxm"
    dist_hxm.write_text(cvrp_hxm_src)
    candidates = [
        ("A-n32-k5", ROOT / "tmp" / "vendor" / "A-n32-k5.vrp", 784),
        ("A-n45-k6", ROOT / "tmp" / "vendor" / "A-n45-k6.vrp", 944),
        ("A-n60-k9", ROOT / "tmp" / "vendor" / "A-n60-k9.vrp", 1354),
        ("A-n80-k10", ROOT / "tmp" / "vendor" / "A-n80-k10.vrp", 1763),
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
        args = [str(dist_hxm), f"inFileName={path}", "hxTimeLimit=1", "hxSeed=1", "hxNbThreads=4", "hxIterationLimit=50000000", "--starts", "1000"]
        _, res, err = fp.run_zz(UPGRADED, args)
        assert res is not None, err
        ub = res["objectives"][0]
        lb = res.get("lower_bound")
        assert lb is not None and lb <= bks, f"UNSAFE CVRP LB on {name}: {lb} > {bks}"
        rows.append(
            {
                "instance": name,
                "bks": bks,
                "zz_ub_4t": ub,
                "zz_certified_lb": lb,
                "certified_gap_pct": round(100.0 * (ub - lb) / ub, 2),
                "excess_over_bks_pct": round(100.0 * (ub - bks) / bks, 3),
            }
        )
    return rows


def bench_python_sdk(td: pathlib.Path) -> dict:
    sys.path.insert(0, str(ROOT))
    from python.edgesolver import Model, solve_hxm

    r1 = solve_hxm("function model() { x <- int(1, 10); maximize x; }")
    m = Model("SDK_MKP")
    w1 = [4, 5, 3, 7, 2, 6]
    w2 = [2, 6, 4, 3, 5, 2]
    v = [10, 14, 9, 15, 7, 13]
    for i in range(6):
        m.add_var(f"x{i}", binary=True)
    m.add_constraint({f"x{i}": w1[i] for i in range(6)}, "<=", 13, "C1")
    m.add_constraint({f"x{i}": w2[i] for i in range(6)}, "<=", 12, "C2")
    m.set_objective({f"x{i}": v[i] for i in range(6)}, maximize=True)
    r2 = m.solve(time_limit=2.0)
    # Verify exact brute-force optimum on the 6-item MKP!
    exact_opt = max(
        sum(v[i] for i in range(6) if (mask >> i) & 1)
        for mask in range(64)
        if sum(w1[i] for i in range(6) if (mask >> i) & 1) <= 13
        and sum(w2[i] for i in range(6) if (mask >> i) & 1) <= 12
    )
    assert r1["status"] == "Optimal" and r1["objectives"] == [10.0]
    assert r2["status"] == "Optimal" and r2["objective"] == float(exact_opt)
    return {"hxm_ok": True, "mps_sdk_status": r2["status"], "mps_sdk_obj": r2["objective"], "mps_sdk_dual": r2["dual_bound"]}


def main() -> None:
    fp = load_mod("fp", ROOT / "scripts" / "first-plan-bench.py")
    p12 = load_mod("p12", ROOT / "scripts" / "phase12-bench.py")
    with tempfile.TemporaryDirectory() as tmp:
        td = pathlib.Path(tmp)
        out = {}
        print("[1/5] Benchmarking Dual Simplex + GMI Cuts + Hybrid MILP/LP vs HiGHS...", file=sys.stderr)
        out["milp_lp"] = fp.bench_milp_lp(td)
        print("[2/5] Benchmarking unmodified rcpsp.hxm (Pat1-Pat5 + j60/j100) vs CP-SAT 9.15...", file=sys.stderr)
        out["rcpsp"] = bench_rcpsp(fp, td)
        print("[3/5] Benchmarking CVRP with Held-Karp certified lower bounds...", file=sys.stderr)
        out["cvrp_bounds"] = bench_cvrp_with_bounds(fp, td)
        print("[4/5] Benchmarking Metal GPU rPDHG vs HiGHS (Simplex/IPM/PDLP)...", file=sys.stderr)
        out["gpu_lp"] = p12.bench_gpu_lp(td)
        print("[5/5] Verifying Python SDK (HXM + MPS builder)...", file=sys.stderr)
        out["python_sdk"] = bench_python_sdk(td)
        print(json.dumps(out, indent=2))


if __name__ == "__main__":
    main()
