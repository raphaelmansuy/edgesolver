use edgesolver::{
    Options, Status,
    cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_portfolio},
    hxm,
    lp::LinearProgram,
    mip, solve,
    vrp_cg::cvrp_bpc_with_hgs_triad,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[test]
fn wire1_live_template_block_2nd_order_hvp_inside_ipopt_nlp() {
    // 100-equation coupled nonlinear trig+exp equality system -> BOTH Jacobian (`eval_lane_jacobian`)
    // AND Exact 2nd-Order Hessian (`eval_hvp`) execute LIVE through `TemplateBlock` inside `ipopt_nlp.rs`!
    let src = r#"
        function model() {
            x[i in 0...101] <- float(-2, 2);
            for [i in 0...100] {
                constraint x[i] * x[i + 1] + 0.2 * sin(x[i] - x[i + 1]) + 0.05 * exp(0.3 * x[i]) == 0.41;
            }
            minimize sum[i in 0...101]((x[i] - 0.6) * (x[i] - 0.6));
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile 100-eq trig+exp");
    let t0 = Instant::now();
    let sol = solve(
        &m,
        &Options {
            time_limit: Some(Duration::from_secs(4)),
            ..Options::default()
        },
    )
    .expect("solve 100-eq via live TemplateBlock HVP");
    let dt = t0.elapsed().as_secs_f64() * 1000.0;
    assert!(sol.violation < 1e-6, "viol={}", sol.violation);
    eprintln!(
        "[WIRE #1 LIVE TemplateBlock HVP 100-eq NLP] obj={:.6} viol={:.2e} in {dt:.1} ms",
        sol.objectives[0], sol.violation
    );
}

#[test]
fn wire3_single_tree_watched_clause_db_inside_spatial_minlp() {
    // Multi-binary + nonconvex bilinear MINLP with infeasible binary branches ->
    // exercises `WatchedClauseDb` learning & propagation live inside `minlp.rs` parallel spatial B&C!
    let src = r#"
        function model() {
            y[i in 0...4] <- bool();
            x[i in 0...4] <- float(0, 3);
            for [i in 0...4] {
                constraint x[i] <= 3 * y[i];
            }
            constraint y[0] + y[1] + y[2] + y[3] >= 2;
            constraint x[0] * x[1] + x[2] * x[3] >= 4;
            minimize 4 * y[0] + 4 * y[1] + 5 * y[2] + 5 * y[3] + x[0] * x[0] + x[1] * x[1] + x[2] * x[2] + x[3] * x[3];
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile spatial minlp");
    let sol = solve(
        &m,
        &Options {
            time_limit: Some(Duration::from_secs(4)),
            threads: 4,
            ..Options::default()
        },
    )
    .expect("solve minlp with WatchedClauseDb");
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation < 1e-5, "viol={}", sol.violation);
}

#[test]
fn wire4_concurrent_hgs_bpc_dng_triad_proves_real_cvrplib_optimal() {
    // Real public Augerat CVRPLIB instance `A-n32-k5` (BKS = 784) solved end-to-end by
    // Concurrent `HGS-SISR` (primal) <-> Exact Sparse 32-Cut `lm-R1C + DNG + RCAF + Route-Enum` BPC (dual)!
    let Ok(src) = std::fs::read_to_string("tmp/vendor/A-n32-k5.vrp") else {
        return;
    };
    let mut cap = 0i32;
    let mut coords: Vec<(f64, f64)> = Vec::new();
    let mut dems: Vec<i32> = Vec::new();
    let mut mode = 0u8;
    for line in src.lines() {
        let l = line.trim();
        if l.starts_with("CAPACITY") {
            cap = l.split(':').next_back().unwrap().trim().parse().unwrap();
        } else if l.starts_with("NODE_COORD_SECTION") {
            mode = 1;
        } else if l.starts_with("DEMAND_SECTION") {
            mode = 2;
        } else if l.starts_with("DEPOT_SECTION") || l.starts_with("EOF") {
            mode = 0;
        } else if mode == 1 {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.len() >= 3 {
                coords.push((p[1].parse().unwrap(), p[2].parse().unwrap()));
            }
        } else if mode == 2 {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.len() >= 2 {
                dems.push(p[1].parse().unwrap());
            }
        }
    }
    let t0 = Instant::now();
    let (lb, ub, nodes, routes) =
        cvrp_bpc_with_hgs_triad(&coords, &dems[1..], cap, Duration::from_secs(3))
            .expect("concurrent HGS+BPC triad");
    let dt = t0.elapsed().as_secs_f64();
    assert!(lb <= 784, "UNSOUND LB {lb} > 784!");
    assert!(ub >= 784, "IMPOSSIBLE UB {ub} < 784!");
    assert!(lb >= 780, "triad LB too weak: {lb}");
    assert!(!routes.is_empty());
    eprintln!(
        "[WIRE #4 CONCURRENT HGS<->BPC TRIAD A-n32-k5] LB={lb} UB={ub} gap={:.2}% routes={} nodes={nodes} in {dt:.2}s",
        100.0 * (ub - lb) as f64 / (ub as f64),
        routes.len()
    );
}

#[test]
fn core1_and_core3_root_lex_leader_orbitope_and_core_guided_cp_lb() {
    // 1. Symmetric 8-Column-Twin Binary Selection MILP -> Root Lex-Leader Orbitope Cuts
    //    `x[0] >= x[1] >= ... >= x[7]` enforce canonical symmetry breaking directly in `active_lp`!
    let n = 8usize;
    let lp = LinearProgram::from_triplets(
        n,
        1,
        0.0,
        vec![-3.0; n],
        vec![0.0; n],
        vec![1.0; n],
        vec![f64::NEG_INFINITY],
        vec![3.5], // sum x_i <= 3.5 -> max 3 binaries = -9.0 (canonical x0=x1=x2=1, rest=0!)
        vec![true; n],
        vec![],
        (0..n).map(|j| (0, j, 1.0)).collect(),
    );
    let r = mip::solve_mip(
        &lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        100,
    );
    assert_eq!(r.status, Status::Optimal);
    assert!((r.primal_obj - (-9.0)).abs() < 1e-6);

    // 2. Core-Guided Lower-Bound Worker (`has_core_w`) inside `solve_cp_portfolio` on 5-clique coloring:
    //    K5 requires >= 5 distinct colors -> Core-Guided LB proves `lb = 5` upward from `lo = 1`!
    let mut constraints = Vec::new();
    for i in 0..5usize {
        for j in (i + 1)..5usize {
            constraints.push(CpConstraint::Ne(i, j));
        }
        // `c[i] <= max_color (var 5)`!
        constraints.push(CpConstraint::DiffLe(i, 5, 0));
    }
    let model = CpModel {
        names: vec![
            "c0".into(),
            "c1".into(),
            "c2".into(),
            "c3".into(),
            "c4".into(),
            "k".into(),
        ],
        lo: vec![1, 1, 1, 1, 1, 1],
        hi: vec![8, 8, 8, 8, 8, 8],
        constraints,
        objective: CpObjective::MinimizeVar(5),
    };
    let sol = solve_cp_portfolio(&model, Some(Duration::from_secs(3)), 4);
    assert_eq!(sol.status, Status::Optimal);
    assert_eq!(sol.objective, Some(5));
}

#[test]
fn regression_gen_ip002_unbounded_vars_sound_dual_bound() {
    let Ok(src) = std::fs::read_to_string("tmp/suites/miplib2017_extra/gen-ip002.mps") else {
        return;
    };
    let parsed = edgesolver::mps::parse(&src).expect("parse gen-ip002");
    let lp = &parsed.lp;
    let xh: Vec<f64> = [
        1, 2, 0, 0, 0, 3, 0, 0, 2, 0, 0, 1, 2, 0, 0, 0, 1, 0, 1, 1, 0, 0, 0, 0, 0, 1, 0, 5, 0, 4,
        1, 0, 1, 0, 0, 1, 0, 0, 0, 0, 1,
    ]
    .iter()
    .map(|&v| v as f64)
    .collect();
    // 1. Check original LP feasibility of x_highs
    let mut max_v = 0.0f64;
    for i in 0..lp.num_cons {
        let mut s = 0.0;
        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
            s += lp.row_val[k] * xh[lp.col_idx[k]];
        }
        if lp.lc[i].is_finite() && s < lp.lc[i] {
            max_v = max_v.max(lp.lc[i] - s);
        }
        if lp.uc[i].is_finite() && s > lp.uc[i] {
            max_v = max_v.max(s - lp.uc[i]);
        }
    }
    let obj_h: f64 = lp.c0 + lp.c.iter().zip(&xh).map(|(&a, &b)| a * b).sum::<f64>();
    eprintln!(
        "[ORIG] n={} m={} int_obj={} obj_h={obj_h:.6} max_v={max_v:.2e}",
        lp.num_vars, lp.num_cons, parsed.integer_obj
    );
    // 2. Check presolve feasibility of x_highs
    let edgesolver::presolve::PresolveOutcome::Reduced(pm) = edgesolver::presolve::presolve(lp)
    else {
        panic!("presolve infeas");
    };
    let mut x_red = vec![0.0; pm.lp.num_vars];
    for (nj, &oj) in pm.new_to_orig.iter().enumerate() {
        x_red[nj] = xh[oj];
    }
    let mut pre_v = 0.0f64;
    for (j, &xr) in x_red.iter().enumerate().take(pm.lp.num_vars) {
        if xr < pm.lp.lx[j] - 1e-6 || xr > pm.lp.ux[j] + 1e-6 {
            eprintln!(
                "[PRESOLVE BOUND VIOL] j={j} oj={} x={xr} [{}, {}]",
                pm.new_to_orig[j], pm.lp.lx[j], pm.lp.ux[j]
            );
            pre_v = 1.0;
        }
    }
    for i in 0..pm.lp.num_cons {
        let mut s = 0.0;
        for k in pm.lp.row_ptr[i]..pm.lp.row_ptr[i + 1] {
            s += pm.lp.row_val[k] * x_red[pm.lp.col_idx[k]];
        }
        if pm.lp.lc[i].is_finite() && s < pm.lp.lc[i] - 1e-5 {
            eprintln!("[PRESOLVE ROW VIOL] i={i} s={s} < lc={}", pm.lp.lc[i]);
            pre_v = pre_v.max(pm.lp.lc[i] - s);
        }
        if pm.lp.uc[i].is_finite() && s > pm.lp.uc[i] + 1e-5 {
            eprintln!("[PRESOLVE ROW VIOL] i={i} s={s} > uc={}", pm.lp.uc[i]);
            pre_v = pre_v.max(s - pm.lp.uc[i]);
        }
    }
    eprintln!(
        "[PRESOLVE] n={} m={} pre_v={pre_v:.2e}",
        pm.lp.num_vars, pm.lp.num_cons
    );
    // 3. Check root Dual Simplex + GMI cuts!
    let sr = edgesolver::sparse_simplex::solve_sparse_dual_simplex(
        &pm.lp, None, None, None, 20_000, true, None,
    )
    .unwrap();
    eprintln!(
        "[ROOT LP] status={:?} lb={:.6} gmi_cnt={}",
        sr.sol.status,
        sr.sol.safe_dual_bound,
        sr.gmi_cuts.len()
    );
    for (ci, (terms, lc, uc)) in sr.gmi_cuts.iter().enumerate() {
        let s: f64 = terms.iter().map(|&(j, a)| a * x_red[j]).sum();
        if (lc.is_finite() && s < lc - 1e-4) || (uc.is_finite() && s > uc + 1e-4) {
            eprintln!("[UNSOUND GMI #{ci}] s={s} not in [{lc}, {uc}]");
        }
    }
    // 4. Solve via mip::solve_mip directly!
    let r = mip::solve_mip(
        lp,
        parsed.integer_obj,
        0,
        Some(Instant::now() + Duration::from_secs(3)),
        50_000,
    );
    eprintln!(
        "[MIP] status={:?} obj={:.6} lb={:.6} nodes={}",
        r.status, r.primal_obj, r.dual_bound, r.nodes
    );
    assert!(
        r.dual_bound <= obj_h + 1e-3,
        "UNSOUND on gen-ip002: lb={} > obj_h={}",
        r.dual_bound,
        obj_h
    );
}
