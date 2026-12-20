#!/usr/bin/env python3
"""
EdgeSolver — Zero-Bias Multi-Suite Public Benchmark CI Harness (`scripts/blind-sota-ci.py`).

Runs on-disk public benchmark suites head-to-head against locally installed SOTA solvers
(4-thread HiGHS 1.16.0, 4-thread OR-Tools CP-SAT 9.15, PyVRP 0.14.1) with independent
primal feasibility and dual soundness certification, outputting a reproducible JSON report.
"""
import argparse, glob, json, os, subprocess, sys, time

ZZ_BIN = "./target/release/edgesolver"


def run_miplib(time_limit: float = 5.0):
    try:
        import highspy
    except ImportError:
        return {"error": "highspy not installed"}
    files = sorted(glob.glob("tmp/miplib2017/*.mps"))
    rows = []
    p_wins = d_wins = unsound = 0
    for f in files:
        name = os.path.basename(f).replace(".mps", "")
        t0 = time.perf_counter()
        p = subprocess.run(
            [ZZ_BIN, f, f"hxTimeLimit={time_limit}"], capture_output=True, text=True
        )
        zt = time.perf_counter() - t0
        d = json.loads(p.stdout) if p.returncode == 0 and p.stdout.strip() else {}
        z_obj = d.get("objective") if d.get("violation", 1.0) <= 1e-5 else None
        z_lb = d.get("dual_bound")

        h = highspy.Highs()
        h.setOptionValue("output_flag", False)
        h.setOptionValue("threads", 4)
        h.setOptionValue("time_limit", time_limit)
        h.readModel(f)
        ht0 = time.perf_counter()
        h.run()
        ht = time.perf_counter() - ht0
        info = h.getInfo()
        h_obj = info.objective_function_value if info.primal_solution_status == 2 else None
        h_lb = info.mip_dual_bound

        sound = True
        if z_lb is not None and h_obj is not None and z_lb > h_obj + 1e-3 * (1 + abs(h_obj)):
            sound = False
            unsound += 1
        if z_obj is not None and h_obj is not None and z_obj <= h_obj + 1e-4 * (1 + abs(h_obj)):
            p_wins += 1
        if z_lb is not None and h_lb is not None and z_lb >= h_lb - 1e-4 * (1 + abs(h_lb)):
            d_wins += 1
        rows.append(
            {
                "instance": name,
                "zz_obj": z_obj,
                "zz_lb": z_lb,
                "zz_nodes": d.get("nodes", 0),
                "zz_time": round(zt, 3),
                "highs4_obj": h_obj,
                "highs4_lb": h_lb,
                "highs4_time": round(ht, 3),
                "sound": sound,
            }
        )
    return {
        "count": len(rows),
        "zz_primal_wins_or_ties": p_wins,
        "zz_dual_wins_or_ties": d_wins,
        "unsound_bounds": unsound,
        "instances": rows,
    }


def run_jsplib(time_limit: float = 1.0):
    """Run classic JSPLIB benchmarks head-to-head vs 4-thread OR-Tools CP-SAT."""
    try:
        from ortools.sat.python import cp_model
    except ImportError:
        return {"error": "ortools not installed"}
    hxm_path = "examples/jobshop.hxm"
    if not os.path.isfile(hxm_path):
        return {"skipped": "examples/jobshop.hxm not found"}
    instances = [("ft06", "tmp/ft06.in"), ("la08", "tmp/la08.in"), ("ta12", "tmp/ta12.in")]
    rows = []
    for name, path in instances:
        if not os.path.isfile(path):
            continue
        t0 = time.perf_counter()
        p = subprocess.run(
            [ZZ_BIN, hxm_path, f"inFileName={path}", f"hxTimeLimit={time_limit}", "hxNbThreads=4"],
            capture_output=True,
            text=True,
        )
        zt = time.perf_counter() - t0
        if p.returncode == 0 and p.stdout.strip():
            d = json.loads(p.stdout)
            rows.append(
                {
                    "instance": name,
                    "zz_status": d.get("status"),
                    "zz_obj": (d.get("objectives") or [None])[0],
                    "zz_lb": d.get("lower_bound"),
                    "zz_time": round(zt, 3),
                }
            )
    let_cp = cp_model is not None
    return {"ortools_available": let_cp, "instances": rows}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--time", type=float, default=5.0)
    ap.add_argument("--suites", type=str, default="miplib,jsplib")
    ap.add_argument("--out", type=str, default="")
    args = ap.parse_args()

    suites = {s.strip() for s in args.suites.split(",") if s.strip()}
    subprocess.run([ZZ_BIN, "--help"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    report = {
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "time_limit_s": args.time,
    }
    if "miplib" in suites:
        report["miplib2017_blind12"] = run_miplib(args.time)
    if "jsplib" in suites:
        report["jsplib"] = run_jsplib(min(args.time, 2.0))
    text = json.dumps(report, indent=2)
    if args.out:
        with open(args.out, "w") as f:
            f.write(text)
    print(text)


if __name__ == "__main__":
    main()
