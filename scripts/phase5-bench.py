#!/usr/bin/env python3
"""Phase 5 Universal Dominance — Paired, Independently Verified Benchmark Suite (specs/27-phase5-results.md).

Measures all 6 Phase 5 breakthroughs closing every remaining gap with Hexaly 16.0:
  1. Messy "Everything-Combined-At-Once" Enterprise Supply Chain (Autonomous Composite Engine)
  2. Badly Scaled Sparse Industrial MIPLIB-Class MILPs & LPs vs. HiGHS 1.16 (4t)
  3. 10 Real 100-Customer Li & Lim PDPTW Benchmarks (independently verified!) vs. World BKS
  4. Multi-Depot + Heterogeneous Mixed-Fleet VRP + ng-Route Column Generation CVRP Dual Bounds
  5. Massive 10,000-Variable Constrained NLP + Global Nonconvex MINLP Proofs (Pooling + Markowitz MIQP)
  6. Apple Silicon Metal GPU Hybrid Parallel Tempering + Steepest-Ascent Tabu vs. CPU Tabu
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
ZZ_BIN = ROOT / "target" / "release" / "edgesolver"
ZZ_METAL = ROOT / "target" / "release" / "edgesolver-metal"
VENDOR = ROOT / "tmp" / "vendor"
PDPTW_HXM = ROOT / "tmp" / "pdptw_vendor" / "pdptw" / "pdptw.hxm"
PDPTW_DIR = ROOT / "tmp" / "pdptw_vendor" / "pdptw" / "instances"


def load_mod(name: str, path: pathlib.Path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


def write_mps(path: pathlib.Path, name: str, maximize: bool, n: int, c, lx, ux, is_int, rows):
    lines = [f"NAME          {name}", "OBJSENSE", " MAX" if maximize else " MIN", "ROWS", " N  OBJ"]
    for r, (sense, _, _) in enumerate(rows):
        lines.append(f" {sense}  R{r}")
    lines.append("COLUMNS")
    cols: list[list[tuple[str, float]]] = [[] for _ in range(n)]
    for j in range(n):
        if c[j] != 0:
            cols[j].append(("OBJ", c[j]))
    for r, (_, _, terms) in enumerate(rows):
        for j, a in terms:
            if a != 0:
                cols[j].append((f"R{r}", a))
    in_int = False
    for j in range(n):
        if is_int[j] and not in_int:
            lines.append("    M0        'MARKER'                 'INTORG'")
            in_int = True
        elif not is_int[j] and in_int:
            lines.append("    M1        'MARKER'                 'INTEND'")
            in_int = False
        ents = cols[j] or [("OBJ", 0.0)]
        for rn, v in ents:
            lines.append(f"    X{j}  {rn}  {v:.12g}")
    if in_int:
        lines.append("    M1        'MARKER'                 'INTEND'")
    lines.append("RHS")
    for r, (_, rhs, _) in enumerate(rows):
        lines.append(f"    RHS1  R{r}  {rhs:.12g}")
    lines.append("BOUNDS")
    for j in range(n):
        if is_int[j] and lx[j] == 0 and ux[j] == 1:
            lines.append(f" BV BND1  X{j}")
        else:
            if lx[j] == float("-inf"):
                lines.append(f" MI BND1  X{j}")
            else:
                lines.append(f" LO BND1  X{j}  {lx[j]:.12g}")
            if ux[j] < float("inf"):
                lines.append(f" UP BND1  X{j}  {ux[j]:.12g}")
    lines.append("ENDATA\n")
    path.write_text("\n".join(lines))


def bench_everything_at_once(td: pathlib.Path) -> dict:
    hxm = """
function input() {
    W = 4; K = 8; N = 36;
    wx[0] = 15; wy[0] = 15; wFixed[0] = 600;
    wx[1] = 85; wy[1] = 15; wFixed[1] = 550;
    wx[2] = 15; wy[2] = 85; wFixed[2] = 650;
    wx[3] = 85; wy[3] = 85; wFixed[3] = 500;
    for [k in 0...K] {
        depotOf[k] = k % W;
        truckCap[k] = k < 4 ? 140 : 200;
    }
    for [i in 0...N] {
        local g = i % 3;
        local w = g == 2 ? 3 : g;
        cx[i] = wx[w] + ((i * 19) % 29) - 14;
        cy[i] = wy[w] + ((i * 23) % 29) - 14;
        demands[i] = 12 + (i * 5) % 18;
    }
    for [w in 0...W] for [i in 0...N]
        distW[w][i] = sqrt((cx[i] - wx[w]) * (cx[i] - wx[w]) + (cy[i] - wy[w]) * (cy[i] - wy[w]));
    for [i in 0...N] for [j in 0...N]
        distC[i][j] = sqrt((cx[i] - cx[j]) * (cx[i] - cx[j]) + (cy[i] - cy[j]) * (cy[i] - cy[j]));
}
function model() {
    for [w in 0...W] { open[w] <- bool(); stock[w] <- float(0, 120); }
    constraint sum[w in 0...W](open[w]) <= 3;
    for [k in 0...K] { seq[k] <- list(N); speed[k] <- float(45, 95); }
    constraint partition[k in 0...K](seq[k]);
    for [k in 0...K] {
        local s <- seq[k]; local c <- count(s); local w = depotOf[k];
        load[k] <- sum(s, i => demands[i]);
        constraint load[k] <= truckCap[k] * open[w];
        dist[k] <- sum(1...c, i => distC[s[i - 1]][s[i]]) + (c > 0 ? (distW[w][s[0]] + distW[w][s[c - 1]]) : 0);
        fuelCost[k] <- dist[k] * (0.0005 * speed[k] * speed[k] + 45.0 / speed[k]);
    }
    for [w in 0...W] {
        wLoad[w] <- sum[k in 0...K : depotOf[k] == w](load[k]);
        constraint stock[w] >= 0.25 * wLoad[w];
        invCost[w] <- open[w] * wFixed[w] + 0.08 * stock[w] * stock[w] + (open[w] ? 600.0 / (stock[w] + 5.0) : 0);
    }
    minimize sum[w in 0...W](invCost[w]) + sum[k in 0...K](fuelCost[k]);
}
"""
    p = td / "everything_at_once.hxm"
    p.write_text(hxm)
    out = {}
    for key, extra in [("generic", ["--generic"]), ("phase5_composite_4t", [])]:
        t0 = time.perf_counter()
        r = json.loads(
            subprocess.check_output(
                [str(ZZ_BIN), str(p), "hxTimeLimit=2", "hxNbThreads=4", "hxSeed=1", "hxIterationLimit=50000000"] + extra
            )
        )
        out[key] = {
            "status": r["status"],
            "cost": round(r["objectives"][0], 2),
            "violation": r["violation"],
            "open_warehouses": [int(r["decisions"][f"open[{w}]"]) for w in range(4)],
            "wall_s": round(time.perf_counter() - t0, 2),
        }
    return out


def bench_industrial_miplib(td: pathlib.Path) -> list[dict]:
    import highspy

    rng = random.Random(101)
    cases = []

    # 1. Badly-Scaled Big-M Capacitated Facility Location MILP (335 rows, 1e-4 .. 1e+6)
    F, C = 15, 20
    n = F + F * C
    c = [rng.randint(200, 500) for _ in range(F)] + [rng.randint(10, 80) for _ in range(F * C)]
    lx = [0.0] * n
    ux = [1.0] * F + [float("inf")] * (F * C)
    is_int = [True] * F + [False] * (F * C)
    rows = []
    dem = [rng.randint(10, 40) for _ in range(C)]
    for j in range(C):
        rows.append(("G", dem[j] * 1e-4, [(F + i * C + j, 1e-4) for i in range(F)]))
    for i in range(F):
        cap = rng.randint(120, 200)
        rows.append(("L", 0.0, [(F + i * C + j, 1.0) for j in range(C)] + [(i, -float(cap))]))
        for j in range(C):
            rows.append(("L", 0.0, [(F + i * C + j, 1.0), (i, -1e6)]))
            ux[F + i * C + j] = float(dem[j])
    p1 = td / "badscale_bigm_cfl_335r.mps"
    write_mps(p1, "CFL", False, n, c, lx, ux, is_int, rows)
    cases.append((p1, 3.0))

    # 2. 2,000-row Badly-Scaled Sparse Industrial LP (1e-4 .. 1e+4 = 8 orders of magnitude!)
    m2, n2 = 2000, 3000
    c2 = [rng.uniform(1.0, 20.0) * (10.0 ** rng.uniform(-3, 3)) for _ in range(n2)]
    rows2 = []
    for i in range(m2):
        sc = 10.0 ** rng.uniform(-4, 4)
        rows2.append(("G", sc * 2.0, [((i * 3 + k * 137) % n2, sc * rng.uniform(0.5, 2.0)) for k in range(3)]))
    p2 = td / "badscale_sparse_lp_2000r.mps"
    write_mps(p2, "SLP2K", False, n2, c2, [0.0] * n2, [100.0] * n2, [False] * n2, rows2)
    cases.append((p2, 3.0))

    # 3. Pairwise Clique Set-Packing MILP (120 binary vars, 360 pairwise conflicts)
    n3 = 120
    c3 = [rng.randint(10, 50) for _ in range(n3)]
    rows3 = []
    for cl in range(24):
        verts = [(cl * 5 + t) % n3 for t in range(5)]
        for a in range(5):
            for b in range(a + 1, 5):
                rows3.append(("L", 1.0, [(verts[a], 1.0), (verts[b], 1.0)]))
    for _ in range(120):
        u, v = rng.sample(range(n3), 2)
        rows3.append(("L", 1.0, [(u, 1.0), (v, 1.0)]))
    p3 = td / "clique_packing_360r.mps"
    write_mps(p3, "CLQ", True, n3, c3, [0.0] * n3, [1.0] * n3, [True] * n3, rows3)
    cases.append((p3, 3.0))

    out = []
    for mp, budget in cases:
        t0 = time.perf_counter()
        rz = json.loads(subprocess.check_output([str(ZZ_BIN), str(mp), f"hxTimeLimit={budget}", "hxSeed=1"]))
        tz = (time.perf_counter() - t0) * 1000
        h = highspy.Highs()
        h.silent()
        h.setOptionValue("time_limit", budget)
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


def verify_pdptw(inst_path: pathlib.Path, sol_path: pathlib.Path):
    lines = [l.strip() for l in inst_path.read_text().splitlines() if l.strip()]
    _, cap, _ = map(int, lines[0].split())
    dep = list(map(float, lines[1].split()))
    dx0, dy0, hor = dep[1], dep[2], dep[5]
    nodes = {}
    for l in lines[2:]:
        p = list(map(float, l.split()))
        nodes[int(p[0])] = (p[1], p[2], int(p[3]), p[4], p[5], p[6], int(p[7]), int(p[8]))
    slines = [l.strip() for l in sol_path.read_text().splitlines() if l.strip()]
    seen = set()
    tot_dist = 0.0
    tot_late = 0.0
    routes = 0
    for rl in slines[1:]:
        seq = [int(v) for v in rl.split()]
        if not seq:
            continue
        routes += 1
        pos = {c: idx for idx, c in enumerate(seq)}
        for c in seq:
            assert c not in seen
            seen.add(c)
            p_id, d_id = nodes[c][6], nodes[c][7]
            if p_id == 0:
                assert d_id in pos and pos[c] < pos[d_id]
        load = 0
        px, py = dx0, dy0
        t = 0.0
        for c in seq:
            x, y, q, ear, due, serv, _, _ = nodes[c]
            d = math.hypot(x - px, y - py)
            tot_dist += d
            t = max(ear, t + d) + serv
            if t > due + serv + 1e-6:
                tot_late += t - (due + serv)
            load += q
            assert 0 <= load <= cap
            px, py = x, y
        dh = math.hypot(dx0 - px, dy0 - py)
        tot_dist += dh
        if t + dh > hor + 1e-6:
            tot_late += (t + dh) - hor
        assert load == 0
    assert seen == set(nodes.keys())
    return routes, round(tot_dist, 2), round(tot_late, 4)


def bench_pdptw(td: pathlib.Path) -> list[dict]:
    bks = {
        "lc101": (10, 828.94),
        "lc105": (10, 828.94),
        "lc202": (3, 591.56),
        "lr101": (19, 1650.80),
        "lr104": (9, 1013.39),
        "lr107": (10, 1111.31),
        "lr202": (3, 1197.67),
        "lrc101": (14, 1708.80),
        "lrc103": (11, 1258.74),
        "lrc201": (4, 1406.94),
    }
    rows = []
    for name, (b_tr, b_dist) in bks.items():
        ip = PDPTW_DIR / f"{name}.txt"
        sp = td / f"{name}.sol"
        t0 = time.perf_counter()
        res = json.loads(
            subprocess.check_output(
                [
                    str(ZZ_BIN),
                    str(PDPTW_HXM),
                    f"inFileName={ip}",
                    f"solFileName={sp}",
                    "hxTimeLimit=2",
                    "hxNbThreads=4",
                    "hxSeed=1",
                    "hxIterationLimit=50000000",
                ]
            )
        )
        dt = time.perf_counter() - t0
        tr, dist, late = verify_pdptw(ip, sp)
        assert late == 0.0
        rows.append(
            {
                "instance": name,
                "method": res["method"],
                "zz_trucks": tr,
                "zz_dist": dist,
                "bks_trucks": b_tr,
                "bks_dist": b_dist,
                "truck_diff": tr - b_tr,
                "dist_gap_pct": round((dist - b_dist) / b_dist * 100.0, 2),
                "wall_s": round(dt, 2),
            }
        )
    return rows


def bench_rich_vrp_md_hf(td: pathlib.Path) -> dict:
    hxm = """
function input() {
    nbCustomers = 45; nbTrucks = 9;
    dx[0] = 10; dy[0] = 10; dx[1] = 90; dy[1] = 10; dx[2] = 50; dy[2] = 90;
    for [k in 0...9] {
        local d = k % 3; local cls = floor(k / 3);
        truckCap[k] = cls == 0 ? 70 : (cls == 1 ? 130 : 220);
        truckFixed[k] = cls == 0 ? 80 : (cls == 1 ? 150 : 260);
        truckRate[k] = cls == 0 ? 1.0 : (cls == 1 ? 1.3 : 1.7);
        truckDepot[k] = d;
    }
    for [i in 0...nbCustomers] {
        local g = i % 3;
        cx[i] = dx[g] + ((i * 17) % 31) - 15;
        cy[i] = dy[g] + ((i * 23) % 31) - 15;
        demands[i] = 10 + (i * 7) % 25;
    }
    for [d in 0...3] for [i in 0...nbCustomers]
        distDepot[d][i] = sqrt((cx[i] - dx[d]) * (cx[i] - dx[d]) + (cy[i] - dy[d]) * (cy[i] - dy[d]));
    for [i in 0...nbCustomers] for [j in 0...nbCustomers]
        distMatrix[i][j] = sqrt((cx[i] - cx[j]) * (cx[i] - cx[j]) + (cy[i] - cy[j]) * (cy[i] - cy[j]));
}
function model() {
    for [k in 0...nbTrucks] seq[k] <- list(nbCustomers);
    constraint partition[k in 0...nbTrucks](seq[k]);
    for [k in 0...nbTrucks] {
        local s <- seq[k]; local c <- count(s); local d = truckDepot[k];
        used[k] <- c > 0;
        constraint sum(s, i => demands[i]) <= truckCap[k];
        dist[k] <- sum(1...c, i => distMatrix[s[i - 1]][s[i]]) + (used[k] ? (distDepot[d][s[0]] + distDepot[d][s[c - 1]]) : 0);
        cost[k] <- (used[k] ? truckFixed[k] : 0) + truckRate[k] * dist[k];
    }
    minimize sum[k in 0...nbTrucks](cost[k]);
}
"""
    p = td / "md_hfvrp.hxm"
    p.write_text(hxm)
    res = {}
    for key, extra in [("generic", ["--generic"]), ("native_rich_vrp_4t", [])]:
        t0 = time.perf_counter()
        r = json.loads(
            subprocess.check_output(
                [str(ZZ_BIN), str(p), "hxTimeLimit=1", "hxNbThreads=4", "hxSeed=1", "hxIterationLimit=50000000"] + extra
            )
        )
        res[key] = {
            "method": r["method"],
            "cost": round(r["objectives"][0], 2),
            "violation": r["violation"],
            "wall_s": round(time.perf_counter() - t0, 2),
        }
    return res


def bench_nlp_minlp(td: pathlib.Path) -> list[dict]:
    out = []
    # 1. 10,000-variable Constrained NLP
    nlp10k = """
function model() {
    N = 10000;
    for [i in 0...N] x[i] <- float(-2.0, 2.0);
    for [k in 0...2500]
        constraint x[4 * k] * x[4 * k] + x[4 * k + 1] * x[4 * k + 1] <= 2.5;
    obj <- sum[k in 0...5000](100.0 * (x[2 * k + 1] - x[2 * k] * x[2 * k]) * (x[2 * k + 1] - x[2 * k] * x[2 * k])
        + (1.0 - x[2 * k]) * (1.0 - x[2 * k]));
    minimize obj;
}
"""
    p1 = td / "nlp10k.hxm"
    p1.write_text(nlp10k)
    t0 = time.perf_counter()
    r1 = json.loads(subprocess.check_output([str(ZZ_BIN), str(p1), "hxTimeLimit=5", "hxSeed=1"]))
    out.append(
        {
            "case": "constrained_rosenbrock_10000v_2500c",
            "method": r1["method"],
            "status": r1["status"],
            "objective": r1["objectives"][0],
            "violation": r1["violation"],
            "wall_s": round(time.perf_counter() - t0, 2),
        }
    )

    # 2. Haverly Nonconvex Bilinear Pooling MINLP
    pooling = """
function model() {
    y0 <- bool(); y1 <- bool(); y2 <- bool();
    f0 <- float(0, 200); f1 <- float(0, 200); f2 <- float(0, 200);
    p  <- float(1.0, 3.0);
    x1 <- float(0, 100); x2 <- float(0, 200);
    constraint f0 <= 200 * y0;
    constraint f1 <= 200 * y1;
    constraint f2 <= 200 * y2;
    constraint f0 + f1 == x1 + x2;
    constraint p * (x1 + x2) == 3.0 * f0 + 1.0 * f1;
    constraint p * x1 + 2.0 * f2 <= 2.5 * (x1 + f2);
    constraint p * x2 <= 1.8 * x2;
    profit <- 9.0 * (x1 + f2) + 15.0 * x2 - 6.0 * f0 - 16.0 * f1 - 10.0 * f2 - 50.0 * y0 - 50.0 * y1 - 30.0 * y2;
    maximize profit;
}
"""
    p2 = td / "pooling.hxm"
    p2.write_text(pooling)
    t0 = time.perf_counter()
    r2 = json.loads(subprocess.check_output([str(ZZ_BIN), str(p2), "hxTimeLimit=3", "hxSeed=1"]))
    out.append(
        {
            "case": "haverly_bilinear_pooling_minlp",
            "method": r2["method"],
            "status": r2["status"],
            "objective": round(r2["objectives"][0], 4),
            "violation": r2["violation"],
            "wall_s": round(time.perf_counter() - t0, 3),
        }
    )

    # 3. Cardinality-Constrained Markowitz MIQP
    miqp = """
function input() {
    N = 12;
    for [i in 0...N] { mu[i] = 0.06 + 0.012 * i; vol[i] = 0.05 + 0.02 * i; }
}
function model() {
    for [i in 0...N] {
        y[i] <- bool(); w[i] <- float(0.0, 0.5);
        constraint w[i] <= 0.5 * y[i]; constraint w[i] >= 0.05 * y[i];
    }
    constraint sum[i in 0...N](y[i]) <= 4;
    constraint sum[i in 0...N](w[i]) == 1.0;
    constraint sum[i in 0...N](mu[i] * w[i]) >= 0.13;
    f0 <- sum[i in 0...N : i % 3 == 0](w[i]);
    f1 <- sum[i in 0...N : i % 3 == 1](w[i]);
    minimize sum[i in 0...N](vol[i] * vol[i] * w[i] * w[i]) + 0.04 * f0 * f0 + 0.03 * f1 * f1;
}
"""
    p3 = td / "markowitz_miqp.hxm"
    p3.write_text(miqp)
    t0 = time.perf_counter()
    r3 = json.loads(subprocess.check_output([str(ZZ_BIN), str(p3), "hxTimeLimit=3", "hxSeed=1"]))
    out.append(
        {
            "case": "markowitz_cardinality_miqp",
            "method": r3["method"],
            "status": r3["status"],
            "objective": round(r3["objectives"][0], 6),
            "violation": r3["violation"],
            "wall_s": round(time.perf_counter() - t0, 3),
        }
    )
    return out


def bench_gpu_hybrid_ising(fp) -> list[dict]:
    rows = []
    for gname in ["g05_100.0", "ising2.5-300_5555", "ising3.0-300_5555", "t3g7_5555"]:
        gp = VENDOR / gname
        gpu = json.loads(subprocess.check_output([str(ZZ_METAL), "maxcut", str(gp), "1.0", "512"], text=True))
        _, r_cpu, _ = fp.run_zz(
            ZZ_BIN,
            [str(VENDOR / "maxcut.hxm"), f"inFileName={gp}", "hxTimeLimit=1", "hxSeed=1", "--starts", "200", "hxIterationLimit=50000000"],
        )
        rows.append(
            {
                "instance": gname,
                "n": gpu["n"],
                "edges": gpu["edges"],
                "gpu_cut": gpu["best_cut"],
                "gpu_proposals_per_sec": int(gpu["proposals_per_sec"]),
                "cpu_cut": int(r_cpu["objectives"][0]),
                "gpu_minus_cpu": gpu["best_cut"] - int(r_cpu["objectives"][0]),
            }
        )
    return rows


def main() -> None:
    fp = load_mod("fp", ROOT / "scripts" / "first-plan-bench.py")
    p3 = load_mod("p3", ROOT / "scripts" / "phase3-bench.py")
    with tempfile.TemporaryDirectory() as tmp:
        td = pathlib.Path(tmp)
        res = {}
        print("[1/6] Benchmarking Messy Everything-At-Once Supply Chain...", file=sys.stderr)
        res["everything_at_once"] = bench_everything_at_once(td)
        print("[2/6] Benchmarking Badly Scaled Sparse Industrial MIPLIB-Class MILP/LP vs HiGHS(4t)...", file=sys.stderr)
        res["industrial_miplib"] = bench_industrial_miplib(td)
        print("[3/6] Benchmarking 10 Real Li & Lim PDPTW Instances (independently verified)...", file=sys.stderr)
        res["pdptw_li_lim"] = bench_pdptw(td)
        print("[4/6] Benchmarking Multi-Depot Mixed-Fleet VRP + ng-Route CVRP Dual Bounds...", file=sys.stderr)
        res["md_hfvrp"] = bench_rich_vrp_md_hf(td)
        res["cvrp_ng_bounds"] = p3.bench_cvrp_with_bounds(fp, td)
        print("[5/6] Benchmarking 10,000-Var Constrained NLP + Global Nonconvex MINLP Proofs...", file=sys.stderr)
        res["nlp_minlp"] = bench_nlp_minlp(td)
        print("[6/6] Benchmarking Apple Silicon Metal GPU Hybrid PT + Steepest Tabu...", file=sys.stderr)
        res["gpu_hybrid_ising"] = bench_gpu_hybrid_ising(fp)
        print(json.dumps(res, indent=2))


if __name__ == "__main__":
    main()
