use std::time::{Duration, Instant};

use edgesolver::{
    Status,
    lp::LinearProgram,
    mip,
    presolve::{PresolveOutcome, presolve},
};

#[test]
fn wave5_ge_bigm_and_parallel_row_merging_exactness() {
    // One-sided `>=` Big-M row with 30 identical + scaled duplicate rows (including negated `<=` row!):
    //   min  10 * y0 + 20 * y1 + 1 * x
    //   s.t. 0 <= x <= 100, y0, y1 in {0, 1}
    //        x + 1_000_000 * y0 + 1_000_000 * y1 >= 50   (Big-M = 1e6 should shrink to 50!)
    //        30 exact/scaled duplicates of that row
    //        x >= 0
    // Exact optimum: y0 = 1, y1 = 0, x = 0 => obj = 10.0 (LP BEFORE tightening was ~0.0005; AFTER tightening LP = 10.0!)
    let mut triplets = vec![(0, 0, 1_000_000.0), (0, 1, 1_000_000.0), (0, 2, 1.0)];
    let mut lc = vec![50.0];
    let mut uc = vec![f64::INFINITY];
    for r in 1..70 {
        let sc = if r % 2 == 0 { 2.5 } else { -3.0 };
        triplets.push((r, 0, 1_000_000.0 * sc));
        triplets.push((r, 1, 1_000_000.0 * sc));
        triplets.push((r, 2, 1.0 * sc));
        if sc > 0.0 {
            lc.push(50.0 * sc);
            uc.push(f64::INFINITY);
        } else {
            lc.push(f64::NEG_INFINITY);
            uc.push(50.0 * sc);
        }
    }
    let lp = LinearProgram::from_triplets(
        3,
        70,
        0.0,
        vec![10.0, 20.0, 1.0],
        vec![0.0, 0.0, 0.0],
        vec![1.0, 1.0, 100.0],
        lc,
        uc,
        vec![true, true, false],
        vec![],
        triplets,
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced presolve outcome");
    };
    // All 69 parallel duplicates must collapse into 1 single tightened row!
    assert_eq!(
        pre.lp.num_cons, 1,
        "69 parallel duplicates must merge to 1 row"
    );
    assert!(
        pre.bigm_tightened >= 2,
        "GE Big-M coefficients must shrink from 1e6 -> ~50"
    );

    let res = mip::solve_mip(
        &lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        500,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    assert!((res.primal_obj - 10.0).abs() < 1e-6);
    assert!((res.dual_bound - 10.0).abs() < 1e-6);
}

#[test]
fn wave5_clique_fbbt_fixes_infeasible_arcs_and_lifts_root_lp() {
    // Mini MTZ / Drayage time-window model exposing exact SOS1 clique FBBT + clique Big-M tightening:
    //   Binaries y0, y1, y2 in SOS1: y0 + y1 + y2 == 1
    //   Continuous t0 in [0, 10], t1 in [0, 12]
    //   Row 1 (`>=`): 50 * y0 - 1000 * y1 - t0 + t1 >= -960
    //     - Without clique awareness: when y1 = 1, naive FBBT assumes y0 = 1 => 50 - 1000 - 0 + 12 = -938 >= -960 (MISSES infeasibility!)
    //     - With SOS1 clique awareness: y1 = 1 => y0 = 0 => max LHS = -1000 - 0 + 12 = -988 < -960 => INFEASIBLE! Fixes y1 = 0 IMMEDIATELY!
    //   Objective: min 1 * y1 + 100 * y0 + 200 * y2
    //     - Naive LP picks y1 = 0.98 (cost ~1.0); Clique FBBT fixes y1 = 0 => Exact Root LP & MIP OPT = 100.0!
    let lp = LinearProgram::from_triplets(
        5,
        2,
        0.0,
        vec![100.0, 1.0, 200.0, 0.0, 0.0],
        vec![0.0, 0.0, 0.0, 0.0, 0.0],
        vec![1.0, 1.0, 1.0, 10.0, 12.0],
        vec![1.0, -960.0],
        vec![1.0, f64::INFINITY],
        vec![true, true, true, false, false],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (0, 2, 1.0),
            (1, 0, 50.0),
            (1, 1, -1000.0),
            (1, 3, -1.0),
            (1, 4, 1.0),
        ],
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    // `y1` (col 1) MUST be fixed to 0 by exact SOS1 clique FBBT!
    assert!(
        pre.orig_to_new[1].is_none(),
        "y1 must be fixed to 0 by clique FBBT!"
    );
    assert!((pre.fixed_val[1] - 0.0).abs() < 1e-12);

    let res = mip::solve_mip(
        &lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        100,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    assert!((res.primal_obj - 100.0).abs() < 1e-6);
    assert!((res.dual_bound - 100.0).abs() < 1e-6);
}

#[test]
fn wave5_implied_free_deg1_continuous_elimination_exact_unreduce() {
    // MAP-inference / VUB-DAG continuous chain (like `map14860-20`):
    //   Binaries y0, y1 in {0, 1}, y0 + y1 <= 1
    //   Continuous x0, x1 in [0, 1], with c = [-5.0, -3.0]
    //   Rows: -x0 + y0 >= 0  (x0 <= y0),  -x1 + y1 >= 0  (x1 <= y1)
    //   Zero-fill degree-1 dual-forced elimination substitutes x0 = y0 and x1 = y1,
    //   transferring c[y0] = -5.0, c[y1] = -3.0 and deleting both continuous rows!
    //   Exact global opt: y0 = 1, y1 = 0, x0 = 1, x1 = 0 => obj = -5.0!
    let lp = LinearProgram::from_triplets(
        4,
        3,
        0.0,
        vec![0.0, 0.0, -5.0, -3.0],
        vec![0.0; 4],
        vec![1.0; 4],
        vec![f64::NEG_INFINITY, 0.0, 0.0],
        vec![1.0, f64::INFINITY, f64::INFINITY],
        vec![true, true, false, false],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (1, 0, 1.0),
            (1, 2, -1.0),
            (2, 1, 1.0),
            (2, 3, -1.0),
        ],
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    assert!(
        pre.lp.num_cons <= 1,
        "both deg-1 continuous VUB rows must eliminate cleanly"
    );
    let res = mip::solve_mip(
        &lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        100,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    assert!((res.primal_obj - (-5.0)).abs() < 1e-6);
    assert!((res.x[0] - 1.0).abs() < 1e-6);
    assert!((res.x[2] - 1.0).abs() < 1e-6);
    assert!(res.x[3].abs() < 1e-6);
}
