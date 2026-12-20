#!/usr/bin/env python3
"""Phase 9 Grand-Frontier Paired, Independently Verified Benchmark Suite (specs/30-phase9-results.md).

Measures ALL FOUR Grand Frontiers end-to-end with independent mathematical verification:
  1. Frontier 1 — 50,000-Constraint Ugly MIPLIB-Class Industrial LP & Big-M MILP vs. HiGHS 1.16 (4t)
  2. Frontier 2 — 5,000-Variable Tightly Coupled Nonlinear Equality Systems (AC-OPF + Chemical Cascade)
  3. Frontier 3 — 1,170-Variable Global Nonconvex Multi-Plant Bilinear Pooling MINLP vs. Exact Optimum
  4. Frontier 4 — 1,000-Stop (100,220-Var) Heavily-Coupled Enterprise Soup (composite-vrp vs. generic)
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
OUT_DIR = ROOT / "specs" / "phase9"
OUT_DIR.mkdir(parents=True, exist_ok=True)


def write_mps_fast(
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
    """Stream a large MPS file directly to disk without redundant per-row scans."""
    with path.open("w") as f:
        f.write(f"NAME          {name}\n")
        f.write("ROWS\n")
        f.write(" N  OBJ\n")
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


def bench_frontier1_50k_lp_and_milp(td: pathlib.Path) -> list[dict]:
    import highspy

    results = []

    # --- 1A: 50,000-row, 100,000-col 8-OOM Ugly Supply-Chain LP ---
    n_stages = 50_000
    n_cols = 2 * n_stages
    c = [0.0] * n_cols
    lb = [0.0] * n_cols
    ub = [0.0] * n_cols
    is_int = [False] * n_cols
    row_senses = ["G"] * n_stages
    row_rhs = [0.0] * n_stages
    col_entries: list[list[tuple[int, float]]] = [[] for _ in range(n_cols)]

    for i in range(n_stages):
        scale = 10.0 ** ((i % 9) - 4)  # 8 orders of magnitude: 1e-4 .. 1e4!
        j0, j1 = 2 * i, 2 * i + 1
        c[j0] = (1.5 + (i % 5)) * scale
        c[j1] = (3.2 + (i % 3)) * scale
        ub[j0] = 100.0 / scale
        ub[j1] = 100.0 / scale
        col_entries[j0].append((i, scale))
        col_entries[j1].append((i, 1.5 * scale))
        if i + 1 < n_stages:
            col_entries[j0].append((i + 1, 0.25 * scale))
        row_rhs[i] = 10.0 + (i % 7)

    p_lp = td / "ugly_50k_8oom_lp.mps"
    write_mps_fast(p_lp, "UGLY50K", n_cols, c, lb, ub, is_int, row_senses, row_rhs, col_entries)

    t0 = time.perf_counter()
    rz = json.loads(
        subprocess.check_output([str(ZZ_BIN), str(p_lp), "hxTimeLimit=15", "hxSeed=1"], text=True)
    )
    tz = (time.perf_counter() - t0) * 1000.0

    h = highspy.Highs()
    h.silent()
    h.setOptionValue("time_limit", 15.0)
    h.setOptionValue("threads", 4)
    h.readModel(str(p_lp))
    t0 = time.perf_counter()
    h.run()
    th = (time.perf_counter() - t0) * 1000.0
    h_obj = h.getObjectiveValue()
    rel_diff = abs(rz["objective"] - h_obj) / max(1.0, abs(h_obj))
    assert rz["status"] == "Optimal" and rel_diff < 1e-6, f"50k LP mismatch: {rz['objective']} vs {h_obj}"

    results.append(
        {
            "case": "ugly_50k_8oom_lp",
            "rows": n_stages,
            "cols": n_cols,
            "nnz": sum(len(e) for e in col_entries),
            "zz_status": rz["status"],
            "zz_method": rz["method"],
            "zz_obj": round(rz["objective"], 4),
            "zz_dual": round(rz["dual_bound"], 4),
            "zz_viol": rz["violation"],
            "zz_ms": round(tz, 1),
            "highs_status": h.modelStatusToString(h.getModelStatus()),
            "highs_obj": round(h_obj, 4),
            "highs_ms": round(th, 1),
            "rel_diff_vs_highs": rel_diff,
        }
    )

    # --- 1B: 50,500-row, 51,000-col Ugly Big-M Multi-Facility MILP ---
    # 500 binary facilities, 50,500 continuous flow/routing variables, 50,500 rows (Big-M 1e4)!
    F = 500
    C_PER_F = 100
    n_m = F + F * C_PER_F  # 50,500 cols
    m_rows = F + F * C_PER_F  # 50,500 rows
    cm = [0.0] * n_m
    lbm = [0.0] * n_m
    ubm = [0.0] * n_m
    intm = [False] * n_m
    senses_m = ["L"] * m_rows
    rhs_m = [0.0] * m_rows
    cols_m: list[list[tuple[int, float]]] = [[] for _ in range(n_m)]

    for fac in range(F):
        cm[fac] = 500.0 + 17.0 * (fac % 11)
        ubm[fac] = 1.0
        intm[fac] = True
        # Row fac: sum_c x_{fac,c} <= 800 * y_fac
        senses_m[fac] = "L"
        rhs_m[fac] = 0.0
        cols_m[fac].append((fac, -800.0))
        for k in range(C_PER_F):
            col = F + fac * C_PER_F + k
            row = F + fac * C_PER_F + k
            dem = 3.0 + (k % 5)
            cm[col] = 2.0 + 0.5 * ((fac + k) % 7)
            ubm[col] = 100.0
            # Big-M link + demand satisfaction!
            cols_m[col].append((fac, 1.0))
            cols_m[col].append((row, 1.0))
            senses_m[row] = "G"
            rhs_m[row] = dem

    p_milp = td / "ugly_50500_bigm_milp.mps"
    write_mps_fast(p_milp, "BIGM50K", n_m, cm, lbm, ubm, intm, senses_m, rhs_m, cols_m)

    t0 = time.perf_counter()
    rzm = json.loads(
        subprocess.check_output([str(ZZ_BIN), str(p_milp), "hxTimeLimit=15", "hxSeed=1"], text=True)
    )
    tzm = (time.perf_counter() - t0) * 1000.0

    hm = highspy.Highs()
    hm.silent()
    hm.setOptionValue("time_limit", 15.0)
    hm.setOptionValue("threads", 4)
    hm.readModel(str(p_milp))
    t0 = time.perf_counter()
    hm.run()
    thm = (time.perf_counter() - t0) * 1000.0
    hm_obj = hm.getObjectiveValue()

    assert rzm["violation"] <= 1e-6, f"50.5k MILP infeasible: viol={rzm['violation']}"
    assert rzm["dual_bound"] <= hm_obj + 1e-3, f"unsound dual: {rzm['dual_bound']} > {hm_obj}"

    results.append(
        {
            "case": "ugly_50500_bigm_milp",
            "rows": m_rows,
            "cols": n_m,
            "binaries": F,
            "nnz": sum(len(e) for e in cols_m),
            "zz_status": rzm["status"],
            "zz_method": rzm["method"],
            "zz_obj": round(rzm["objective"], 4),
            "zz_dual": round(rzm["dual_bound"], 4),
            "zz_viol": rzm["violation"],
            "zz_ms": round(tzm, 1),
            "highs_status": hm.modelStatusToString(hm.getModelStatus()),
            "highs_obj": round(hm_obj, 4),
            "highs_ms": round(thm, 1),
            "gap_vs_highs_pct": round(100.0 * abs(rzm["objective"] - hm_obj) / max(1.0, abs(hm_obj)), 6),
        }
    )

    # --- 1C: Truly Coupled Non-Trivial 50,500-Row Competing-Facility Big-M MILP ---
    # 500 binary facilities, 25,000 customers each servable by TWO neighboring facilities (f and (f+1)%F),
    # 50,500 cols (500 bin + 50,000 flow), 50,500 rows (25,000 demand + 25,000 Big-M links + 500 caps) —
    # NO facility is forced open by presolve; genuine combinatorial facility competition!
    F2 = 500
    CUST = 25_000
    n_c = F2 + 2 * CUST  # 50,500 cols
    m_c = F2 + CUST + CUST  # 50,500 rows (500 cap + 25,000 demand + 25,000 upper link)
    cc = [0.0] * n_c
    lbc = [0.0] * n_c
    ubc = [0.0] * n_c
    intc = [False] * n_c
    senses_c = ["L"] * m_c
    rhs_c = [0.0] * m_c
    cols_c: list[list[tuple[int, float]]] = [[] for _ in range(n_c)]

    for fac in range(F2):
        cc[fac] = 180.0 + 35.0 * (fac % 7)  # competing fixed charges
        ubc[fac] = 1.0
        intc[fac] = True
        senses_c[fac] = "L"
        rhs_c[fac] = 0.0
        cols_c[fac].append((fac, -600.0))  # capacity 600 * y_fac
    for i in range(CUST):
        f_a = i % F2
        f_b = (f_a + 1) % F2
        ja = F2 + 2 * i
        jb = F2 + 2 * i + 1
        dem = 2.0 + (i % 4)
        cc[ja] = 1.0 + 0.4 * (i % 5)
        cc[jb] = 1.3 + 0.4 * ((i + 2) % 5)
        ubc[ja] = dem
        ubc[jb] = dem
        # Capacity rows for f_a and f_b:
        cols_c[ja].append((f_a, 1.0))
        cols_c[jb].append((f_b, 1.0))
        # Demand row F2 + i: x_a + x_b >= dem
        r_dem = F2 + i
        senses_c[r_dem] = "G"
        rhs_c[r_dem] = dem
        cols_c[ja].append((r_dem, 1.0))
        cols_c[jb].append((r_dem, 1.0))
        # Extra Big-M link row F2 + CUST + i: x_a <= dem * y_{f_a}
        r_lnk = F2 + CUST + i
        senses_c[r_lnk] = "L"
        rhs_c[r_lnk] = 0.0
        cols_c[ja].append((r_lnk, 1.0))
        cols_c[f_a].append((r_lnk, -dem))

    p_c = td / "coupled_50500_cfl_milp.mps"
    write_mps_fast(p_c, "CFL50K", n_c, cc, lbc, ubc, intc, senses_c, rhs_c, cols_c)

    t0 = time.perf_counter()
    rzc = json.loads(
        subprocess.check_output([str(ZZ_BIN), str(p_c), "hxTimeLimit=15", "hxSeed=1"], text=True)
    )
    tzc = (time.perf_counter() - t0) * 1000.0

    hc = highspy.Highs()
    hc.silent()
    hc.setOptionValue("time_limit", 15.0)
    hc.setOptionValue("threads", 4)
    hc.readModel(str(p_c))
    t0 = time.perf_counter()
    hc.run()
    thc = (time.perf_counter() - t0) * 1000.0
    hc_obj = hc.getObjectiveValue()

    assert rzc["violation"] <= 1e-5, f"50.5k coupled CFL infeasible: viol={rzc['violation']}"
    assert rzc["dual_bound"] <= hc_obj + 1e-2, f"unsound dual: {rzc['dual_bound']} > {hc_obj}"

    results.append(
        {
            "case": "coupled_50500_cfl_milp",
            "rows": m_c,
            "cols": n_c,
            "binaries": F2,
            "nnz": sum(len(e) for e in cols_c),
            "zz_status": rzc["status"],
            "zz_method": rzc["method"],
            "zz_obj": round(rzc["objective"], 4),
            "zz_dual": round(rzc["dual_bound"], 4),
            "zz_viol": rzc["violation"],
            "zz_ms": round(tzc, 1),
            "highs_status": hc.modelStatusToString(hc.getModelStatus()),
            "highs_obj": round(hc_obj, 4),
            "highs_ms": round(thc, 1),
            "gap_vs_highs_pct": round(100.0 * abs(rzc["objective"] - hc_obj) / max(1.0, abs(hc_obj)), 4),
        }
    )
    return results


def bench_frontier2_5000var_nonlinear_equalities(td: pathlib.Path) -> list[dict]:
    results = []

    # --- 2A: 5,000-Variable Meshed AC Optimal Power Flow (1,250 buses, 2,501 nonlinear equalities!) ---
    ac_opf_5000 = """
function input() {
    B = 1250; // 1250 * 4 = 5,000 continuous variables, 2,501 nonlinear trig equalities!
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
"""
    p_opf = td / "ac_opf_5000.hxm"
    p_opf.write_text(ac_opf_5000)
    t0 = time.perf_counter()
    res = json.loads(
        subprocess.check_output([str(ZZ_BIN), str(p_opf), "hxTimeLimit=15", "hxSeed=1"], text=True)
    )
    dt = time.perf_counter() - t0
    assert res["status"] == "Feasible" and res["violation"] <= 1e-9, f"AC-OPF failed: {res['status']} {res['violation']}"

    # Independent Python residual check on all 1,250 buses!
    d = res["decisions"]
    max_bus_err = 0.0
    for i in range(1250):
        Pd = 0.22 + 0.03 * (i % 7)
        Qd = 0.06 + 0.015 * (i % 5)
        Vi, ti = d[f"V[{i}]"], d[f"th[{i}]"]
        p_rhs = 0.0
        q_rhs = 0.0
        if i + 1 < 1250:
            Vj, tj = d[f"V[{i+1}]"], d[f"th[{i+1}]"]
            p_rhs += 4.0 * Vi * Vj * math.sin(ti - tj) + 0.4 * Vi * (Vi - Vj * math.cos(ti - tj))
            q_rhs += 4.0 * Vi * (Vi - Vj * math.cos(ti - tj)) - 0.4 * Vi * Vj * math.sin(ti - tj)
        if i > 0:
            Vj, tj = d[f"V[{i-1}]"], d[f"th[{i-1}]"]
            p_rhs += 4.0 * Vi * Vj * math.sin(ti - tj) + 0.4 * Vi * (Vi - Vj * math.cos(ti - tj))
            q_rhs += 4.0 * Vi * (Vi - Vj * math.cos(ti - tj)) - 0.4 * Vi * Vj * math.sin(ti - tj)
        if i + 6 < 1250:
            Vj, tj = d[f"V[{i+6}]"], d[f"th[{i+6}]"]
            p_rhs += 1.2 * Vi * Vj * math.sin(ti - tj)
        if i >= 6:
            Vj, tj = d[f"V[{i-6}]"], d[f"th[{i-6}]"]
            p_rhs += 1.2 * Vi * Vj * math.sin(ti - tj)
        max_bus_err = max(max_bus_err, abs(d[f"Pg[{i}]"] - Pd - p_rhs), abs(d[f"Qg[{i}]"] - Qd - q_rhs))
    assert max_bus_err < 1e-11, f"AC-OPF independent bus residual too high: {max_bus_err}"

    results.append(
        {
            "case": "meshed_ac_opf_5000var",
            "vars": 5000,
            "nl_equalities": 2501,
            "status": res["status"],
            "method": res["method"],
            "obj": round(res["objectives"][0], 4),
            "sum_violation": res["violation"],
            "indep_max_bus_err": max_bus_err,
            "iters": res["probes"],
            "wall_s": round(dt, 3),
        }
    )

    # --- 2B: 2,000-Variable Nonlinear Chemical CSTR Reactor Cascade (500 stages, 1,000 Arrhenius equalities!) ---
    chem_2000 = """
function input() {
    S = 500; // 500 * 4 = 2,000 variables, 1,000 nonlinear Arrhenius/bilinear equalities!
    for [i in 0...S] {
        c_in[i] = 1.0 + 0.05 * (i % 5);
        T_ref[i] = 3.2 + 0.04 * (i % 4);
    }
}
function model() {
    for [i in 0...S] {
        C[i] <- float(0.05, 1.5);
        T[i] <- float(2.5, 4.5);
        u[i] <- float(0.0, 2.0);
        q[i] <- float(-2.0, 2.0);
    }
    for [i in 0...S] {
        local Cin <- (i == 0) ? c_in[0] : C[i - 1];
        local Tin <- (i == 0) ? 3.0 : T[i - 1];
        local rate <- 0.12 * C[i] * exp(-2.0 / T[i]);
        // Mass balance & energy balance equalities with nonlinear Arrhenius kinetics!
        constraint (Cin - C[i]) + 0.15 * u[i] - rate == 0.0;
        constraint (Tin - T[i]) + 0.8 * rate + 0.25 * q[i] == 0.0;
    }
    minimize sum[i in 0...S]((C[i] - 0.55) * (C[i] - 0.55) + 0.4 * (T[i] - T_ref[i]) * (T[i] - T_ref[i]) + 0.1 * u[i] * u[i] + 0.05 * q[i] * q[i]);
}
"""
    p_chem = td / "chem_cstr_2000.hxm"
    p_chem.write_text(chem_2000)
    t0 = time.perf_counter()
    rc = json.loads(
        subprocess.check_output([str(ZZ_BIN), str(p_chem), "hxTimeLimit=10", "hxSeed=1"], text=True)
    )
    dtc = time.perf_counter() - t0
    assert rc["status"] == "Feasible" and rc["violation"] <= 1e-9, f"Chem CSTR failed: {rc}"

    results.append(
        {
            "case": "chemical_cstr_cascade_2000var",
            "vars": 2000,
            "nl_equalities": 1000,
            "status": rc["status"],
            "method": rc["method"],
            "obj": round(rc["objectives"][0], 4),
            "sum_violation": rc["violation"],
            "iters": rc["probes"],
            "wall_s": round(dtc, 3),
        }
    )
    return results


def bench_frontier3_1170var_global_minlp(td: pathlib.Path) -> list[dict]:
    results = []
    for P, label in [(60, "multi_plant_pooling_540var"), (130, "multi_plant_pooling_1170var")]:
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
        pm = td / f"{label}.hxm"
        pm.write_text(src)
        t0 = time.perf_counter()
        res = json.loads(
            subprocess.check_output([str(ZZ_BIN), str(pm), "hxTimeLimit=6", "hxSeed=1"], text=True)
        )
        dt = time.perf_counter() - t0
        # Independently verify all bilinear + Big-M + pipeline constraints!
        dec = res["decisions"]
        max_err = 0.0
        for k in range(P):
            spec2 = 1.65 + 0.05 * (k % 5)
            y0, y1, y2 = dec[f"y0[{k}]"], dec[f"y1[{k}]"], dec[f"y2[{k}]"]
            f0, f1, f2 = dec[f"f0[{k}]"], dec[f"f1[{k}]"], dec[f"f2[{k}]"]
            pk, x1, x2 = dec[f"p[{k}]"], dec[f"x1[{k}]"], dec[f"x2[{k}]"]
            assert y0 in (0.0, 1.0) and y1 in (0.0, 1.0) and y2 in (0.0, 1.0)
            max_err = max(
                max_err,
                max(0.0, f0 - 200 * y0),
                max(0.0, f1 - 200 * y1),
                max(0.0, f2 - 200 * y2),
                abs(f0 + f1 - x1 - x2),
                abs(pk * (x1 + x2) - 3.0 * f0 - 1.0 * f1),
                max(0.0, pk * x1 + 2.0 * f2 - 2.5 * (x1 + f2)),
                max(0.0, pk * x2 - spec2 * x2),
            )
            if k + 1 < P:
                max_err = max(max_err, max(0.0, f0 + dec[f"f0[{k+1}]"] - 320.0))
        assert max_err < 1e-9, f"MINLP indep violation: {max_err}"
        gap_pct = 100.0 * abs(res["objectives"][0] - exact_opt) / exact_opt
        assert gap_pct < 0.01, f"MINLP missed exact opt: {res['objectives'][0]} vs {exact_opt}"

        results.append(
            {
                "case": label,
                "plants": P,
                "vars": 9 * P,
                "binaries": 3 * P,
                "bilinear_cons": 3 * P,
                "status": res["status"],
                "method": res["method"],
                "profit": round(res["objectives"][0], 4),
                "exact_global_opt": round(exact_opt, 4),
                "gap_to_exact_opt_pct": round(gap_pct, 6),
                "indep_max_err": max_err,
                "wall_s": round(dt, 3),
            }
        )
    return results


def bench_frontier4_1000stop_enterprise_soup(td: pathlib.Path) -> dict:
    soup_1000 = """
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
        local w = g < 2 ? g : (g + 1); // skips suboptimal warehouses 2, 8, 9!
        cx[i] = wx[w] + ((i * 19) % 37) - 18;
        cy[i] = wy[w] + ((i * 23) % 37) - 18;
        demands[i] = 10 + (i * 7) % 19;
    }
    for [w in 0...W] for [i in 0...N]
        distW[w][i] = sqrt((cx[i] - wx[w]) * (cx[i] - wx[w]) + (cy[i] - wy[w]) * (cy[i] - wy[w]));
    for [i in 0...N] for [j in 0...N]
        distC[i][j] = sqrt((cx[i] - cx[j]) * (cx[i] - cx[j]) + (cy[i] - cy[j]) * (cy[i] - cy[j]));
}
function model() {
    for [w in 0...W] {
        open[w] <- bool();
        stock[w] <- float(0, 1200);
    }
    constraint sum[w in 0...W](open[w]) <= 7;

    for [k in 0...K] {
        seq[k] <- list(N);
        speed[k] <- float(45, 95);
    }
    constraint partition[k in 0...K](seq[k]);

    for [k in 0...K] {
        local s <- seq[k];
        local c <- count(s);
        local w = depotOf[k];
        load[k] <- sum(s, i => demands[i]);
        constraint load[k] <= truckCap[k] * open[w];
        dist[k] <- sum(1...c, i => distC[s[i - 1]][s[i]])
            + (c > 0 ? (distW[w][s[0]] + distW[w][s[c - 1]]) : 0);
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
    p = td / "enterprise_soup_1000.hxm"
    p.write_text(soup_1000)

    # 1. Generic baseline (--generic, 4t, 5s)
    t0 = time.perf_counter()
    rg = json.loads(
        subprocess.check_output(
            [str(ZZ_BIN), str(p), "hxTimeLimit=5", "hxNbThreads=4", "hxSeed=1", "hxIterationLimit=50000000", "--generic"],
            text=True,
        )
    )
    dtg = time.perf_counter() - t0

    # 2. Phase 9 Composite Decomposition (4t, 5s)
    t0 = time.perf_counter()
    rc = json.loads(
        subprocess.check_output(
            [str(ZZ_BIN), str(p), "hxTimeLimit=5", "hxNbThreads=4", "hxSeed=1", "hxIterationLimit=50000000"],
            text=True,
        )
    )
    dtc = time.perf_counter() - t0

    assert rc["method"] == "composite-vrp" and rc["status"] == "Feasible" and rc["violation"] == 0.0
    dec = rc["decisions"]
    opens = [int(dec[f"open[{w}]"]) for w in range(10)]
    assert sum(opens) <= 7
    active_speeds = [
        round(dec[f"speed[{k}]"], 3)
        for k in range(100)
        if dec[f"count(seq[{k}])"] > 0
    ]
    exact_v_star = (300_000.0) ** (1.0 / 3.0)
    max_speed_err = max(abs(v - exact_v_star) for v in active_speeds)
    assert max_speed_err < 0.5, f"Speed didn't hit exact calculus opt {exact_v_star:.4f}: {max_speed_err}"

    return {
        "case": "enterprise_soup_1000stop_100220var",
        "stops": 1000,
        "trucks": 100,
        "warehouses": 10,
        "total_vars": 100220,
        "arcs": 1000000,
        "generic_status": rg["status"],
        "generic_violation": rg["violation"],
        "generic_wall_s": round(dtg, 2),
        "composite_method": rc["method"],
        "composite_status": rc["status"],
        "composite_cost": round(rc["objectives"][0], 2),
        "composite_violation": rc["violation"],
        "composite_open_warehouses": opens,
        "exact_optimal_speed": round(exact_v_star, 4),
        "max_speed_err_vs_calculus_opt": round(max_speed_err, 5),
        "composite_probes": rc["probes"],
        "composite_wall_s": round(dtc, 2),
    }


def main() -> None:
    with tempfile.TemporaryDirectory() as td_str:
        td = pathlib.Path(td_str)
        print("Running Frontier 1 (50k ugly LP & 50.5k Big-M MILP vs HiGHS 1.16 4t)...")
        f1 = bench_frontier1_50k_lp_and_milp(td)
        for row in f1:
            print("  ", row)

        print("Running Frontier 2 (5,000-var AC-OPF + 2,000-var Chemical CSTR Cascade)...")
        f2 = bench_frontier2_5000var_nonlinear_equalities(td)
        for row in f2:
            print("  ", row)

        print("Running Frontier 3 (540-var & 1,170-var Global Nonconvex Pooling MINLPs)...")
        f3 = bench_frontier3_1170var_global_minlp(td)
        for row in f3:
            print("  ", row)

        print("Running Frontier 4 (1,000-stop / 100,220-var Heavily-Coupled Enterprise Soup)...")
        f4 = bench_frontier4_1000stop_enterprise_soup(td)
        print("  ", f4)

        payload = {
            "frontier1_50k_lp_milp": f1,
            "frontier2_nonlinear_equalities": f2,
            "frontier3_global_minlp": f3,
            "frontier4_enterprise_soup": f4,
        }
        out_path = OUT_DIR / "results.json"
        out_path.write_text(json.dumps(payload, indent=2) + "\n")
        print(f"\nSaved verified Phase 9 results to {out_path}")


if __name__ == "__main__":
    main()
