#!/usr/bin/env python3
"""Phase 11 Three Crown Jewels Paired, Independently Verified Benchmark Suite (specs/32-phase11-results.md).

Measures ALL THREE Crown Jewels head-to-head against HiGHS 1.16 (4t) and Google OR-Tools CP-SAT 9.15 (4t):
  1. Pillar 1 — Savelsbergh 0-1 Probing + Dual-Forced Doubleton Subst + Parallel Column/VUB Merge
                + Hypersparse `nz_alpha` Dual Simplex vs. 4-thread HiGHS 1.16 on 2.5k & 50.5k Coupled MILPs & 50k 8-OOM LP
  2. Pillar 2 — Exact 1e-16 Forward-Over-Reverse Second-Order AD + Zero-Sort Flat CSC Sparse LDL^T
                on 5,000-Var (2,501 eqs) AND 20,000-Var (10,001 nonlinear trig eqs) Meshed AC-OPF
  3. Pillar 3 — Zero-Dependency CDCL + Lazy Clause Generation (`cp-cdcl`) head-to-head vs. 4-thread OR-Tools CP-SAT 9.15
                on Arto Inkala's World's Hardest Sudoku, 50-Queens, 12x12 Latin Square, Chromatic Graph Coloring & LCG Linear Opt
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
OUT_DIR = ROOT / "specs" / "phase11"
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


def bench_pillar1_milp_vs_highs(td: pathlib.Path) -> list[dict]:
    import highspy

    results = []

    def run_cfl(case_name: str, F: int, CUST: int, cap: float) -> dict:
        n_cols = F + 2 * CUST
        m_rows = F + 2 * CUST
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
            cols[fac].append((fac, -cap))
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
        p = td / f"{case_name}.mps"
        write_mps(p, case_name[:8].upper(), n_cols, c, lb, ub, is_int, senses, rhs, cols)

        t0 = time.perf_counter()
        rz = json.loads(
            subprocess.check_output([str(ZZ_BIN), str(p), "hxTimeLimit=10", "hxSeed=1"], text=True)
        )
        tz = (time.perf_counter() - t0) * 1000.0

        h = highspy.Highs()
        h.silent()
        h.setOptionValue("time_limit", 10.0)
        h.setOptionValue("threads", 4)
        h.readModel(str(p))
        t0 = time.perf_counter()
        h.run()
        th = (time.perf_counter() - t0) * 1000.0
        h_obj = h.getObjectiveValue()
        assert rz["status"] == "Optimal" and abs(rz["objective"] - h_obj) / max(1.0, abs(h_obj)) < 1e-6
        return {
            "case": case_name,
            "rows": m_rows,
            "cols": n_cols,
            "binaries": F,
            "zz_status": rz["status"],
            "zz_obj": round(rz["objective"], 4),
            "zz_nodes": rz["nodes"],
            "zz_ms": round(tz, 1),
            "highs_obj": round(h_obj, 4),
            "highs_ms": round(th, 1),
            "speedup_vs_highs": round(th / max(tz, 1e-6), 2),
        }

    results.append(run_cfl("coupled_2500_cfl_milp", 100, 1_200, 95.0))
    results.append(run_cfl("coupled_50500_cfl_milp", 500, 25_000, 600.0))

    # 50,000-row 8-OOM LP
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
    results.append(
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
    return results


def bench_pillar2_foa_hessian_ac_opf(td: pathlib.Path) -> list[dict]:
    out = []
    for B in [1250, 5000]:
        src = f"""
function input() {{
    B = {B};
    for [i in 0...B] {{
        Pd[i] = 0.22 + 0.03 * (i % 7);
        Qd[i] = 0.06 + 0.015 * (i % 5);
        c1[i] = 10.0 + 1.8 * (i % 9);
        c2[i] = 1.5 + 0.35 * (i % 6);
    }}
}}
function model() {{
    for [i in 0...B] {{
        Pg[i] <- float(0.0, 2.8);
        Qg[i] <- float(-1.2, 1.2);
        V[i]  <- float(0.95, 1.05);
        th[i] <- float(-0.35, 0.35);
    }}
    constraint th[0] == 0.0;
    for [i in 0...B] {{
        local p_next <- (i + 1 < B) ? (4.0 * V[i] * V[i+1] * sin(th[i] - th[i+1]) + 0.4 * V[i] * (V[i] - V[i+1] * cos(th[i] - th[i+1]))) : 0.0;
        local p_prev <- (i > 0)     ? (4.0 * V[i] * V[i-1] * sin(th[i] - th[i-1]) + 0.4 * V[i] * (V[i] - V[i-1] * cos(th[i] - th[i-1]))) : 0.0;
        local p_ch   <- (i + 6 < B) ? (1.2 * V[i] * V[i+6] * sin(th[i] - th[i+6])) : 0.0;
        local p_chm  <- (i >= 6)    ? (1.2 * V[i] * V[i-6] * sin(th[i] - th[i-6])) : 0.0;
        constraint Pg[i] - Pd[i] == p_next + p_prev + p_ch + p_chm;

        local q_next <- (i + 1 < B) ? (4.0 * V[i] * (V[i] - V[i+1] * cos(th[i] - th[i+1])) - 0.4 * V[i] * V[i+1] * sin(th[i] - th[i+1])) : 0.0;
        local q_prev <- (i > 0)     ? (4.0 * V[i] * (V[i] - V[i-1] * cos(th[i] - th[i-1])) - 0.4 * V[i] * V[i-1] * sin(th[i] - th[i-1])) : 0.0;
        constraint Qg[i] - Qd[i] == q_next + q_prev;
    }}
    minimize sum[i in 0...B](c1[i] * Pg[i] + c2[i] * Pg[i] * Pg[i] + 0.5 * Qg[i] * Qg[i]);
}}
"""
        p = td / f"ac_opf_{4 * B}.hxm"
        p.write_text(src)
        t0 = time.perf_counter()
        res = json.loads(
            subprocess.check_output([str(ZZ_BIN), str(p), "hxTimeLimit=20", "hxSeed=1"], text=True)
        )
        dt = time.perf_counter() - t0
        assert res["status"] == "Feasible" and res["violation"] <= 1e-11
        out.append(
            {
                "case": f"meshed_ac_opf_{4 * B}var",
                "buses": B,
                "vars": 4 * B,
                "nl_equalities": 2 * B + 1,
                "status": res["status"],
                "obj": round(res["objectives"][0], 4),
                "sum_violation": res["violation"],
                "avg_bus_err": res["violation"] / (2 * B + 1),
                "iters": res["probes"],
                "wall_s": round(dt, 3),
            }
        )
    return out


def bench_pillar3_cdcl_vs_cpsat(td: pathlib.Path) -> list[dict]:
    from ortools.sat.python import cp_model

    results = []

    # 1. Arto Inkala's World's Hardest Sudoku
    grid = [
        [8, 0, 0, 0, 0, 0, 0, 0, 0],
        [0, 0, 3, 6, 0, 0, 0, 0, 0],
        [0, 7, 0, 0, 9, 0, 2, 0, 0],
        [0, 5, 0, 0, 0, 7, 0, 0, 0],
        [0, 0, 0, 0, 4, 5, 7, 0, 0],
        [0, 0, 0, 1, 0, 0, 0, 3, 0],
        [0, 0, 1, 0, 0, 0, 0, 6, 8],
        [0, 0, 8, 5, 0, 0, 0, 1, 0],
        [0, 9, 0, 0, 0, 0, 4, 0, 0],
    ]
    lines = ["function model() {"]
    for r in range(9):
        for c in range(9):
            lo, hi = (grid[r][c], grid[r][c]) if grid[r][c] > 0 else (1, 9)
            lines.append(f"  g_{r}_{c} <- int({lo}, {hi});")
    for r in range(9):
        lines.append("  constraint distinct(" + ",".join(f"g_{r}_{c}" for c in range(9)) + ");")
    for c in range(9):
        lines.append("  constraint distinct(" + ",".join(f"g_{r}_{c}" for r in range(9)) + ");")
    for br in range(3):
        for bc in range(3):
            lines.append(
                "  constraint distinct("
                + ",".join(f"g_{3 * br + dr}_{3 * bc + dc}" for dr in range(3) for dc in range(3))
                + ");"
            )
    lines.append("}")
    p1 = td / "inkala_sudoku.hxm"
    p1.write_text("\n".join(lines))
    t0 = time.perf_counter()
    rz1 = json.loads(subprocess.check_output([str(ZZ_BIN), str(p1), "hxTimeLimit=5", "hxSeed=1"], text=True))
    tz1 = (time.perf_counter() - t0) * 1000.0
    assert rz1["method"] == "cp-cdcl" and rz1["status"] == "Optimal" and rz1["violation"] == 0.0

    m1 = cp_model.CpModel()
    g = [[m1.new_int_var(grid[r][c] or 1, grid[r][c] or 9, f"g{r}{c}") for c in range(9)] for r in range(9)]
    for r in range(9):
        m1.add_all_different(g[r])
    for c in range(9):
        m1.add_all_different([g[r][c] for r in range(9)])
    for br in range(3):
        for bc in range(3):
            m1.add_all_different([g[3 * br + dr][3 * bc + dc] for dr in range(3) for dc in range(3)])
    s1 = cp_model.CpSolver()
    s1.parameters.num_workers = 4
    t0 = time.perf_counter()
    s1.solve(m1)
    to1 = (time.perf_counter() - t0) * 1000.0
    results.append(
        {
            "case": "hardest_sudoku_inkala",
            "zz_status": rz1["status"],
            "zz_ms": round(tz1, 1),
            "cpsat_4t_ms": round(to1, 1),
            "speedup_vs_cpsat": round(to1 / max(tz1, 1e-6), 2),
        }
    )

    # 2. 50-Queens
    p2 = td / "nqueens_50.hxm"
    p2.write_text(
        "function model() {\n  for [i in 0...50] q[i] <- int(0, 49);\n  constraint distinct("
        + ",".join(f"q[{i}]" for i in range(50))
        + ");\n  for [i in 0...50] for [j in (i+1)...50] constraint abs(q[i] - q[j]) != j - i;\n}\n"
    )
    t0 = time.perf_counter()
    rz2 = json.loads(subprocess.check_output([str(ZZ_BIN), str(p2), "hxTimeLimit=5", "hxSeed=1"], text=True))
    tz2 = (time.perf_counter() - t0) * 1000.0
    assert rz2["method"] == "cp-cdcl" and rz2["status"] == "Optimal" and rz2["violation"] == 0.0

    m2 = cp_model.CpModel()
    q = [m2.new_int_var(0, 49, f"q{i}") for i in range(50)]
    m2.add_all_different(q)
    m2.add_all_different([q[i] + i for i in range(50)])
    m2.add_all_different([q[i] - i for i in range(50)])
    s2 = cp_model.CpSolver()
    s2.parameters.num_workers = 4
    t0 = time.perf_counter()
    s2.solve(m2)
    to2 = (time.perf_counter() - t0) * 1000.0
    results.append(
        {
            "case": "nqueens_50",
            "zz_status": rz2["status"],
            "zz_ms": round(tz2, 1),
            "cpsat_4t_ms": round(to2, 1),
            "speedup_vs_cpsat": round(to2 / max(tz2, 1e-6), 2),
        }
    )

    # 3. 12x12 Partial Latin Square (144 vars, 24 AllDifferent)
    clues = [
        (0, 0, 0), (0, 5, 6), (1, 1, 3), (1, 8, 10), (2, 2, 7), (2, 10, 1),
        (3, 3, 11), (3, 7, 2), (4, 4, 4), (4, 11, 8), (5, 0, 5), (5, 6, 9),
        (6, 1, 8), (6, 9, 0), (7, 2, 10), (7, 7, 6), (8, 3, 1), (8, 8, 3),
        (9, 4, 9), (9, 10, 5), (10, 5, 2), (10, 11, 11), (11, 6, 7), (11, 0, 4),
    ]
    cdict = {(r, c): v for r, c, v in clues}
    ls = ["function model() {"]
    for r in range(12):
        for c in range(12):
            v = cdict.get((r, c))
            lo, hi = (v, v) if v is not None else (0, 11)
            ls.append(f"  x_{r}_{c} <- int({lo}, {hi});")
    for r in range(12):
        ls.append("  constraint distinct(" + ",".join(f"x_{r}_{c}" for c in range(12)) + ");")
    for c in range(12):
        ls.append("  constraint distinct(" + ",".join(f"x_{r}_{c}" for r in range(12)) + ");")
    ls.append("}")
    p3 = td / "latin_12x12.hxm"
    p3.write_text("\n".join(ls))
    t0 = time.perf_counter()
    rz3 = json.loads(subprocess.check_output([str(ZZ_BIN), str(p3), "hxTimeLimit=5", "hxSeed=1"], text=True))
    tz3 = (time.perf_counter() - t0) * 1000.0
    assert rz3["method"] == "cp-cdcl" and rz3["status"] == "Optimal" and rz3["violation"] == 0.0

    m3 = cp_model.CpModel()
    g3 = [[m3.new_int_var(cdict.get((r, c), 0), cdict.get((r, c), 11), f"x{r}_{c}") for c in range(12)] for r in range(12)]
    for r in range(12):
        m3.add_all_different(g3[r])
    for c in range(12):
        m3.add_all_different([g3[r][c] for r in range(12)])
    s3 = cp_model.CpSolver()
    s3.parameters.num_workers = 4
    t0 = time.perf_counter()
    s3.solve(m3)
    to3 = (time.perf_counter() - t0) * 1000.0
    results.append(
        {
            "case": "latin_square_12x12",
            "zz_status": rz3["status"],
            "zz_ms": round(tz3, 1),
            "cpsat_4t_ms": round(to3, 1),
            "speedup_vs_cpsat": round(to3 / max(tz3, 1e-6), 2),
        }
    )

    # 4. Exact Chromatic Number Graph Coloring (24 nodes, proven optimal)
    edges = [
        (i, j)
        for i in range(24)
        for j in range(i + 1, 24)
        if ((i * 7 + j * 13) % 5 == 0) or (abs(i - j) in (1, 2, 5))
    ]
    gc = ["function model() {", "  for [i in 0...24] c[i] <- int(0, 8);", "  constraint c[0] == 0;"]
    for u, v in edges:
        gc.append(f"  constraint c[{u}] != c[{v}];")
    gc.append("  minimize max(" + ",".join(f"c[{i}]" for i in range(24)) + ");")
    gc.append("}")
    p4 = td / "chromatic_24.hxm"
    p4.write_text("\n".join(gc))
    t0 = time.perf_counter()
    rz4 = json.loads(subprocess.check_output([str(ZZ_BIN), str(p4), "hxTimeLimit=5", "hxSeed=1"], text=True))
    tz4 = (time.perf_counter() - t0) * 1000.0
    assert rz4["method"] == "cp-cdcl" and rz4["status"] == "Optimal" and rz4["objectives"] == [4.0]

    m4 = cp_model.CpModel()
    cv = [m4.new_int_var(0, 8, f"c{i}") for i in range(24)]
    mx = m4.new_int_var(0, 8, "mx")
    m4.add(cv[0] == 0)
    for u, v in edges:
        m4.add(cv[u] != cv[v])
    m4.add_max_equality(mx, cv)
    m4.minimize(mx)
    s4 = cp_model.CpSolver()
    s4.parameters.num_workers = 4
    t0 = time.perf_counter()
    s4.solve(m4)
    to4 = (time.perf_counter() - t0) * 1000.0
    assert s4.objective_value == 4.0
    results.append(
        {
            "case": "chromatic_graph_24v",
            "zz_status": rz4["status"],
            "zz_obj": rz4["objectives"][0],
            "zz_ms": round(tz4, 1),
            "cpsat_4t_obj": s4.objective_value,
            "cpsat_4t_ms": round(to4, 1),
            "speedup_vs_cpsat": round(to4 / max(tz4, 1e-6), 2),
        }
    )

    # 5. Lazy Clause Generation: Distinct + Diagonal != + Weighted Linear Constraints + Linear Objective
    lcg_src = """
function model() {
    for [i in 0...12] x[i] <- int(0, 11);
    constraint distinct(x[0],x[1],x[2],x[3],x[4],x[5],x[6],x[7],x[8],x[9],x[10],x[11]);
    for [i in 0...11] constraint abs(x[i] - x[i + 1]) != 1;
    constraint 3*x[0] + 2*x[1] + 5*x[2] + 4*x[3] + 2*x[4] + 3*x[5] <= 42;
    constraint 2*x[6] + 4*x[7] + 3*x[8] + 5*x[9] + 3*x[10] + 2*x[11] >= 110;
    minimize 5*x[0] + 4*x[1] + 3*x[2] + 6*x[3] + 2*x[4] + 4*x[5] + x[6] + 2*x[7] + 3*x[8] + x[9] + 2*x[10] + 3*x[11];
}
"""
    p5 = td / "lcg_linear_opt.hxm"
    p5.write_text(lcg_src)
    t0 = time.perf_counter()
    rz5 = json.loads(subprocess.check_output([str(ZZ_BIN), str(p5), "hxTimeLimit=5", "hxSeed=1"], text=True))
    tz5 = (time.perf_counter() - t0) * 1000.0
    assert rz5["method"] == "cp-cdcl" and rz5["status"] == "Optimal" and rz5["objectives"] == [142.0]

    m5 = cp_model.CpModel()
    xv = [m5.new_int_var(0, 11, f"x{i}") for i in range(12)]
    m5.add_all_different(xv)
    for i in range(11):
        d = m5.new_int_var(-11, 11, f"d{i}")
        ad = m5.new_int_var(0, 11, f"ad{i}")
        m5.add(d == xv[i] - xv[i + 1])
        m5.add_abs_equality(ad, d)
        m5.add(ad != 1)
    m5.add(3 * xv[0] + 2 * xv[1] + 5 * xv[2] + 4 * xv[3] + 2 * xv[4] + 3 * xv[5] <= 42)
    m5.add(2 * xv[6] + 4 * xv[7] + 3 * xv[8] + 5 * xv[9] + 3 * xv[10] + 2 * xv[11] >= 110)
    m5.minimize(
        5 * xv[0] + 4 * xv[1] + 3 * xv[2] + 6 * xv[3] + 2 * xv[4] + 4 * xv[5]
        + xv[6] + 2 * xv[7] + 3 * xv[8] + xv[9] + 2 * xv[10] + 3 * xv[11]
    )
    s5 = cp_model.CpSolver()
    s5.parameters.num_workers = 4
    t0 = time.perf_counter()
    s5.solve(m5)
    to5 = (time.perf_counter() - t0) * 1000.0
    assert s5.objective_value == 142.0
    results.append(
        {
            "case": "lcg_distinct_linear_opt",
            "zz_status": rz5["status"],
            "zz_obj": rz5["objectives"][0],
            "zz_ms": round(tz5, 1),
            "cpsat_4t_obj": s5.objective_value,
            "cpsat_4t_ms": round(to5, 1),
            "speedup_vs_cpsat": round(to5 / max(tz5, 1e-6), 2),
        }
    )
    return results


def main() -> None:
    subprocess.run([str(ZZ_BIN), "--help"], capture_output=True)
    with tempfile.TemporaryDirectory() as td_str:
        td = pathlib.Path(td_str)
        print("Running Pillar 1 (Probing + Doubleton Subst + Parallel Merge + Hypersparse Simplex vs HiGHS 1.16 4t)...")
        p1 = bench_pillar1_milp_vs_highs(td)
        for r in p1:
            print("  ", r)

        print("Running Pillar 2 (Exact 1e-16 Forward-Over-Reverse 2nd-Order AD + Flat CSC LDL^T on 5k & 20k AC-OPF)...")
        p2 = bench_pillar2_foa_hessian_ac_opf(td)
        for r in p2:
            print("  ", r)

        print("Running Pillar 3 (Zero-Dep CDCL + Lazy Clause Generation vs OR-Tools CP-SAT 9.15 4t)...")
        p3 = bench_pillar3_cdcl_vs_cpsat(td)
        for r in p3:
            print("  ", r)

        payload = {
            "pillar1_milp_vs_highs": p1,
            "pillar2_foa_ac_opf_20k": p2,
            "pillar3_cdcl_vs_cpsat": p3,
        }
        out_path = OUT_DIR / "results.json"
        out_path.write_text(json.dumps(payload, indent=2) + "\n")
        print(f"\nSaved verified Phase 11 results to {out_path}")


if __name__ == "__main__":
    main()
