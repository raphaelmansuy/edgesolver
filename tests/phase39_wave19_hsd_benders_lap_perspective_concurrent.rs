use std::{
    path::Path,
    time::{Duration, Instant},
};

use kortral::{
    Status,
    benders::{BendersBlockCut, detect_block_angular, separate_benders_block},
    cuts::{separate_balas_lift_and_project_cuts, separate_multi_row_cmir_cuts},
    hsd::{HsdStatus, solve_standard_lp_hsd},
    lp::LinearProgram,
    minlp::separate_perspective_cut,
    mip::solve_mip_concurrent_portfolio,
};

#[test]
fn wave19c_hsd_certifies_optimal_primal_infeasible_and_unbounded_rays() {
    // 1. Optimal standard-form LP: min -3*x0 - 2*x1 s.t. x0 + x1 + s0 = 4, 2*x0 + x1 + s1 = 6, x >= 0
    //    Optimum: x0=2, x1=2, s0=0, s1=0 => OPT = -10.0!
    let rows_opt = vec![
        vec![(0, 1.0), (1, 1.0), (2, 1.0)],
        vec![(0, 2.0), (1, 1.0), (3, 1.0)],
    ];
    let sol_opt = solve_standard_lp_hsd(
        2,
        4,
        &rows_opt,
        &[4.0, 6.0],
        &[-3.0, -2.0, 0.0, 0.0],
        1e-6,
        50,
        Some(Instant::now() + Duration::from_secs(2)),
    );
    assert_eq!(sol_opt.status, HsdStatus::Optimal);
    assert!((sol_opt.primal_obj - (-10.0)).abs() < 1e-3);
    assert!((sol_opt.dual_obj - (-10.0)).abs() < 1e-3);

    // 2. Primal Infeasible LP: x0 + x1 = -2, x0 >= 0, x1 >= 0 => Farkas ray y = [-1] (b^T y = +2 > 0, A^T y <= 0)!
    let rows_inf = vec![vec![(0, 1.0), (1, 1.0)]];
    let sol_inf = solve_standard_lp_hsd(
        1,
        2,
        &rows_inf,
        &[-2.0],
        &[1.0, 1.0],
        1e-6,
        50,
        Some(Instant::now() + Duration::from_secs(2)),
    );
    assert_eq!(sol_inf.status, HsdStatus::PrimalInfeasible);
    assert!(
        (-2.0 * sol_inf.y[0]) > 0.5,
        "Farkas ray must verify b^T y > 0!"
    );

    // 3. Dual Infeasible (Primal Unbounded) LP: min -x0 - x1 s.t. x0 - x1 = 0, x >= 0 => ray x = (0.5, 0.5), c^T x = -1 < 0!
    let rows_unb = vec![vec![(0, 1.0), (1, -1.0)]];
    let sol_unb = solve_standard_lp_hsd(
        1,
        2,
        &rows_unb,
        &[0.0],
        &[-1.0, -1.0],
        1e-6,
        50,
        Some(Instant::now() + Duration::from_secs(2)),
    );
    assert_eq!(sol_unb.status, HsdStatus::DualInfeasible);
    let ray_cost = -sol_unb.x[0] - sol_unb.x[1];
    assert!(
        ray_cost < -0.5,
        "Unboundedness ray must verify c^T x < 0, got {ray_cost}"
    );
}

#[test]
fn wave19d_balas_lift_and_project_and_multi_row_cmir_cuts_are_sound() {
    // 1. Balas Lift-and-Project exact convex hull example:
    //    Row 0: x1 - 2*x0 <= 0  (tight at x0=0.5, x1=1.0; violated on x0=0!)
    //    Row 1: x1 + 2*x0 <= 2  (tight at x0=0.5, x1=1.0; violated on x0=1!)
    //    With x0 in {0, 1}, x1 in [0, 5]: exact Balas cut is `x1 <= 0`!
    let lp_lap = LinearProgram::from_triplets(
        2,
        2,
        0.0,
        vec![0.0, -1.0],
        vec![0.0, 0.0],
        vec![1.0, 5.0],
        vec![f64::NEG_INFINITY; 2],
        vec![0.0, 2.0],
        vec![true, false],
        vec![],
        vec![(0, 0, -2.0), (0, 1, 1.0), (1, 0, 2.0), (1, 1, 1.0)],
    );
    let lcuts =
        separate_balas_lift_and_project_cuts(&lp_lap, &[0.5, 1.0], &lp_lap.lx, &lp_lap.ux, 8);
    assert!(
        !lcuts.is_empty(),
        "Wave 19D-14 Balas Lift-and-Project MUST separate (x0=0.5, x1=1.0)!"
    );
    // Soundness check on ALL feasible integer points (0, 0) and (1, 0):
    for pt in [[0.0, 0.0], [1.0, 0.0]] {
        for (terms, lc, uc) in &lcuts {
            let act: f64 = terms.iter().map(|&(j, a)| a * pt[j]).sum();
            assert!(
                act >= *lc - 1e-5 && act <= *uc + 1e-5,
                "Balas cut cut off feasible {pt:?}"
            );
        }
    }

    // 2. 3-Row Continuous-Canceling Shared-Aggregation c-MIR:
    //    Row 0: 2*y0 + u1 <= 2.5
    //    Row 1: -u1 + u2 <= 0.0
    //    Row 2: 2*y1 - u2 <= -1.0
    //    At (y0=0.75, y1=0.0, u1=1.0, u2=1.0): ALL 3 rows tight!
    //    Summing all 3 rows cancels BOTH u1 AND u2 => `2*y0 + 2*y1 <= 1.5` => c-MIR `y0 + y1 <= 0`!
    let lp_m3 = LinearProgram::from_triplets(
        4,
        3,
        0.0,
        vec![-1.0, -1.0, 0.0, 0.0],
        vec![0.0; 4],
        vec![1.0, 1.0, 10.0, 10.0],
        vec![f64::NEG_INFINITY; 3],
        vec![2.5, 0.0, -1.0],
        vec![true, true, false, false],
        vec![],
        vec![
            (0, 0, 2.0),
            (0, 2, 1.0),
            (1, 2, -1.0),
            (1, 3, 1.0),
            (2, 1, 2.0),
            (2, 3, -1.0),
        ],
    );
    let mcuts =
        separate_multi_row_cmir_cuts(&lp_m3, &[0.75, 0.0, 1.0, 1.0], &lp_m3.lx, &lp_m3.ux, &[], 8);
    assert!(
        !mcuts.is_empty(),
        "Wave 19D-15 3-row continuous-canceling c-MIR MUST separate (0.75, 0, 1, 1)!"
    );
    for (terms, lc, uc) in &mcuts {
        // Feasible integer point (y0=0, y1=0, u1=1.5, u2=1.5) satisfies all 3 rows!
        let act: f64 = terms
            .iter()
            .map(|&(j, a)| a * [0.0, 0.0, 1.5, 1.5][j])
            .sum();
        assert!(
            act >= *lc - 1e-5 && act <= *uc + 1e-5,
            "3-row c-MIR cut off feasible integer point"
        );
    }
}

#[test]
fn wave19g_benders_auto_detects_two_blocks_and_separates_opt_and_feas_cuts() {
    // Master binary `y0, y1 in {0, 1}`; 2 independent continuous recourse blocks:
    //   Block 0 (`x2 >= 0`, cost 10): `x2 + 5*y0 >= 5`
    //   Block 1 (`x3 >= 0`, cost 4):  `x3 <= 2*y1`, `x3 >= 1` (infeasible when y1 = 0!)
    let lp = LinearProgram::from_triplets(
        4,
        3,
        0.0,
        vec![1.0, 2.0, 10.0, 4.0],
        vec![0.0; 4],
        vec![1.0, 1.0, 100.0, 100.0],
        vec![5.0, f64::NEG_INFINITY, 1.0],
        vec![f64::INFINITY, 0.0, f64::INFINITY],
        vec![true, true, false, false],
        vec![],
        vec![
            (0, 2, 1.0),
            (0, 0, 5.0),
            (1, 3, 1.0),
            (1, 1, -2.0),
            (2, 3, 1.0),
        ],
    );
    let decomp = detect_block_angular(&lp).expect("must detect 2-block Benders structure");
    assert_eq!(
        decomp.blocks.len(),
        2,
        "must separate into 2 independent continuous recourse blocks"
    );

    // Evaluate at y = (0, 0): Block 0 yields optimality cut (sub_obj = 50), Block 1 yields Farkas feasibility cut!
    let y_zero = [0.0, 0.0, 0.0, 0.0];
    let mut got_opt = false;
    let mut got_feas = false;
    for blk in &decomp.blocks {
        match separate_benders_block(
            &lp,
            blk,
            &y_zero,
            Some(Instant::now() + Duration::from_secs(2)),
        ) {
            BendersBlockCut::Optimality {
                sub_obj,
                master_coeffs,
                rhs_const,
            } => {
                got_opt = true;
                assert!((sub_obj - 50.0).abs() < 1e-4);
                // At y0=1, cut must be <= true recourse cost 0.0:
                let at_y1 = rhs_const
                    + master_coeffs
                        .iter()
                        .map(|&(j, g)| g * [1.0, 1.0, 0.0, 0.0][j])
                        .sum::<f64>();
                assert!(
                    at_y1 <= 1e-4,
                    "Benders opt cut must be sound at y0=1, got {at_y1}"
                );
            }
            BendersBlockCut::Feasibility((terms, lc, uc)) => {
                got_feas = true;
                let act_bad: f64 = terms.iter().map(|&(j, a)| a * y_zero[j]).sum();
                let act_good: f64 = terms
                    .iter()
                    .map(|&(j, a)| a * [0.0, 1.0, 0.0, 0.0][j])
                    .sum();
                assert!(
                    act_bad > uc + 1e-4,
                    "Benders feas cut must cut off infeasible y1=0!"
                );
                assert!(
                    act_good >= lc - 1e-4 && act_good <= uc + 1e-4,
                    "Benders feas cut must allow feasible y1=1!"
                );
            }
            BendersBlockCut::Unresolved => panic!("unexpected Unresolved"),
        }
    }
    assert!(got_opt && got_feas);
}

#[test]
fn wave19f_concurrent_mip_portfolio_and_lean4_theorems_30_31_32() {
    let lp = LinearProgram::from_triplets(
        4,
        2,
        0.0,
        vec![-5.0, -8.0, -6.0, -7.0],
        vec![0.0; 4],
        vec![1.0; 4],
        vec![f64::NEG_INFINITY; 2],
        vec![2.0, 1.0],
        vec![true; 4],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (0, 2, 1.0),
            (0, 3, 1.0),
            (1, 0, 1.0),
            (1, 1, 1.0),
        ],
    );
    let res = solve_mip_concurrent_portfolio(
        &lp,
        true,
        42,
        Some(Instant::now() + Duration::from_secs(2)),
        100,
        2,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!((res.primal_obj - (-15.0)).abs() < 1e-6); // x1=1 (-8) + x3=1 (-7) = -15!

    // Verify Günlük–Linderoth Perspective Cut at `(t=1.0, x=2.0, y=0.5)`:
    //   True `x^2 / y = 4 / 0.5 = 8.0 > t = 1.0` => cut `8*x - 16*y - t <= 0` cuts off (1, 2, 0.5) by +7.0!
    //   Valid on y=0 (x=0, t>=0 => -t <= 0) AND on y=1 (t >= x^2 => 8x - 16 - x^2 = -(x-4)^2 <= 0)!
    let pcut = separate_perspective_cut(0, 1, 2, 1.0, 2.0, 0.5)
        .expect("perspective cut must separate (t=1, x=2, y=0.5)");
    let eval_cut = |pt: [f64; 3]| -> f64 { pcut.0.iter().map(|&(j, a)| a * pt[j]).sum() };
    assert!(
        eval_cut([1.0, 2.0, 0.5]) > pcut.2 + 1.0,
        "must strictly violate fractional point"
    );
    for pt in [
        [0.0, 0.0, 0.0],
        [5.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        [4.0, 2.0, 1.0],
        [16.0, 4.0, 1.0],
        [25.0, 5.0, 1.0],
    ] {
        assert!(
            eval_cut(pt) <= pcut.2 + 1e-6,
            "perspective cut must never cut off feasible {pt:?}"
        );
    }

    let presolve =
        std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Presolve.lean"))
            .expect("read Presolve.lean");
    for thm in [
        "theorem balas_disjunctive_cut_sound",
        "theorem perspective_cut_sound",
        "theorem benders_opt_cut_sound",
    ] {
        assert!(presolve.contains(thm), "missing Lean 4 theorem {thm}");
    }
    for line in presolve.lines() {
        let t = line.trim();
        if t.starts_with("--") || t.starts_with("/-") || t.starts_with("Contains zero") {
            continue;
        }
        assert!(
            !t.split_whitespace().any(|w| w == "sorry" || w == "admit"),
            "forbidden sorry/admit: {line}"
        );
    }
}
