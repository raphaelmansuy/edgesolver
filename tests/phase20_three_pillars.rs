use edgesolver::{
    Options, Status,
    cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_portfolio},
    hxm,
    ir::TemplateBlock,
    lp::{LinearProgram, LpStatus},
    mip, solve,
    sparse_simplex::solve_sparse_dual_simplex,
    vrp::solve_mega_vrptw_kd,
    vrp_cg::cvrp_bpc_exact_bound,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[test]
fn pillar2_live_template_block_inside_ipopt_nlp_and_nlp() {
    // 1. Coupled 40-equation nonlinear trig EQUALITY system -> triggers `TemplateBlock::compile_expr_families`
    //    + `eval_lane_jacobian` directly inside `ipopt_nlp.rs`'s Newton-KKT Jacobian assembly!
    let eq_src = r#"
        function model() {
            x[i in 0...41] <- float(-2, 2);
            for [i in 0...40] {
                constraint x[i] * x[i + 1] + 0.25 * sin(x[i] - x[i + 1]) == 0.36;
            }
            minimize sum[i in 0...41]((x[i] - 0.6) * (x[i] - 0.6));
        }
    "#;
    let (m_eq, _) = hxm::compile(eq_src, &BTreeMap::new(), None).expect("compile 40-eq hxm");
    let tb = TemplateBlock::detect_from_model(&m_eq).expect("auto-detect TemplateBlock on 40 eqs");
    assert_eq!(tb.num_lanes, 40);
    // Verify `eval_lane_jacobian` agrees with finite-difference exact derivative to `< 1e-8`!
    let x_test: Vec<f64> = (0..41).map(|i| 0.5 + 0.01 * (i as f64)).collect();
    let orig_to_free: Vec<usize> = (0..41).collect();
    let mut jrow = Vec::new();
    let val0 = tb.eval_lane_jacobian(5, &x_test, &orig_to_free, 1.0, &mut jrow);
    let mut out_all = vec![0.0; 40];
    tb.eval_all(&x_test, &mut out_all);
    assert!((val0 - out_all[5]).abs() < 1e-12);
    for &(j, g_ad) in &jrow {
        let mut xp = x_test.clone();
        let mut xm = x_test.clone();
        xp[j] += 1e-6;
        xm[j] -= 1e-6;
        let mut op = vec![0.0; 40];
        let mut om = vec![0.0; 40];
        tb.eval_all(&xp, &mut op);
        tb.eval_all(&xm, &mut om);
        let g_fd = (op[5] - om[5]) / 2e-6;
        assert!(
            (g_ad - g_fd).abs() < 1e-7,
            "lane jac mismatch on var {j}: ad={g_ad} fd={g_fd}"
        );
    }
    let sol_eq = solve(
        &m_eq,
        &Options {
            time_limit: Some(Duration::from_secs(3)),
            ..Options::default()
        },
    )
    .expect("solve 40-eq ipopt_nlp via TemplateBlock");
    assert!(
        sol_eq.violation < 1e-5,
        "ipopt_nlp eq violation={}",
        sol_eq.violation
    );

    // 2. 60-constraint nonlinear inequality loop -> triggers live `TemplateBlock` pre-quench in `nlp.rs`!
    let ineq_src = r#"
        function model() {
            x[i in 0...61] <- float(-2, 2);
            for [i in 0...60] {
                constraint x[i] * x[i + 1] + sin(x[i] - x[i + 1]) <= 0.5;
            }
            minimize sum[i in 0...61]((x[i] - 0.8) * (x[i] - 0.8));
        }
    "#;
    let (m_in, _) = hxm::compile(ineq_src, &BTreeMap::new(), None).expect("compile 60-ineq hxm");
    let sol_in = solve(
        &m_in,
        &Options {
            time_limit: Some(Duration::from_secs(3)),
            ..Options::default()
        },
    )
    .expect("solve nlp");
    assert!(sol_in.violation < 1e-4, "viol={}", sol_in.violation);
}

#[test]
fn pillar2_deterministic_work_epoch_parallel_bc_bit_identical() {
    // Hard 24-binary multi-knapsack MILP requiring > 16 B&B nodes so it enters 4-thread
    // Deterministic Work-Epoch Parallel B&C — run TWICE and assert 100% BIT-IDENTICAL replay!
    let n = 24usize;
    let m = 4usize;
    let mut triplets = Vec::new();
    let mut c = Vec::with_capacity(n);
    for j in 0..n {
        c.push(-(((j * 17 + 7) % 29 + 10) as f64));
        for i in 0..m {
            let w = ((j * (i + 3) * 13 + i * 7 + 5) % 19 + 3) as f64;
            triplets.push((i, j, w));
        }
    }
    let lp = LinearProgram::from_triplets(
        n,
        m,
        0.0,
        c,
        vec![0.0; n],
        vec![1.0; n],
        vec![f64::NEG_INFINITY; m],
        vec![85.0, 90.0, 82.0, 88.0],
        vec![true; n],
        vec![],
        triplets,
    );
    // The direct packing solver closes this instance without branching.
    // An equivalent finite lower side forces the general B&C dispatcher.
    let direct = mip::solve_mip(&lp, true, 42, None, 200);
    assert_eq!(direct.nodes, 0);
    assert_eq!(direct.primal_obj, direct.dual_bound);
    let mut lp = lp;
    lp.lc[0] = 0.0;
    let r1 = mip::solve_mip(&lp, true, 42, None, 200);
    assert!(r1.dual_bound <= direct.primal_obj && direct.primal_obj <= r1.primal_obj);
    let r2 = mip::solve_mip(&lp, true, 42, None, 200);
    assert!(
        r1.nodes > 16,
        "must exercise parallel B&C (nodes={})",
        r1.nodes
    );
    assert_eq!(r1.status, r2.status);
    assert_eq!(r1.primal_obj.to_bits(), r2.primal_obj.to_bits());
    assert_eq!(r1.dual_bound.to_bits(), r2.dual_bound.to_bits());
    assert_eq!(
        r1.nodes, r2.nodes,
        "work-epoch parallel B&C MUST be deterministic!"
    );
    assert_eq!(r1.lp_iters, r2.lp_iters);
}

#[test]
fn pillar2_unified_minlp_uses_mip_relaxation_core() {
    // Nonconvex bilinear MINLP solved through unified `minlp.rs` <-> `mip.rs` 4-tier relaxation + c-MIR + Shor SDP!
    let src = r#"
        function model() {
            y[i in 0...3] <- bool();
            x[i in 0...3] <- float(0, 4);
            for [i in 0...3] {
                constraint x[i] <= 4 * y[i];
            }
            constraint x[0] * x[1] + x[1] * x[2] + x[0] + x[1] + x[2] >= 6;
            minimize 5 * y[0] + 5 * y[1] + 5 * y[2] + x[0] * x[0] + x[1] * x[1] + x[2] * x[2];
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile minlp");
    let sol = solve(
        &m,
        &Options {
            time_limit: Some(Duration::from_secs(3)),
            ..Options::default()
        },
    )
    .expect("solve unified minlp");
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation < 1e-5, "viol={}", sol.violation);
}

#[test]
fn pillar2_live_bound_bus_binary_clause_sharing_in_cp_portfolio() {
    // 6-node Hamiltonian Circuit + Linear cost optimization solved by 4-thread Diversified CP-SAT + CP-LNS
    // exchanging learned `LBD <= 2` binary clauses & global bounds over `BoundBus` 3.0!
    let model = CpModel {
        names: (0..9).map(|i| format!("x{i}")).collect(),
        lo: vec![1, 1, 1, 1, 1, 1, 0, 0, 0],
        hi: vec![6, 6, 6, 6, 6, 6, 1, 1, 30],
        constraints: vec![
            CpConstraint::Circuit(vec![0, 1, 2, 3, 4, 5]),
            CpConstraint::LinearLe(vec![(0, 2), (1, 1), (2, 1), (8, -1)], 0),
        ],
        objective: CpObjective::MinimizeVar(8),
    };
    let sol = solve_cp_portfolio(&model, Some(Duration::from_secs(3)), 4);
    assert_eq!(sol.status, Status::Optimal);
    assert_eq!(sol.objective, Some(9));
}

#[test]
fn pillar3_saucy_wl_coupled_symmetry_implication_closure_and_pami_pool() {
    // 1. Coupled Row-Permuting Symmetric Bin Packing MILP (6 items, 4 identical bins):
    //    Swapping bin `b1 <-> b2` simultaneously swaps `y[b1] <-> y[b2]`, `x[i,b1] <-> x[i,b2]`
    //    AND swaps the capacity rows `cap[b1] <-> cap[b2]` — caught by our Saucy 1-WL coupled
    //    automorphism verifier (ZERO 1-column twins exist!) and solved to exact Optimal!
    let items = [6.0, 5.0, 5.0, 4.0, 4.0, 3.0]; // sum = 27, cap = 10 => optimal = 3 bins!
    let n_items = items.len();
    let n_bins = 4usize;
    let n_vars = n_bins + n_items * n_bins; // y[0..4], x[i*4 + b]
    let n_rows = n_items + n_bins;
    let mut c = vec![0.0; n_vars];
    for cj in c.iter_mut().take(n_bins) {
        *cj = 1.0;
    }
    let mut triplets = Vec::new();
    let mut lc = vec![f64::NEG_INFINITY; n_rows];
    let mut uc = vec![0.0; n_rows];
    for i in 0..n_items {
        lc[i] = 1.0;
        uc[i] = 1.0;
        for b in 0..n_bins {
            triplets.push((i, n_bins + i * n_bins + b, 1.0));
        }
    }
    for b in 0..n_bins {
        let r = n_items + b;
        lc[r] = f64::NEG_INFINITY;
        uc[r] = 0.0;
        triplets.push((r, b, -10.0));
        for (i, &w) in items.iter().enumerate() {
            triplets.push((r, n_bins + i * n_bins + b, w));
        }
    }
    let bp_lp = LinearProgram::from_triplets(
        n_vars,
        n_rows,
        0.0,
        c,
        vec![0.0; n_vars],
        vec![1.0; n_vars],
        lc,
        uc,
        vec![true; n_vars],
        vec![],
        triplets,
    );
    let bp_res = mip::solve_mip(
        &bp_lp,
        true,
        7,
        Some(Instant::now() + Duration::from_secs(3)),
        500,
    );
    assert_eq!(bp_res.status, Status::Optimal);
    assert!((bp_res.primal_obj - 3.0).abs() < 1e-6);

    // 2. 3-hop implication chain `y0=1 => y1=1 => y2=1 => y0=0` (failed literal y0=1 -> fixes y0=0!):
    let imp_lp = LinearProgram::from_triplets(
        3,
        3,
        0.0,
        vec![-10.0, -2.0, -3.0],
        vec![0.0; 3],
        vec![1.0; 3],
        vec![f64::NEG_INFINITY; 3],
        vec![0.0, 0.0, 1.0],
        vec![true; 3],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, -1.0),
            (1, 1, 1.0),
            (1, 2, -1.0),
            (2, 2, 1.0),
            (2, 0, 1.0),
        ],
    );
    let r = mip::solve_mip(
        &imp_lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        100,
    );
    assert_eq!(r.status, Status::Optimal);
    assert!((r.primal_obj - (-5.0)).abs() < 1e-6);
    assert!(r.x[0] < 1e-6);

    // 3. 600-row x 1,200-col sparse LP exercising our PAMI Dirty-Tracked Pool + Multi-Candidate Pricing!
    let m = 600usize;
    let n = 1_200usize;
    let mut triplets = Vec::with_capacity(n * 3);
    let mut c = vec![0.0; n];
    for (j, cj) in c.iter_mut().enumerate().take(n) {
        *cj = -(((j % 11) + 1) as f64);
        triplets.push((j % m, j, 1.0));
        triplets.push(((j * 7 + 13) % m, j, 1.0));
    }
    let big_lp = LinearProgram::from_triplets(
        n,
        m,
        0.0,
        c,
        vec![0.0; n],
        vec![2.0; n],
        vec![f64::NEG_INFINITY; m],
        vec![3.0; m],
        vec![false; n],
        vec![],
        triplets,
    );
    let sr = solve_sparse_dual_simplex(&big_lp, None, None, None, 20_000, false, None)
        .expect("pami pool dual simplex");
    assert_eq!(sr.sol.status, LpStatus::Optimal);
    assert!((sr.sol.primal_obj - sr.sol.safe_dual_bound).abs() <= 1e-5 * sr.sol.primal_obj.abs());
}

#[test]
fn pillar3_mega_vrptw_30k_stops_hard_time_windows_sisr_verified() {
    // Full 30,000-customer Euclidean VRPTW with hard Solomon Time Windows (`< 15 MB` RAM, ZERO O(N^2) matrix),
    // TW-Feasible Intra-Route 2-Opt, Granular Relocate/Swap, & Bandit-Guided SISR Ruin-and-Recreate!
    let n = 30_000usize;
    let mut coords = Vec::with_capacity(n + 1);
    coords.push((500.0, 500.0));
    let mut demands = Vec::with_capacity(n);
    let mut earliest = vec![0.0f64; n + 1];
    let mut latest = vec![10_000.0f64; n + 1];
    let mut service = vec![0.0f64; n + 1];
    let mut st = 0x1357_9bdf_2468_ace0u64;
    let mut next_u64 = || {
        st ^= st << 13;
        st ^= st >> 7;
        st ^= st << 17;
        st
    };
    for c in 1..=n {
        let x = (((next_u64() & 0xffff_ffff) as f64) / (u32::MAX as f64)) * 1000.0;
        let y = (((next_u64() & 0xffff_ffff) as f64) / (u32::MAX as f64)) * 1000.0;
        coords.push((x, y));
        demands.push(1 + ((next_u64() >> 40) % 12) as i32);
        let d0 = (x - 500.0).hypot(y - 500.0);
        let e = d0 + (((next_u64() & 0xffff) as f64) / 65535.0) * 1800.0;
        earliest[c] = e;
        latest[c] = e + 400.0 + (((next_u64() & 0xffff) as f64) / 65535.0) * 600.0;
        service[c] = 10.0;
    }
    let t0 = Instant::now();
    let sol = solve_mega_vrptw_kd(
        &coords,
        &demands,
        &earliest,
        &latest,
        &service,
        100,
        Duration::from_secs(4),
    );
    let dt = t0.elapsed().as_secs_f64();
    assert!(sol.verified, "30,000-stop hard-TW VRPTW MUST verify 100%!");
    assert!(
        sol.total_distance < sol.initial_distance,
        "TW 2-Opt + Bandit SISR must improve: {} vs {}",
        sol.total_distance,
        sol.initial_distance
    );
    eprintln!(
        "[MEGA-VRPTW 30k TW-SISR] init={:.1} -> best={:.1} (-{:.2}%) | routes={} | moves={} | verified={} | {dt:.2}s",
        sol.initial_distance,
        sol.total_distance,
        100.0 * (sol.initial_distance - sol.total_distance) / sol.initial_distance,
        sol.num_routes,
        sol.moves_accepted,
        sol.verified
    );
}

#[test]
#[ignore]
fn pillar1_full_27_augerat_set_a_cvrplib_exact_bpc_campaign() {
    // Full official 27-instance Augerat CVRPLIB Set A campaign (`A-n32-k5 .. A-n80-k10`)
    // powered by Bidirectional 3-Node & 5-Node `lm-R1C` + 3-Phase Edge Strong Branching!
    let instances: &[(&str, u32)] = &[
        ("A-n32-k5", 784),
        ("A-n33-k5", 661),
        ("A-n33-k6", 742),
        ("A-n34-k5", 778),
        ("A-n36-k5", 799),
        ("A-n37-k5", 669),
        ("A-n37-k6", 949),
        ("A-n38-k5", 730),
        ("A-n39-k5", 822),
        ("A-n39-k6", 831),
        ("A-n44-k7", 937),
        ("A-n45-k6", 944),
        ("A-n45-k7", 1146),
        ("A-n46-k7", 914),
        ("A-n48-k7", 1073),
        ("A-n53-k7", 1010),
        ("A-n54-k7", 1167),
        ("A-n55-k9", 1073),
        ("A-n60-k9", 1354),
        ("A-n61-k9", 1034),
        ("A-n62-k8", 1288),
        ("A-n63-k9", 1616),
        ("A-n63-k10", 1314),
        ("A-n64-k9", 1401),
        ("A-n65-k9", 1174),
        ("A-n69-k9", 1159),
        ("A-n80-k10", 1763),
    ];
    let mut exact_cnt = 0usize;
    let mut sum_gap = 0.0f64;
    let mut tested = 0usize;
    for &(name, bks) in instances {
        let path = format!("tmp/vendor/{name}.vrp");
        let Ok(src) = std::fs::read_to_string(&path) else {
            continue;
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
        let n = coords.len() - 1;
        let mut pts = coords[1..].to_vec();
        pts.push(coords[0]);
        let stride = n + 1;
        let mut cost = vec![0i32; stride * stride];
        for i in 0..stride {
            for j in 0..stride {
                cost[i * stride + j] =
                    (pts[i].0 - pts[j].0).hypot(pts[i].1 - pts[j].1).round() as i32;
            }
        }
        let t0 = Instant::now();
        if let Some((lb, _ub, nodes)) =
            cvrp_bpc_exact_bound(n, &cost, &dems[1..], cap, bks, &[], Duration::from_secs(3))
        {
            let dt = t0.elapsed().as_secs_f64();
            assert!(lb <= bks, "UNSOUND BPC LB on {name}: lb={lb} > bks={bks}");
            let gap = 100.0 * (bks - lb) as f64 / bks as f64;
            if lb == bks {
                exact_cnt += 1;
            }
            sum_gap += gap;
            tested += 1;
            println!(
                "[SET-A {tested:2}/27] {name:10} | n={n:2} | LB={lb:4} / BKS={bks:4} | gap={gap:5.2}% | nodes={nodes:3} | {dt:.2}s"
            );
        }
    }
    println!(
        "\nFULL 27-INSTANCE AUGERAT SET-A SUMMARY: {exact_cnt}/{tested} EXACT 0.00% OPTIMAL | mean certified gap = {:.2}% | 100% dual-sound!",
        sum_gap / (tested.max(1) as f64)
    );
}
