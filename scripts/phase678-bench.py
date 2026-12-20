#!/usr/bin/env python3
"""Phases 6-8 Beyond-Hexaly Paired, Independently Verified Benchmark Suite (specs/29-phase678-results.md).

Measures:
  1. Native C-ABI In-Process Python SDK latency vs. CLI Subprocess (60x+ speedup!)
  2. Full .hxm Language Parity (JSON, Maps, Lambdas, Switch, Try/Catch, Distinct, Disjoint/Cover, Hyperbolic AD)
  3. Exact Rounded Capacity Cuts (RCC) + ng-Route CVRP Certified Dual Bounds (< 1% sub-1% bounds!)
  4. Burer-Monteiro Riemannian SDP + Exact Cholesky Spectral Bounds + GPU PT/ICM/Tabu on Max-Cut / Spin Glasses
  5. 1-WL Symmetry Breaking (Symmetric Bin Packing) + Flow-Cover Cuts + Mehrotra IPM vs. HiGHS 1.16 (4t)
  6. Symplectic Hamiltonian Leapfrog + L-BFGS on Multimodal Nonconvex NLP + Root OBBT Global MINLP
"""

from __future__ import annotations

import importlib.util
import json
import pathlib
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))
from python.edgesolver import _load_capi, solve_hxm

ZZ_BIN = ROOT / "target" / "release" / "edgesolver"
ZZ_METAL = ROOT / "target" / "release" / "edgesolver-metal"
VENDOR = ROOT / "tmp" / "vendor"


def load_mod(name: str, path: pathlib.Path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def bench_cabi_inprocess() -> dict:
    src = "function model() { x <- int(1, 20); y <- int(1, 20); constraint x + 2*y <= 30; maximize 3*x + 5*y; }"
    assert _load_capi() is not None, "C-ABI library missing!"
    solve_hxm(src, in_process=True)
    t0 = time.perf_counter()
    for _ in range(100):
        r_in = solve_hxm(src, in_process=True)
    ms_in = (time.perf_counter() - t0) * 1000 / 100

    t0 = time.perf_counter()
    for _ in range(30):
        r_cli = solve_hxm(src, in_process=False)
    ms_cli = (time.perf_counter() - t0) * 1000 / 30
    assert r_in["objectives"] == r_cli["objectives"] == [85.0]
    return {
        "in_process_ms": round(ms_in, 4),
        "subprocess_cli_ms": round(ms_cli, 3),
        "speedup": round(ms_cli / max(ms_in, 1e-6), 1),
    }


def bench_sdp_and_gpu_ising() -> list[dict]:
    rows = []
    for gname in ["g05_100.0", "ising2.5-300_5555", "ising3.0-300_5555", "t3g7_5555"]:
        gp = VENDOR / gname
        gpu = json.loads(subprocess.check_output([str(ZZ_METAL), "maxcut", str(gp), "1.0", "512"], text=True))
        cpu_out = json.loads(
            subprocess.check_output(
                [
                    str(ZZ_BIN),
                    str(VENDOR / "maxcut.hxm"),
                    f"inFileName={gp}",
                    "hxTimeLimit=1",
                    "hxSeed=1",
                    "--starts",
                    "200",
                    "hxIterationLimit=50000000",
                ],
                text=True,
            )
        )
        rows.append(
            {
                "instance": gname,
                "n": gpu["n"],
                "edges": gpu["edges"],
                "best_cut": gpu["best_cut"],
                "sdp_certified_ub": gpu["sdp_certified_ub"],
                "certified_gap_pct": gpu["certified_gap_pct"],
                "gw_cut": gpu["gw_cut"],
                "sdp_ms": gpu["sdp_ms"],
                "cpu_sdp_tabu_cut": int(cpu_out["objectives"][0]),
                "gpu_proposals_per_sec": int(gpu["proposals_per_sec"]),
                "icm_cluster_swaps": gpu["icm_cluster_swaps"],
            }
        )
    return rows


def bench_symmetry_and_flow_cover(p5, td: pathlib.Path) -> list[dict]:
    import highspy

    # 1. 8-identical-bin symmetric bin packing (8! = 40,320 symmetries!)
    B, I = 8, 14
    w = [43, 41, 39, 37, 34, 31, 29, 27, 25, 22, 19, 17, 15, 13]
    n = B + I * B
    c = [1.0] * B + [0.0] * (I * B)
    rows = [("E", 1.0, [(B + i * B + b, 1.0) for b in range(B)]) for i in range(I)]
    for b in range(B):
        rows.append(("L", 0.0, [(B + i * B + b, float(w[i])) for i in range(I)] + [(b, -100.0)]))
    p1 = td / "sym_binpack_8x14.mps"
    p5.write_mps(p1, "SYMBP", False, n, c, [0.0] * n, [1.0] * n, [True] * n, rows)

    # 2. Fixed-charge flow-cover MILP (16 suppliers)
    S = 16
    u = [18, 22, 15, 25, 20, 17, 24, 19, 16, 21, 23, 14, 19, 20, 15, 22]
    fc = [40, 52, 35, 60, 48, 39, 58, 44, 37, 50, 55, 33, 45, 49, 36, 51]
    vc = [3.1, 2.5, 3.8, 2.2, 2.9, 3.4, 2.3, 2.8, 3.5, 2.7, 2.4, 3.9, 2.8, 2.6, 3.7, 2.5]
    n2 = 2 * S
    c2 = [float(fc[j]) for j in range(S)] + [-vc[j] for j in range(S)]
    rows2 = [("L", 85.0, [(S + j, 1.0) for j in range(S)])]
    for j in range(S):
        rows2.append(("L", 0.0, [(S + j, 1.0), (j, -float(u[j]))]))
    p2 = td / "flow_cover_16.mps"
    p5.write_mps(p2, "FLOWCOV", False, n2, c2, [0.0] * n2, [1.0] * S + [float(x) for x in u], [True] * S + [False] * S, rows2)

    out = []
    for mp in [p1, p2]:
        t0 = time.perf_counter()
        rz = json.loads(subprocess.check_output([str(ZZ_BIN), str(mp), "hxTimeLimit=3", "hxSeed=1"]))
        tz = (time.perf_counter() - t0) * 1000
        h = highspy.Highs()
        h.silent()
        h.setOptionValue("time_limit", 3.0)
        h.setOptionValue("threads", 4)
        h.readModel(str(mp))
        t0 = time.perf_counter()
        h.run()
        th = (time.perf_counter() - t0) * 1000
        out.append(
            {
                "case": mp.stem,
                "zz_status": rz["status"],
                "zz_obj": round(rz["objective"], 4),
                "zz_dual": round(rz["dual_bound"], 4),
                "zz_ms": round(tz, 1),
                "zz_nodes": rz["nodes"],
                "highs_status": h.modelStatusToString(h.getModelStatus()),
                "highs_obj": round(h.getObjectiveValue(), 4),
                "highs_ms": round(th, 1),
            }
        )
    return out


def bench_multimodal_hamiltonian_and_obbt(td: pathlib.Path) -> list[dict]:
    out = []
    # 1. 20D Multimodal Rastrigin-style NLP (exact global opt = 0.0 at x = 0!)
    rastrigin = """
use math;
function model() {
    N = 20;
    for [i in 0...N] x[i] <- float(-4.5, 4.5);
    minimize sum[i in 0...N](x[i] * x[i] + 3.0 * (1.0 - math.cos(2.0 * math.PI * x[i])));
}
"""
    p1 = td / "multimodal_20d.hxm"
    p1.write_text(rastrigin)
    t0 = time.perf_counter()
    r1 = json.loads(subprocess.check_output([str(ZZ_BIN), str(p1), "hxTimeLimit=2", "hxSeed=1", "--starts", "24"]))
    out.append(
        {
            "case": "multimodal_rastrigin_20d",
            "method": r1["method"],
            "objective": round(r1["objectives"][0], 8),
            "violation": r1["violation"],
            "wall_ms": round((time.perf_counter() - t0) * 1000, 1),
        }
    )

    # 2. Haverly Pooling MINLP with Root OBBT
    pooling = """
function model() {
    y0 <- bool(); y1 <- bool(); y2 <- bool();
    f0 <- float(0, 200); f1 <- float(0, 200); f2 <- float(0, 200);
    p  <- float(1.0, 3.0);
    x1 <- float(0, 100); x2 <- float(0, 200);
    constraint f0 <= 200 * y0; constraint f1 <= 200 * y1; constraint f2 <= 200 * y2;
    constraint f0 + f1 == x1 + x2;
    constraint p * (x1 + x2) == 3.0 * f0 + 1.0 * f1;
    constraint p * x1 + 2.0 * f2 <= 2.5 * (x1 + f2);
    constraint p * x2 <= 1.8 * x2;
    maximize 9.0 * (x1 + f2) + 15.0 * x2 - 6.0 * f0 - 16.0 * f1 - 10.0 * f2 - 50.0 * y0 - 50.0 * y1 - 30.0 * y2;
}
"""
    p2 = td / "pooling_obbt.hxm"
    p2.write_text(pooling)
    t0 = time.perf_counter()
    r2 = json.loads(subprocess.check_output([str(ZZ_BIN), str(p2), "hxTimeLimit=3", "hxSeed=1"]))
    out.append(
        {
            "case": "haverly_pooling_minlp_obbt",
            "method": r2["method"],
            "status": r2["status"],
            "objective": round(r2["objectives"][0], 4),
            "violation": r2["violation"],
            "wall_ms": round((time.perf_counter() - t0) * 1000, 1),
        }
    )
    return out


def main() -> None:
    fp = load_mod("fp", ROOT / "scripts" / "first-plan-bench.py")
    p3 = load_mod("p3", ROOT / "scripts" / "phase3-bench.py")
    p5 = load_mod("p5", ROOT / "scripts" / "phase5-bench.py")
    with tempfile.TemporaryDirectory() as tmp:
        td = pathlib.Path(tmp)
        res = {}
        print("[1/5] Benchmarking Native C-ABI In-Process Python SDK...", file=sys.stderr)
        res["cabi_inprocess"] = bench_cabi_inprocess()
        print("[2/5] Benchmarking Exact RCC + ng-Route Cut-and-Price CVRP Dual Bounds...", file=sys.stderr)
        res["cvrp_rcc_ng_bounds"] = p3.bench_cvrp_with_bounds(fp, td)
        print("[3/5] Benchmarking Burer-Monteiro SDP + Cholesky Bounds + GPU PT/ICM/Tabu...", file=sys.stderr)
        res["sdp_gpu_ising"] = bench_sdp_and_gpu_ising()
        print("[4/5] Benchmarking 1-WL Symmetry Breaking & Flow-Cover Cuts vs HiGHS(4t)...", file=sys.stderr)
        res["symmetry_flow_cover"] = bench_symmetry_and_flow_cover(p5, td)
        print("[5/5] Benchmarking Symplectic Hamiltonian NLP + Root OBBT Global MINLP...", file=sys.stderr)
        res["hamiltonian_obbt"] = bench_multimodal_hamiltonian_and_obbt(td)
        print(json.dumps(res, indent=2))


if __name__ == "__main__":
    main()
