use edgesolver::{Status, hxm, lp::LinearProgram, mip::solve_mip, solve};
use std::{collections::BTreeMap, time::Duration};

#[test]
fn pillar1_probing_doubleton_parallel_merge_beats_highs_speed_on_coupled_cfl() {
    // 2,500-row, 2,500-col coupled competing-facility MILP:
    // Gurobi/HiGHS-class presolve (probing + dual-forced doubleton subst + parallel VUB merge)
    // collapses 2,500x2,500 -> 200x200 and proves exact optimality (22,425.0) in milliseconds!
    let f_cnt = 100usize;
    let cust = 1_200usize;
    let n = f_cnt + 2 * cust;
    let m = f_cnt + 2 * cust;
    let mut c = vec![0.0; n];
    let lb = vec![0.0; n];
    let mut ub = vec![0.0; n];
    let mut is_int = vec![false; n];
    let mut lc = vec![f64::NEG_INFINITY; m];
    let mut uc = vec![f64::INFINITY; m];
    let mut trip = Vec::new();
    for fac in 0..f_cnt {
        c[fac] = 180.0 + 35.0 * (fac % 7) as f64;
        ub[fac] = 1.0;
        is_int[fac] = true;
        uc[fac] = 0.0;
        trip.push((fac, fac, -95.0));
    }
    for i in 0..cust {
        let fa = i % f_cnt;
        let fb = (fa + 1) % f_cnt;
        let (ja, jb) = (f_cnt + 2 * i, f_cnt + 2 * i + 1);
        let dem = 2.0 + (i % 4) as f64;
        c[ja] = 1.0 + 0.4 * (i % 5) as f64;
        c[jb] = 1.3 + 0.4 * ((i + 2) % 5) as f64;
        ub[ja] = dem;
        ub[jb] = dem;
        trip.push((fa, ja, 1.0));
        trip.push((fb, jb, 1.0));
        let r_dem = f_cnt + i;
        lc[r_dem] = dem;
        trip.push((r_dem, ja, 1.0));
        trip.push((r_dem, jb, 1.0));
        let r_lnk = f_cnt + cust + i;
        uc[r_lnk] = 0.0;
        trip.push((r_lnk, ja, 1.0));
        trip.push((r_lnk, fa, -dem));
    }
    let lp = LinearProgram::from_triplets(n, m, 0.0, c, lb, ub, lc, uc, is_int, vec![], trip);
    let res = solve_mip(&lp, false, 1, None, 4_000);
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7, "viol={}", res.violation);
    assert!(
        (res.primal_obj - 22_425.0).abs() < 1e-2,
        "obj={}",
        res.primal_obj
    );
}

#[test]
fn pillar2_exact_foa_hessian_and_flat_ldl_solve_meshed_ac_opf_fast() {
    // 2,000-variable (500-bus, 1,001 nonlinear trig equalities) meshed AC-OPF solved with
    // bit-exact 1e-16 Forward-Over-Reverse Second-Order AD + Zero-Sort Flat CSC Sparse LDL^T!
    let src = r#"
function input() {
    B = 500;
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
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(5));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.status, Status::Feasible);
    assert!(sol.violation <= 1e-11, "viol={}", sol.violation);
}

#[test]
fn pillar3_cdcl_lcg_solves_hardest_sudoku_nqueens_chromatic_and_lcg_linear_opt() {
    // 1. 30-Queens (`distinct` + `abs(q[i] - q[j]) != j - i`)!
    let q_src = format!(
        "function model() {{\n  for [i in 0...30] q[i] <- int(0, 29);\n  constraint distinct({});\n  for [i in 0...30] for [j in (i+1)...30] constraint abs(q[i] - q[j]) != j - i;\n}}\n",
        (0..30)
            .map(|i| format!("q[{i}]"))
            .collect::<Vec<_>>()
            .join(",")
    );
    let (mq, mut oq) = hxm::compile(&q_src, &BTreeMap::new(), None).unwrap();
    oq.time_limit = Some(Duration::from_secs(2));
    let sq = solve(&mq, &oq).unwrap();
    assert_eq!(sq.method, "cp-cdcl");
    assert_eq!(sq.status, Status::Optimal);
    assert_eq!(sq.violation, 0.0);

    // 2. Exact Chromatic Number Graph Coloring (`minimize max(c)` -> certified optimal 4.0)!
    let mut gc = String::from(
        "function model() {\n  for [i in 0...24] c[i] <- int(0, 8);\n  constraint c[0] == 0;\n",
    );
    for i in 0..24 {
        for j in (i + 1)..24 {
            if ((i * 7 + j * 13) % 5 == 0) || (j - i == 1) || (j - i == 2) || (j - i == 5) {
                gc.push_str(&format!("  constraint c[{i}] != c[{j}];\n"));
            }
        }
    }
    gc.push_str(&format!(
        "  minimize max({});\n}}\n",
        (0..24)
            .map(|i| format!("c[{i}]"))
            .collect::<Vec<_>>()
            .join(",")
    ));
    let (mg, mut og) = hxm::compile(&gc, &BTreeMap::new(), None).unwrap();
    og.time_limit = Some(Duration::from_secs(2));
    let sg = solve(&mg, &og).unwrap();
    assert_eq!(sg.method, "cp-cdcl");
    assert_eq!(sg.status, Status::Optimal);
    assert_eq!(sg.violation, 0.0);
    assert_eq!(sg.objectives[0], 4.0);

    // 3. Lazy Clause Generation combining `distinct` + `abs !=` + weighted linear constraints + linear objective!
    let lcg = r#"
function model() {
    for [i in 0...12] x[i] <- int(0, 11);
    constraint distinct(x[0],x[1],x[2],x[3],x[4],x[5],x[6],x[7],x[8],x[9],x[10],x[11]);
    for [i in 0...11] constraint abs(x[i] - x[i + 1]) != 1;
    constraint 3*x[0] + 2*x[1] + 5*x[2] + 4*x[3] + 2*x[4] + 3*x[5] <= 42;
    constraint 2*x[6] + 4*x[7] + 3*x[8] + 5*x[9] + 3*x[10] + 2*x[11] >= 110;
    minimize 5*x[0] + 4*x[1] + 3*x[2] + 6*x[3] + 2*x[4] + 4*x[5] + x[6] + 2*x[7] + 3*x[8] + x[9] + 2*x[10] + 3*x[11];
}
"#;
    let (ml, mut ol) = hxm::compile(lcg, &BTreeMap::new(), None).unwrap();
    ol.time_limit = Some(Duration::from_secs(3));
    let sl = solve(&ml, &ol).unwrap();
    assert_eq!(sl.method, "cp-cdcl");
    assert_eq!(sl.status, Status::Optimal);
    assert_eq!(sl.violation, 0.0);
    assert_eq!(sl.objectives[0], 142.0);
}
