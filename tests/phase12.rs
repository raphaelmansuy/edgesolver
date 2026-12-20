use edgesolver::{Status, hxm, lp::LinearProgram, mip::solve_mip, solve};
use std::{collections::BTreeMap, time::Duration};

#[test]
fn phase12_nonreducible_dense_mkp_reliability_pseudocosts_and_conflicts() {
    // 12-row, 60-binary dense non-reducible Multi-Dimensional Knapsack (0% presolve reduction!)
    // Exercises Hypersparse Gilbert-Peierls BTRAN, Reliability Pseudocosts, & Binary Conflict Learning!
    let n = 60usize;
    let m = 12usize;
    let mut state = 0x1234_5678_9abc_def0u64;
    let mut next_r = |lo: usize, hi: usize| -> usize {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        lo + ((state >> 33) as usize) % (hi - lo + 1)
    };
    let c: Vec<f64> = (0..n).map(|_| -(next_r(20, 100) as f64)).collect();
    let mut trip = Vec::with_capacity(n * m);
    let mut uc = Vec::with_capacity(m);
    for i in 0..m {
        let ws: Vec<usize> = (0..n).map(|_| next_r(10, 70)).collect();
        let sum_w: usize = ws.iter().sum();
        uc.push((sum_w * 45 / 100) as f64);
        for (j, &w) in ws.iter().enumerate() {
            trip.push((i, j, w as f64));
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
        uc,
        vec![true; n],
        vec![],
        trip,
    );
    let res = solve_mip(&lp, true, 1, None, 20_000);
    assert_eq!(
        res.status,
        Status::Optimal,
        "nodes={} obj={} lb={} viol={}",
        res.nodes,
        res.primal_obj,
        res.dual_bound,
        res.violation
    );
    assert_eq!(res.violation, 0.0);
    assert!((res.primal_obj - res.dual_bound).abs() < 1e-6);
}

#[test]
fn phase12_monolithic_nonconvex_minlp_parallel_spatial_bb_proves_optimal() {
    // Truly monolithic (non-decomposable!) nonconvex bilinear + quadratic + exponential MINLP
    // solved to certified global Status::Optimal across 4 threads!
    let src = r#"
function model() {
    y0 <- bool(); y1 <- bool(); y2 <- bool();
    x0 <- float(0.2, 4.0); x1 <- float(0.2, 4.0); x2 <- float(0.2, 4.0);
    constraint y0 + y1 + y2 >= 2;
    constraint x0 <= 4.0 * y0 + 0.5;
    constraint x1 <= 4.0 * y1 + 0.5;
    constraint x2 <= 4.0 * y2 + 0.5;
    // Monolithic nonconvex bilinear + exponential coupling tying all 3 continuous vars together!
    constraint x0 * x1 + x1 * x2 + x0 * x2 >= 4.0;
    constraint exp(0.3 * x0) + x1 * x1 <= 12.0;
    minimize 3.0 * y0 + 4.0 * y1 + 5.0 * y2 + x0 * x0 + 1.5 * x1 * x1 + 2.0 * x2 * x2 - 2.0 * x0 * x1;
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(5));
    opt.threads = 4;
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "minlp-sbb");
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation <= 1e-9, "viol={}", sol.violation);
}

#[test]
fn phase12_cdcl_binary_search_rearrangement_lb_proves_lcg_opt_fast() {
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
    let (model, mut opt) = hxm::compile(lcg, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(2));
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "cp-cdcl");
    assert_eq!(sol.status, Status::Optimal);
    assert_eq!(sol.violation, 0.0);
    assert_eq!(sol.objectives[0], 142.0);
}

#[test]
fn phase12_unrecognized_wild_composite_uses_sliced_ad_inside_general() {
    // Idiosyncratic composite model mixing integer selection, nonlinear trigonometric coupling,
    // and continuous speeds (deliberately forced through general fallback via `--generic` / `opt.generic = true`)!
    let src = r#"
function model() {
    for [i in 0...6] {
        pick[i] <- bool();
        v[i] <- float(40.0, 100.0);
    }
    constraint sum[i in 0...6](pick[i]) >= 3;
    minimize sum[i in 0...6]((10.0 + 2.0 * i) * pick[i] + (1.0 + pick[i]) * (0.0001 * v[i] * v[i] + 60.0 / v[i]));
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.generic = true;
    opt.time_limit = Some(Duration::from_secs(2));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.status, Status::Feasible);
    assert_eq!(sol.violation, 0.0);
    // Exact optimum: pick 3 cheapest binaries (0, 1, 2 -> 10+12+14=36) + 9 units of fuel at v*=66.9433 (1.34442) = 48.0998!
    assert!(
        sol.objectives[0] < 48.25,
        "expected near-exact 48.10 via sliced AD inside general.rs, got {}",
        sol.objectives[0]
    );
}
