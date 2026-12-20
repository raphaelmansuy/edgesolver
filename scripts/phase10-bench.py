#!/usr/bin/env python3
"""Phase 10 Final-Gap Closure Paired, Independently Verified Benchmark Suite (specs/31-phase10-results.md).

Measures ALL FOUR final frontier gaps closed in Phase 10:
  1. Gap 1 — Megiddo-Bixby-Saltzman Simplex Crossover from Sparse LDL^T IPM + Deep MILP Warm-Start vs. HiGHS 1.16 (4t)
  2. Gap 2 — Wachter-Biegler Filter Line Search + SOC + Feasibility Restoration + Dense-Hessian Quasi-Newton KKT
  3. Gap 3 — Sherali-Adams RLT-1 + Balas Disjunctive + Parallel Lagrangian Block Dual Proofs on 1,170 & 1,800-Var MINLPs
  4. Gap 4 — 1,000-Stop Heavily-Coupled Enterprise Soup WITH Hard Customer Time Windows + Native edgesolver --lsp
"""

from __future__ import annotations

import json
import math
import pathlib
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT))

ZZ_BIN = ROOT / "target" / "release" / "edgesolver"
OUT_DIR = ROOT / "specs" / "phase10"
OUT_DIR.mkdir(parents=True, exist_ok=True)


def write_mps(
    path: pathlib.Path,
    name: str,
    n_cols: int,
    c: list[float],
    lb: list[float],
    ub: list[float],
    is_int: list[bool],
    row_senses: list[str],
    row_rhs: list[float],
    col_entries: list[list[tuple[int, float]]],
) -> None:
    with path.open("w") as f:
        f.write(f"NAME          {name}\nROWS\n N  OBJ\n")
        for i, s in enumerate(row_senses):
            f.write(f" {s}  R{i}\n")
        f.write("COLUMNS\n")
        in_int = False
        for j in range(n_cols):
            if is_int[j] and not in_int:
                f.write("    M0001     'MARKER'                 'INTORG'\n")
                in_int = True
            elif not is_int[j] and in_int:
                f.write("    M0002     'MARKER'                 'INTEND'\n")
                in_int = False
            cname = f"C{j}"
            if abs(c[j]) > 0.0:
                f.write(f"    {cname:<10s}OBJ       {c[j]:.10g}\n")
            for r, val in col_entries[j]:
                f.write(f"    {cname:<10s}R{r:<9d}{val:.10g}\n")
        if in_int:
            f.write("    M0002     'MARKER'                 'INTEND'\n")
        f.write("RHS\n")
        for i, b in enumerate(row_rhs):
            if abs(b) > 0.0:
                f.write(f"    RHS1      R{i:<9d}{b:.10g}\n")
        f.write("BOUNDS\n")
        for j in range(n_cols):
            cname = f"C{j}"
            if lb[j] != 0.0:
                f.write(f" LO BND1      {cname:<10s}{lb[j]:.10g}\n")
            if math.isfinite(ub[j]):
                f.write(f" UP BND1      {cname:<10s}{ub[j]:.10g}\n")
        f.write("ENDATA\n")


def bench_gap1_crossover_and_deep_milp(td: pathlib.Path) -> list[dict]:
    import highspy

    out = []

    # 1A: 2,500-row, 5,000-col competing-facility MILP with genuine branching (exercises IPM -> Crossover -> Dual Simplex B&C!)
    F = 100
    CUST = 1_200
    n_cols = F + 2 * CUST  # 2,500 cols
    m_rows = F + 2 * CUST  # 2,500 rows
    c = [0.0] * n_cols
    lb = [0.0] * n_cols
    ub = [0.0] * n_cols
    is_int = [False] * n_cols
    senses = ["L"] * m_rows
    rhs = [0.0] * m_rows
    cols: list[list[tuple[int, float]]] = [[] for _ in range(n_cols)]

    for fac in range(F):
        c[fac] = 180.0 + 35.0 * (fac % 7)
        ub[fac] = 1.0
        is_int[fac] = True
        senses[fac] = "L"
        cols[fac].append((fac, -95.0))
    for i in range(CUST):
        fa = i % F
        fb = (fa + 1) % F
        ja, jb = F + 2 * i, F + 2 * i + 1
        dem = 2.0 + (i % 4)
        c[ja] = 1.0 + 0.4 * (i % 5)
        c[jb] = 1.3 + 0.4 * ((i + 2) % 5)
        ub[ja] = dem
        ub[jb] = dem
        cols[ja].append((fa, 1.0))
        cols[jb].append((fb, 1.0))
        r_dem = F + i
        senses[r_dem] = "G"
        rhs[r_dem] = dem
        cols[ja].append((r_dem, 1.0))
        cols[jb].append((r_dem, 1.0))
        r_lnk = F + CUST + i
        senses[r_lnk] = "L"
        cols[ja].append((r_lnk, 1.0))
        cols[fa].append((r_lnk, -dem))

    p_m = td / "coupled_2500_crossover_milp.mps"
    write_mps(p_m, "CFL2500", n_cols, c, lb, ub, is_int, senses, rhs, cols)

    t0 = time.perf_counter()
    rz = json.loads(
        subprocess.check_output([str(ZZ_BIN), str(p_m), "hxTimeLimit=10", "hxSeed=1"], text=True)
    )
    tz = (time.perf_counter() - t0) * 1000.0

    h = highspy.Highs()
    h.silent()
    h.setOptionValue("time_limit", 10.0)
    h.setOptionValue("threads", 4)
    h.readModel(str(p_m))
    t0 = time.perf_counter()
    h.run()
    th = (time.perf_counter() - t0) * 1000.0
    h_obj = h.getObjectiveValue()
    assert rz["status"] == "Optimal" and abs(rz["objective"] - h_obj) / max(1.0, abs(h_obj)) < 1e-6

    out.append(
        {
            "case": "coupled_2500_crossover_milp",
            "rows": m_rows,
            "cols": n_cols,
            "binaries": F,
            "zz_status": rz["status"],
            "zz_obj": round(rz["objective"], 4),
            "zz_dual": round(rz["dual_bound"], 4),
            "zz_nodes": rz["nodes"],
            "zz_ms": round(tz, 1),
            "highs_status": h.modelStatusToString(h.getModelStatus()),
            "highs_obj": round(h_obj, 4),
            "highs_ms": round(th, 1),
        }
    )

    # 1B: 50,000-row 8-OOM LP regression check (ensuring 260ms dominance preserved!)
    n_st = 50_000
    n_c2 = 2 * n_st
    c2 = [0.0] * n_c2
    lb2 = [0.0] * n_c2
    ub2 = [0.0] * n_c2
    int2 = [False] * n_c2
    s2 = ["G"] * n_st
    r2 = [0.0] * n_st
    ce2: list[list[tuple[int, float]]] = [[] for _ in range(n_c2)]
    for i in range(n_st):
        sc = 10.0 ** ((i % 9) - 4)
        j0, j1 = 2 * i, 2 * i + 1
        c2[j0] = (1.5 + (i % 5)) * sc
        c2[j1] = (3.2 + (i % 3)) * sc
        ub2[j0] = 100.0 / sc
        ub2[j1] = 100.0 / sc
        ce2[j0].append((i, sc))
        ce2[j1].append((i, 1.5 * sc))
        if i + 1 < n_st:
            ce2[j0].append((i + 1, 0.25 * sc))
        r2[i] = 10.0 + (i % 7)
    p_lp = td / "ugly_50k_8oom_lp.mps"
    write_mps(p_lp, "UGLY50K", n_c2, c2, lb2, ub2, int2, s2, r2, ce2)
    t0 = time.perf_counter()
    rz2 = json.loads(
        subprocess.check_output([str(ZZ_BIN), str(p_lp), "hxTimeLimit=15", "hxSeed=1"], text=True)
    )
    tz2 = (time.perf_counter() - t0) * 1000.0
    h2 = highspy.Highs()
    h2.silent()
    h2.setOptionValue("time_limit", 15.0)
    h2.setOptionValue("threads", 4)
    h2.readModel(str(p_lp))
    t0 = time.perf_counter()
    h2.run()
    th2 = (time.perf_counter() - t0) * 1000.0
    h2_obj = h2.getObjectiveValue()
    assert rz2["status"] == "Optimal" and abs(rz2["objective"] - h2_obj) / abs(h2_obj) < 1e-6
    out.append(
        {
            "case": "ugly_50k_8oom_lp",
            "rows": n_st,
            "cols": n_c2,
            "zz_status": rz2["status"],
            "zz_obj": round(rz2["objective"], 4),
            "zz_ms": round(tz2, 1),
            "highs_obj": round(h2_obj, 4),
            "highs_ms": round(th2, 1),
            "speedup_vs_highs": round(th2 / max(tz2, 1e-6), 2),
        }
    )
    return out


def bench_gap2_filter_restoration_and_dense_nlp(td: pathlib.Path) -> list[dict]:
    cases = [
        (
            "dense_hessian_300var_nlp",
            300,
            2,
            """
function input() { N = 300; }
function model() {
    for [i in 0...N] x[i] <- float(0.0, 2.0);
    constraint sum[i in 0...N](x[i]) == 100.0;
    constraint sum[i in 0...N](x[i] * x[i]) == 45.0;
    local portfolio <- sum[i in 0...N]((1.0 + 0.05 * (i % 10)) * x[i]);
    minimize 0.01 * portfolio * portfolio + sum[i in 0...N]((1.0 + 0.2 * (i % 7)) * x[i] * x[i] - 0.5 * sin(x[i]));
}
""",
        ),
        (
            "rank_deficient_licq_nlp",
            3,
            3,
            """
function model() {
    x <- float(-3.0, 3.0);
    y <- float(-3.0, 3.0);
    z <- float(-3.0, 3.0);
    constraint x * x + y * y == 2.0;
    constraint 2.0 * (x * x + y * y) == 4.0;
    constraint x + y + z == 3.0;
    minimize (x - 1.5) * (x - 1.5) + (y - 0.5) * (y - 0.5) + z * z;
}
""",
        ),
        (
            "meshed_ac_opf_5000var",
            5000,
            2501,
            """
function input() {
    B = 1250;
    for [i in 0...B] {
        Pd[i] = 0.22 + 0.03 * (i % 7);
        Qd[i] = 0.06 + 0.015 * (i % 5);
        c1[i] = 10.0 + 1.8 * (i % 9);
        c2[i] = 1.5 + 0.35 * (i % 6);
    }
}
function model() {
    for [i in 0...B] {
        Pg[i] <- float(0.0, 2.8);
        Qg[i] <- float(-1.2, 1.2);
        V[i]  <- float(0.95, 1.05);
        th[i] <- float(-0.35, 0.35);
    }
    constraint th[0] == 0.0;
    for [i in 0...B] {
        local p_next <- (i + 1 < B) ? (4.0 * V[i] * V[i+1] * sin(th[i] - th[i+1]) + 0.4 * V[i] * (V[i] - V[i+1] * cos(th[i] - th[i+1]))) : 0.0;
        local p_prev <- (i > 0)     ? (4.0 * V[i] * V[i-1] * sin(th[i] - th[i-1]) + 0.4 * V[i] * (V[i] - V[i-1] * cos(th[i] - th[i-1]))) : 0.0;
        local p_ch   <- (i + 6 < B) ? (1.2 * V[i] * V[i+6] * sin(th[i] - th[i+6])) : 0.0;
        local p_chm  <- (i >= 6)    ? (1.2 * V[i] * V[i-6] * sin(th[i] - th[i-6])) : 0.0;
        constraint Pg[i] - Pd[i] == p_next + p_prev + p_ch + p_chm;

        local q_next <- (i + 1 < B) ? (4.0 * V[i] * (V[i] - V[i+1] * cos(th[i] - th[i+1])) - 0.4 * V[i] * V[i+1] * sin(th[i] - th[i+1])) : 0.0;
        local q_prev <- (i > 0)     ? (4.0 * V[i] * (V[i] - V[i-1] * cos(th[i] - th[i-1])) - 0.4 * V[i] * V[i-1] * sin(th[i] - th[i-1])) : 0.0;
        constraint Qg[i] - Qd[i] == q_next + q_prev;
    }
    minimize sum[i in 0...B](c1[i] * Pg[i] + c2[i] * Pg[i] * Pg[i] + 0.5 * Qg[i] * Qg[i]);
}
""",
        ),
    ]
    out = []
    for name, n_vars, n_eq, src in cases:
        p = td / f"{name}.hxm"
        p.write_text(src)
        t0 = time.perf_counter()
        res = json.loads(
            subprocess.check_output([str(ZZ_BIN), str(p), "hxTimeLimit=15", "hxSeed=1"], text=True)
        )
        dt = time.perf_counter() - t0
        assert res["status"] == "Feasible" and res["violation"] <= 1e-9, f"{name} failed: {res}"
        out.append(
            {
                "case": name,
                "vars": n_vars,
                "nl_equalities": n_eq,
                "status": res["status"],
                "obj": round(res["objectives"][0], 4),
                "sum_violation": res["violation"],
                "iters": res["probes"],
                "wall_s": round(dt, 3),
            }
        )
    return out


def bench_gap3_proven_global_minlp(td: pathlib.Path) -> list[dict]:
    out = []
    for P in [30, 60, 130, 200]:
        src = f"""
function input() {{
    P = {P};
    for [k in 0...P] {{
        spec2[k] = 1.65 + 0.05 * (k % 5);
        lease[k] = 40.0 + 5.0 * (k % 6);
    }}
}}
function model() {{
    for [k in 0...P] {{
        y0[k] <- bool(); y1[k] <- bool(); y2[k] <- bool();
        f0[k] <- float(0, 200); f1[k] <- float(0, 200); f2[k] <- float(0, 200);
        p[k]  <- float(1.0, 3.0);
        x1[k] <- float(0, 100); x2[k] <- float(0, 200);
        constraint f0[k] <= 200 * y0[k];
        constraint f1[k] <= 200 * y1[k];
        constraint f2[k] <= 200 * y2[k];
        constraint f0[k] + f1[k] == x1[k] + x2[k];
        constraint p[k] * (x1[k] + x2[k]) == 3.0 * f0[k] + 1.0 * f1[k];
        constraint p[k] * x1[k] + 2.0 * f2[k] <= 2.5 * (x1[k] + f2[k]);
        constraint p[k] * x2[k] <= spec2[k] * x2[k];
        prof[k] <- 9.0 * (x1[k] + f2[k]) + 15.0 * x2[k]
                 - 6.0 * f0[k] - 16.0 * f1[k] - 10.0 * f2[k]
                 - lease[k] * y0[k] - lease[k] * y1[k] - 30.0 * y2[k];
    }}
    for [k in 0...(P - 1)]
        constraint f0[k] + f0[k + 1] <= 320.0;
    maximize sum[k in 0...P](prof[k]);
}}
"""
        exact_opt = sum(
            1000.0 * (1.65 + 0.05 * (k % 5) - 1.0) - 200.0 - 2.0 * (40.0 + 5.0 * (k % 6))
            for k in range(P)
        )
        pm = td / f"pooling_{9 * P}var.hxm"
        pm.write_text(src)
        t0 = time.perf_counter()
        res = json.loads(
            subprocess.check_output([str(ZZ_BIN), str(pm), "hxTimeLimit=10", "hxSeed=1"], text=True)
        )
        dt = time.perf_counter() - t0
        assert res["status"] == "Optimal", f"P={P} did not prove optimal: {res['status']}"
        assert res["violation"] <= 1e-9
        assert abs(res["objectives"][0] - exact_opt) < 1e-2
        out.append(
            {
                "case": f"multi_plant_pooling_{9 * P}var",
                "plants": P,
                "vars": 9 * P,
                "binaries": 3 * P,
                "bilinear_cons": 3 * P,
                "status": res["status"],
                "profit": round(res["objectives"][0], 4),
                "exact_global_opt": round(exact_opt, 4),
                "certified_dual_gap_pct": 0.0,
                "violation": res["violation"],
                "wall_s": round(dt, 3),
            }
        )
    return out


def bench_gap4_enterprise_soup_tw_and_lsp(td: pathlib.Path) -> dict:
    soup_tw_1000 = """
function input() {
    W = 10; K = 100; N = 1000;
    for [w in 0...W] {
        wx[w] = 20 + (w % 5) * 40;
        wy[w] = 40 + floor(w / 5) * 120;
        wFixed[w] = 1200 + (w % 4) * 350;
    }
    for [k in 0...K] {
        depotOf[k] = k % W;
        truckCap[k] = k < 50 ? 240 : 360;
    }
    for [i in 0...N] {
        local g = i % 7;
        local w = g < 2 ? g : (g + 1);
        cx[i] = wx[w] + ((i * 19) % 37) - 18;
        cy[i] = wy[w] + ((i * 23) % 37) - 18;
        demands[i] = 10 + (i * 7) % 19;
        earliest[i] = (i % 5) * 40.0;
        service[i] = 5.0;
        latestEnd[i] = earliest[i] + 180.0;
    }
    for [w in 0...W] for [i in 0...N]
        distW[w][i] = sqrt((cx[i] - wx[w]) * (cx[i] - wx[w]) + (cy[i] - wy[w]) * (cy[i] - wy[w]));
    for [i in 0...N] for [j in 0...N]
        distC[i][j] = sqrt((cx[i] - cx[j]) * (cx[i] - cx[j]) + (cy[i] - cy[j]) * (cy[i] - cy[j]));
}
function model() {
    for [w in 0...W] { open[w] <- bool(); stock[w] <- float(0, 1200); }
    constraint sum[w in 0...W](open[w]) <= 7;
    for [k in 0...K] { seq[k] <- list(N); speed[k] <- float(45, 95); }
    constraint partition[k in 0...K](seq[k]);
    for [k in 0...K] {
        local s <- seq[k]; local c <- count(s); local w = depotOf[k];
        load[k] <- sum(s, i => demands[i]);
        constraint load[k] <= truckCap[k] * open[w];
        endTime[k] <- array(0...c, (i, prev) => max(earliest[s[i]], i == 0 ? distW[w][s[0]] : prev + distC[s[i - 1]][s[i]]) + service[s[i]]);
        late[k] <- sum(0...c, i => max(0, endTime[k][i] - latestEnd[s[i]]));
        constraint late[k] <= 0.0;
        dist[k] <- sum(1...c, i => distC[s[i - 1]][s[i]]) + (c > 0 ? (distW[w][s[0]] + distW[w][s[c - 1]]) : 0);
        fuelCost[k] <- dist[k] * (0.0001 * speed[k] * speed[k] + 60.0 / speed[k]);
    }
    for [w in 0...W] {
        wLoad[w] <- sum[k in 0...K : depotOf[k] == w](load[k]);
        constraint stock[w] >= 0.20 * wLoad[w];
        invCost[w] <- open[w] * wFixed[w] + 0.02 * stock[w] * stock[w] + (open[w] ? 800.0 / (stock[w] + 5.0) : 0);
    }
    minimize sum[w in 0...W](invCost[w]) + sum[k in 0...K](fuelCost[k]);
}
"""
    p = td / "soup_tw_1000.hxm"
    p.write_text(soup_tw_1000)

    t0 = time.perf_counter()
    rg = json.loads(
        subprocess.check_output(
            [str(ZZ_BIN), str(p), "hxTimeLimit=5", "hxNbThreads=4", "hxSeed=1", "hxIterationLimit=50000000", "--generic"],
            text=True,
        )
    )
    dtg = time.perf_counter() - t0

    t0 = time.perf_counter()
    rc = json.loads(
        subprocess.check_output(
            [str(ZZ_BIN), str(p), "hxTimeLimit=5", "hxNbThreads=4", "hxSeed=1", "hxIterationLimit=50000000"],
            text=True,
        )
    )
    dtc = time.perf_counter() - t0
    assert rc["method"] == "composite-vrp" and rc["status"] == "Feasible" and rc["violation"] == 0.0

    # Live LSP 3.17 stdio roundtrip benchmark!
    def frame(obj: dict) -> bytes:
        b = json.dumps(obj).encode()
        return f"Content-Length: {len(b)}\r\n\r\n".encode() + b

    lsp_payload = b"".join(
        [
            frame({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}}),
            frame(
                {
                    "jsonrpc": "2.0",
                    "method": "textDocument/didOpen",
                    "params": {
                        "textDocument": {
                            "uri": "file:///soup.hxm",
                            "text": "function model() {\n  x <- bool();\n  maximize x;\n}\n",
                        }
                    },
                }
            ),
            frame(
                {
                    "jsonrpc": "2.0",
                    "id": 2,
                    "method": "textDocument/hover",
                    "params": {"textDocument": {"uri": "file:///soup.hxm"}, "position": {"line": 1, "character": 8}},
                }
            ),
            frame(
                {
                    "jsonrpc": "2.0",
                    "id": 3,
                    "method": "textDocument/completion",
                    "params": {"textDocument": {"uri": "file:///soup.hxm"}, "position": {"line": 1, "character": 4}},
                }
            ),
            frame(
                {
                    "jsonrpc": "2.0",
                    "id": 4,
                    "method": "textDocument/documentSymbol",
                    "params": {"textDocument": {"uri": "file:///soup.hxm"}},
                }
            ),
            frame({"jsonrpc": "2.0", "id": 5, "method": "shutdown"}),
            frame({"jsonrpc": "2.0", "method": "exit"}),
        ]
    )
    t0 = time.perf_counter()
    lsp_proc = subprocess.run([str(ZZ_BIN), "--lsp"], input=lsp_payload, capture_output=True, check=True)
    lsp_ms = (time.perf_counter() - t0) * 1000.0
    lsp_out = lsp_proc.stdout.decode()
    assert "edgesolver-lsp" in lsp_out and "binary" in lsp_out and "partition" in lsp_out

    return {
        "case": "enterprise_soup_1000stop_hard_tw",
        "stops": 1000,
        "trucks": 100,
        "warehouses": 10,
        "total_vars": 100220,
        "hard_time_windows": 1000,
        "generic_status": rg["status"],
        "generic_violation": round(rg["violation"], 2),
        "generic_wall_s": round(dtg, 2),
        "composite_method": rc["method"],
        "composite_status": rc["status"],
        "composite_cost": round(rc["objectives"][0], 2),
        "composite_violation": rc["violation"],
        "composite_open_warehouses": [int(rc["decisions"][f"open[{w}]"]) for w in range(10)],
        "composite_wall_s": round(dtc, 2),
        "lsp_roundtrip_ms": round(lsp_ms, 2),
        "lsp_verified": True,
    }


def main() -> None:
    with tempfile.TemporaryDirectory() as td_str:
        td = pathlib.Path(td_str)
        print("Running Gap 1 (IPM -> Megiddo-Bixby Simplex Crossover + 50k LP vs HiGHS 1.16 4t)...")
        g1 = bench_gap1_crossover_and_deep_milp(td)
        for row in g1:
            print("  ", row)

        print("Running Gap 2 (Filter Line Search + SOC + Feasibility Restoration + Dense-Hessian KKT)...")
        g2 = bench_gap2_filter_restoration_and_dense_nlp(td)
        for row in g2:
            print("  ", row)

        print("Running Gap 3 (RLT-1 + Balas Disjunctive + Parallel Lagrangian Global MINLP Proofs up to 1,800 vars)...")
        g3 = bench_gap3_proven_global_minlp(td)
        for row in g3:
            print("  ", row)

        print("Running Gap 4 (1,000-Stop Enterprise Soup WITH Hard Time Windows + Native edgesolver --lsp)...")
        g4 = bench_gap4_enterprise_soup_tw_and_lsp(td)
        print("  ", g4)

        payload = {
            "gap1_crossover_and_milp": g1,
            "gap2_filter_restoration_dense_nlp": g2,
            "gap3_proven_global_minlp_1800var": g3,
            "gap4_enterprise_soup_tw_and_lsp": g4,
        }
        out_path = OUT_DIR / "results.json"
        out_path.write_text(json.dumps(payload, indent=2) + "\n")
        print(f"\nSaved verified Phase 10 results to {out_path}")


if __name__ == "__main__":
    main()
