#!/usr/bin/env python3
"""Three-suite comparison for cached MIPLIB, JSPLIB and CVRPLIB Set X.

The legacy filename is retained for automation compatibility. --download
fetches the manifest entries below. --run checks EdgeSolver assignments
against the input before comparing objectives. An observed bound conflict
is counterevidence, while absence of conflicts is not a proof of soundness.
"""
from __future__ import annotations

import argparse
import glob
import gzip
import json
import math
import re
import itertools
import subprocess
import sys
import tempfile
import time
import urllib.request
from pathlib import Path
from typing import Any, Dict, List

ZZ_BIN = "./target/release/edgesolver"
SUITES_DIR = Path("tmp/suites")

# Official public mirror URLs for bootstrapping public instances cleanly on demand:
OFFICIAL_MANIFESTS: Dict[str, List[tuple[str, str]]] = {
    "miplib2017_extra": [
        ("flugpl.mps.gz", "https://miplib.zib.de/WebData/instances/flugpl.mps.gz"),
        ("glass4.mps.gz", "https://miplib.zib.de/WebData/instances/glass4.mps.gz"),
        (
            "markshare_4_0.mps.gz",
            "https://miplib.zib.de/WebData/instances/markshare_4_0.mps.gz",
        ),
        ("mas74.mps.gz", "https://miplib.zib.de/WebData/instances/mas74.mps.gz"),
        ("mas76.mps.gz", "https://miplib.zib.de/WebData/instances/mas76.mps.gz"),
        (
            "mik-250-20-75-4.mps.gz",
            "https://miplib.zib.de/WebData/instances/mik-250-20-75-4.mps.gz",
        ),
        ("mod008.mps.gz", "https://miplib.zib.de/WebData/instances/mod008.mps.gz"),
        (
            "neos-2978193-inde.mps.gz",
            "https://miplib.zib.de/WebData/instances/neos-2978193-inde.mps.gz",
        ),
        ("pg5_34.mps.gz", "https://miplib.zib.de/WebData/instances/pg5_34.mps.gz"),
        ("qap10.mps.gz", "https://miplib.zib.de/WebData/instances/qap10.mps.gz"),
        ("cod105.mps.gz", "https://miplib.zib.de/WebData/instances/cod105.mps.gz"),
        (
            "enlight_hard.mps.gz",
            "https://miplib.zib.de/WebData/instances/enlight_hard.mps.gz",
        ),
        (
            "gen-ip002.mps.gz",
            "https://miplib.zib.de/WebData/instances/gen-ip002.mps.gz",
        ),
        (
            "ic97_potential.mps.gz",
            "https://miplib.zib.de/WebData/instances/ic97_potential.mps.gz",
        ),
        ("mad.mps.gz", "https://miplib.zib.de/WebData/instances/mad.mps.gz"),
        (
            "neos-1456979.mps.gz",
            "https://miplib.zib.de/WebData/instances/neos-1456979.mps.gz",
        ),
        (
            "neos-3024952-loue.mps.gz",
            "https://miplib.zib.de/WebData/instances/neos-3024952-loue.mps.gz",
        ),
        (
            "neos-3627168-kasai.mps.gz",
            "https://miplib.zib.de/WebData/instances/neos-3627168-kasai.mps.gz",
        ),
        (
            "ns1208400.mps.gz",
            "https://miplib.zib.de/WebData/instances/ns1208400.mps.gz",
        ),
        (
            "supportcase18.mps.gz",
            "https://miplib.zib.de/WebData/instances/supportcase18.mps.gz",
        ),
    ],
    "cvrplib_x_extra": [
        (
            "X-n134-k13.vrp",
            "http://vrp.galgos.inf.puc-rio.br/media/com_vrp/instances/X/X-n134-k13.vrp",
        ),
        (
            "X-n139-k10.vrp",
            "http://vrp.galgos.inf.puc-rio.br/media/com_vrp/instances/X/X-n139-k10.vrp",
        ),
        (
            "X-n143-k7.vrp",
            "http://vrp.galgos.inf.puc-rio.br/media/com_vrp/instances/X/X-n143-k7.vrp",
        ),
        (
            "X-n148-k46.vrp",
            "http://vrp.galgos.inf.puc-rio.br/media/com_vrp/instances/X/X-n148-k46.vrp",
        ),
        (
            "X-n153-k22.vrp",
            "http://vrp.galgos.inf.puc-rio.br/media/com_vrp/instances/X/X-n153-k22.vrp",
        ),
    ],
}


def download_suites(max_per_suite: int = 30) -> Dict[str, Any]:
    SUITES_DIR.mkdir(parents=True, exist_ok=True)
    summary: Dict[str, Any] = {}
    for suite, items in OFFICIAL_MANIFESTS.items():
        sdir = SUITES_DIR / suite
        sdir.mkdir(parents=True, exist_ok=True)
        ok, fail = 0, 0
        for fname, url in items[:max_per_suite]:
            out_name = fname[:-3] if fname.endswith(".gz") else fname
            dst = sdir / out_name
            if dst.is_file() and dst.stat().st_size > 100:
                ok += 1
                continue
            try:
                req = urllib.request.Request(
                    url, headers={"User-Agent": "edgesolver-ci/0.2"}
                )
                with urllib.request.urlopen(req, timeout=10) as resp:
                    raw = resp.read()
                if fname.endswith(".gz"):
                    raw = gzip.decompress(raw)
                dst.write_bytes(raw)
                ok += 1
            except Exception as e:
                fail += 1
                print(f"  [download skip] {suite}/{fname}: {e}", file=sys.stderr)
        summary[suite] = {"downloaded_or_cached": ok, "failed": fail}
    return summary


def run_miplib_suite(time_limit: float) -> Dict[str, Any]:
    import highspy
    import numpy as np

    files = sorted(
        glob.glob("tmp/miplib2017/*.mps")
        + glob.glob(str(SUITES_DIR / "miplib2017_extra/*.mps"))
    )
    rows, failures = [], []
    p_wins = d_wins = observed_failures = 0
    for f in files:
        name = Path(f).stem
        t0 = time.perf_counter()
        p = subprocess.run(
            [ZZ_BIN, f, f"hxTimeLimit={time_limit}"], capture_output=True, text=True
        )
        zt = time.perf_counter() - t0
        d = json.loads(p.stdout) if p.returncode == 0 and p.stdout.strip() else {}
        z_obj = d.get("objective")
        z_lb = d.get("dual_bound")

        h = highspy.Highs()
        h.setOptionValue("output_flag", False)
        h.setOptionValue("threads", 4)
        h.setOptionValue("time_limit", time_limit)
        if h.readModel(f) == highspy.HighsStatus.kError:
            raise ValueError(f"cannot read {f}")
        lp = h.getLp()
        if lp.sense_ != highspy.ObjSense.kMinimize:
            raise ValueError(f"expected minimization benchmark in {f}")
        violation = None
        invalid = (d.get("status") in ("Feasible", "Optimal")) != (z_obj is not None)
        if z_obj is not None:
            x = np.array([d["decisions"][k] for k in lp.col_names_])
            matrix = lp.a_matrix_
            if matrix.format_ != highspy.MatrixFormat.kColwise:
                raise ValueError("expected column-wise HiGHS matrix")
            values = np.repeat(x, np.diff(matrix.start_)) * matrix.value_
            ax = np.bincount(matrix.index_, weights=values, minlength=lp.num_row_)
            ints = [
                j
                for j, t in enumerate(lp.integrality_)
                if t == highspy.HighsVarType.kInteger
            ]
            if any(
                t
                not in (highspy.HighsVarType.kContinuous, highspy.HighsVarType.kInteger)
                for t in lp.integrality_
            ):
                raise ValueError("unsupported variable type")
            violation = float(
                max(
                    0.0,
                    max(lp.row_lower_ - ax),
                    max(ax - lp.row_upper_),
                    max(lp.col_lower_ - x),
                    max(x - lp.col_upper_),
                    max(abs(x[ints] - np.rint(x[ints])), default=0.0),
                )
            )
            obj = lp.offset_ + math.fsum(lp.col_cost_ * x)
            invalid = invalid or (
                not np.isfinite(x).all()
                or not np.isfinite(ax).all()
                or violation > 1e-6
                or not math.isclose(obj, z_obj, rel_tol=1e-8, abs_tol=1e-6)
            )
            if invalid:
                z_obj = None
        ht0 = time.perf_counter()
        h.run()
        ht = time.perf_counter() - ht0
        info = h.getInfo()
        h_obj = (
            info.objective_function_value if info.primal_solution_status == 2 else None
        )
        h_lb = info.mip_dual_bound

        witnesses = [v for v in (z_obj, h_obj) if v is not None]
        conflict = None
        if z_lb is not None and witnesses:
            best = min(witnesses)
            conflict = z_lb > best + 1e-6 * max(1.0, abs(best))
        if conflict or invalid:
            observed_failures += 1
        if (
            z_obj is not None
            and h_obj is not None
            and z_obj <= h_obj + 1e-6 * max(1.0, abs(h_obj))
        ):
            p_wins += 1
        if (
            not invalid
            and conflict is False
            and h_lb is not None
            and z_lb >= h_lb - 1e-6 * max(1.0, abs(h_lb))
        ):
            d_wins += 1
        p_gap = (
            100.0 * (z_obj - h_obj) / max(1.0, abs(h_obj))
            if (z_obj is not None and h_obj is not None)
            else None
        )
        row = {
            "instance": name,
            "zz_obj": z_obj,
            "zz_lb": z_lb,
            "zz_nodes": d.get("nodes", 0),
            "zz_time": round(zt, 3),
            "highs4_obj": h_obj,
            "highs4_lb": h_lb,
            "highs4_time": round(ht, 3),
            "primal_delta_pct": round(p_gap, 3) if p_gap is not None else None,
            "zz_status": d.get("status", "Error"),
            "bound_conflict": conflict,
            "invalid_witness": invalid,
            "replayed_violation": violation,
        }
        rows.append(row)
        if invalid or conflict or z_obj is None or (p_gap is not None and p_gap > 1.0):
            failures.append(row)
    failures.sort(
        key=lambda r: (
            bool(r["bound_conflict"] or r["invalid_witness"]),
            r["zz_obj"] is None,
            r["primal_delta_pct"] or 0.0,
        ),
        reverse=True,
    )
    return {
        "count": len(rows),
        "primal_wins_or_ties": p_wins,
        "dual_wins_or_ties": d_wins,
        "observed_failures": observed_failures,
        "top_failures": failures[:8],
        "instances": rows,
    }


def run_jsplib_suite(time_limit: float, limit: int = 30) -> Dict[str, Any]:
    from ortools.sat.python import cp_model

    def parse_taillard(path: str):
        lines = [ln.strip() for ln in open(path) if ln.strip()]
        if "Times" not in lines or "Machines" not in lines:
            return None
        nj, nm = map(int, lines[1].split()[:2])
        ti = lines.index("Times")
        mi = lines.index("Machines")
        times = [list(map(int, lines[ti + 1 + j].split())) for j in range(nj)]
        machs = [
            [m - 1 for m in map(int, lines[mi + 1 + j].split())] for j in range(nj)
        ]
        return (
            nj,
            nm,
            [[(machs[j][o], times[j][o]) for o in range(nm)] for j in range(nj)],
        )

    all_in = sorted(glob.glob("tmp/*.in"))
    # Interleave eligible families before applying the cap.
    groups = {}
    for path in all_in:
        family = re.sub(r"[0-9].*", "", Path(path).stem)
        if family not in {"ft", "abz", "la", "ta", "orb", "swv", "yn", "dmu"}:
            continue
        parsed = parse_taillard(path)
        if parsed and parsed[0] * parsed[1] <= 400:
            groups.setdefault(family, []).append((path, parsed))
    picked = (
        item
        for batch in itertools.zip_longest(*groups.values())
        for item in batch
        if item
    )
    wins = ties = total = 0
    rows = []
    for jp, (nj, nm, jobs) in itertools.islice(picked, limit):
        total += 1
        t0 = time.perf_counter()
        p = subprocess.run(
            [
                ZZ_BIN,
                "tmp/vendor/jobshop.hxm",
                f"inFileName={jp}",
                f"hxTimeLimit={time_limit}",
                "hxNbThreads=4",
            ],
            capture_output=True,
            text=True,
        )
        zt = time.perf_counter() - t0
        z_obj = None
        if p.returncode == 0 and p.stdout.strip():
            d = json.loads(p.stdout)
            if d.get("status") in ("Feasible", "Optimal"):
                slots = [[] for _ in range(nm)]
                for j, job in enumerate(jobs):
                    prev = 0
                    for machine, duration in job:
                        start = d["decisions"][f"start(tasks[{j}][{machine}])"]
                        if start != int(start) or start < prev:
                            raise ValueError(f"{jp} invalid start or job order")
                        prev = start + duration
                        slots[machine].append((start, prev))
                for group in slots:
                    group.sort()
                    if any(b > c for (_, b), (c, _) in itertools.pairwise(group)):
                        raise ValueError(f"{jp} machine overlap")
                z_obj = int(max(group[-1][1] for group in slots))
                if d["objectives"] != [z_obj]:
                    raise ValueError(f"{jp} incorrect makespan")

        hor = sum(d for j in jobs for _, d in j)
        mod = cp_model.CpModel()
        m_int = [[] for _ in range(nm)]
        ends = []
        for job in jobs:
            prev_e = None
            for mc, dur in job:
                s = mod.NewIntVar(0, hor, "")
                e = mod.NewIntVar(0, hor, "")
                iv = mod.NewIntervalVar(s, dur, e, "")
                m_int[mc].append(iv)
                if prev_e is not None:
                    mod.Add(s >= prev_e)
                prev_e = e
            ends.append(prev_e)
        for mc in range(nm):
            mod.AddNoOverlap(m_int[mc])
        mk = mod.NewIntVar(0, hor, "mk")
        mod.AddMaxEquality(mk, ends)
        mod.Minimize(mk)
        slv = cp_model.CpSolver()
        slv.parameters.max_time_in_seconds = time_limit
        slv.parameters.num_search_workers = 4
        st = slv.Solve(mod)
        c_obj = (
            int(slv.ObjectiveValue())
            if st in (cp_model.OPTIMAL, cp_model.FEASIBLE)
            else None
        )
        if z_obj is not None and c_obj is not None and z_obj < c_obj:
            wins += 1
        elif z_obj is not None and c_obj is not None and z_obj == c_obj:
            ties += 1
        rows.append(
            {
                "instance": Path(jp).stem,
                "size": f"{nj}x{nm}",
                "zz_obj": z_obj,
                "zz_time": round(zt, 3),
                "cpsat4_obj": c_obj,
                "cpsat4_time": round(slv.WallTime(), 3),
            }
        )
    return {
        "total_on_disk": len(all_in),
        "tested": total,
        "zz_wins": wins,
        "zz_ties": ties,
        "instances": rows,
    }


def run_cvrplib_x_suite(time_limit: float) -> Dict[str, Any]:
    source = Path("tmp/vendor/cvrp.hxm").read_text()
    if source.count("minimize nbTrucksUsed;") != 1:
        raise ValueError("expected the standard two-objective CVRP model")
    with tempfile.TemporaryDirectory() as folder:
        model = Path(folder) / "distance.hxm"
        model.write_text(source.replace("minimize nbTrucksUsed;", ""))
        return compare_distance(time_limit, model)


def compare_distance(time_limit: float, model: Path) -> Dict[str, Any]:
    import pyvrp
    import pyvrp.stop

    files = sorted(
        glob.glob("tmp/market-data/X-*.vrp")
        + glob.glob(str(SUITES_DIR / "cvrplib_x_extra/X-*.vrp"))
    )
    rows = []
    zz_wins = ties = 0
    for xf in files:
        name = Path(xf).stem
        t0 = time.perf_counter()
        p = subprocess.run(
            [
                ZZ_BIN,
                str(model),
                f"inFileName={xf}",
                f"hxTimeLimit={time_limit}",
                "hxNbThreads=1",
            ],
            capture_output=True,
            text=True,
        )
        zt = time.perf_counter() - t0
        z_obj = None
        data = pyvrp.read(xf, round_func="round")
        if (
            data.num_vehicles != data.num_clients
            or data.vehicle_type(0).fixed_cost != 0
            or any(
                data.client(v - 1).location != v for v in range(1, data.num_clients + 1)
            )
        ):
            raise ValueError("expected unrestricted distance-only CVRP")
        if p.returncode == 0 and p.stdout.strip():
            d = json.loads(p.stdout)
            if d.get("status") in ("Feasible", "Optimal"):
                x = d["decisions"]
                seen = []
                distances = data.distance_matrix(0)
                z_obj = 0
                for k in range(data.num_clients):
                    count = x[f"count(customersSequences[{k}])"]
                    if count != int(count) or not 0 <= count <= data.num_clients:
                        raise ValueError(f"{xf} invalid route length")
                    route = [
                        x[f"customersSequences[{k}][{i}]"] + 1
                        for i in range(int(count))
                    ]
                    if any(
                        v != int(v) or not 1 <= v <= data.num_clients for v in route
                    ):
                        raise ValueError(f"{xf} invalid client")
                    route = list(map(int, route))
                    seen.extend(route)
                    if (
                        sum(data.client(v - 1).delivery[0] for v in route)
                        > data.vehicle_type(0).capacity[0]
                    ):
                        raise ValueError(f"{xf} overloaded vehicle")
                    z_obj += sum(
                        int(distances[i, j])
                        for i, j in itertools.pairwise([0, *route, 0])
                    )
                if sorted(seen) != list(range(1, data.num_clients + 1)) or d[
                    "objectives"
                ] != [z_obj]:
                    raise ValueError(f"{xf} coverage or distance mismatch")
        res = pyvrp.Model.from_data(data).solve(
            stop=pyvrp.stop.MaxRuntime(time_limit), display=False
        )
        p_obj = int(res.cost()) if res.best.is_feasible() else None
        if z_obj is not None and p_obj is not None:
            if z_obj < p_obj:
                zz_wins += 1
            elif z_obj == p_obj:
                ties += 1
        rows.append(
            {
                "instance": name,
                "zz_obj": z_obj,
                "zz_time": round(zt, 3),
                "pyvrp_obj": p_obj,
            }
        )
    return {"count": len(rows), "zz_wins": zz_wins, "zz_ties": ties, "instances": rows}


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--download", action="store_true")
    ap.add_argument("--run", action="store_true")
    ap.add_argument("--time", type=float, default=3.0)
    ap.add_argument("--jsplib-limit", type=int, default=20)
    ap.add_argument("--out", type=str, default="tmp/suites/failure_report.json")
    args = ap.parse_args()

    report: Dict[str, Any] = {
        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    }
    if args.download:
        report["download"] = download_suites()
    if args.run:
        subprocess.run(
            [ZZ_BIN, "--help"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
        )
        report["miplib"] = run_miplib_suite(args.time)
        report["cvrplib_x"] = run_cvrplib_x_suite(min(args.time, 2.0))
        report["jsplib"] = run_jsplib_suite(min(args.time, 1.0), args.jsplib_limit)

    Path(args.out).parent.mkdir(parents=True, exist_ok=True)
    Path(args.out).write_text(json.dumps(report, indent=2))
    print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
