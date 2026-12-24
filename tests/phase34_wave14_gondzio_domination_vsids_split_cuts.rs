use std::{
    path::Path,
    time::{Duration, Instant},
};

use kortral::{
    Status,
    cuts::separate_two_row_split_cuts,
    ipm::solve_ipm,
    lp::{LinearProgram, LpStatus},
    mip,
    presolve::{PresolveOutcome, presolve},
};

#[test]
fn wave14_dual_cost_identical_column_domination_fixes_expensive_clones() {
    // 4 binary variables y0..y3 in an SOS1 clique `y0 + y1 + y2 + y3 == 1`:
    //   y0 and y1 have IDENTICAL constraint columns (`row 0: 1, row 1: 3`), with c[y0] = 5 < c[y1] = 12!
    //   y2 and y3 have IDENTICAL constraint columns (`row 0: 1, row 1: 2`), with c[y2] = 7 < c[y3] = 20!
    //   Wave 14B exact column domination MUST immediately fix dominated clones `y1 = 0` and `y3 = 0`!
    let lp = LinearProgram::from_triplets(
        4,
        2,
        0.0,
        vec![5.0, 12.0, 7.0, 20.0],
        vec![0.0; 4],
        vec![1.0; 4],
        vec![1.0, 2.0],
        vec![1.0, f64::INFINITY],
        vec![true; 4],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (0, 2, 1.0),
            (0, 3, 1.0),
            (1, 0, 3.0),
            (1, 1, 3.0),
            (1, 2, 2.0),
            (1, 3, 2.0),
        ],
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    assert!(
        pre.orig_to_new[1].is_none(),
        "dominated binary y1 must be fixed to 0!"
    );
    assert!(
        pre.orig_to_new[3].is_none(),
        "dominated binary y3 must be fixed to 0!"
    );
    assert!((pre.fixed_val[1] - 0.0).abs() < 1e-12);
    assert!((pre.fixed_val[3] - 0.0).abs() < 1e-12);

    let res = mip::solve_mip(
        &lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        50,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    assert!((res.primal_obj - 5.0).abs() < 1e-6);
}

#[test]
fn wave14_two_row_continuous_canceling_split_cuts_sound_and_separating() {
    // Two tight rows sharing continuous variable `u in [0, 10]` with opposite signs:
    //   Row 0: 2 * y0 + 2 * y1 + u <= 5.0   (tight at y0=0.5, y1=0.5, u=3.0 => 2+3=5)
    //   Row 1: 2 * y0 + 2 * y1 - u <= 0.0   (tight at y0=0.5, y1=0.5, u=3.0 => 2-3=-1? Make rhs=-1.0!)
    //   Check sum (canceling `u`!): 4*y0 + 4*y1 <= 4.0? Make Row 0 rhs = 4.0, Row 1 rhs = -1.0:
    //     At (y0=0.75, y1=0.0, u=2.5): Row 0: 1.5 + 2.5 = 4.0 (TIGHT!); Row 1: 1.5 - 2.5 = -1.0 (TIGHT!)
    //     Sum canceling `u`: 4*y0 + 4*y1 <= 3.0  ==>  y0 + y1 <= 0.75  ==>  c-MIR: y0 + y1 <= 0!
    //     Check feasibility for ALL integer (y0, y1) in {0, 1}^2:
    //       (0, 0): u <= 4 & -u <= -1 => u in [1, 4] FEASIBLE!
    //       (1, 0): 2+u <= 4 (u<=2) & 2-u <= -1 (u>=3) => INFEASIBLE!
    //       (0, 1): INFEASIBLE!
    //       (1, 1): INFEASIBLE!
    //   Single-row MIR on Row 0 or Row 1 alone CANNOT cut off (0.75, 0, 2.5) because `u` is continuous,
    //   whereas 2-row continuous-canceling split cut cancels `u` and immediately cuts off (0.75, 0, 2.5)!
    let lp = LinearProgram::from_triplets(
        3,
        2,
        0.0,
        vec![-10.0, -10.0, 0.0],
        vec![0.0, 0.0, 0.0],
        vec![1.0, 1.0, 10.0],
        vec![f64::NEG_INFINITY, f64::NEG_INFINITY],
        vec![4.0, -1.0],
        vec![true, true, false],
        vec![],
        vec![
            (0, 0, 2.0),
            (0, 1, 2.0),
            (0, 2, 1.0),
            (1, 0, 2.0),
            (1, 1, 2.0),
            (1, 2, -1.0),
        ],
    );
    let x_star = vec![0.75, 0.0, 2.5];
    let cuts = separate_two_row_split_cuts(&lp, &x_star, &lp.lx, &lp.ux, 8);
    assert!(
        !cuts.is_empty(),
        "2-row continuous-canceling split separator MUST separate (0.75, 0, 2.5)!"
    );
    // Verify 100% soundness: feasible integer point (0, 0, 2.0) MUST satisfy every generated cut!
    let feas_pt = [0.0, 0.0, 2.0];
    for (terms, lc, uc) in &cuts {
        let act_star: f64 = terms.iter().map(|&(j, a)| a * x_star[j]).sum();
        let act_feas: f64 = terms.iter().map(|&(j, a)| a * feas_pt[j]).sum();
        assert!(
            act_star > *uc + 1e-4,
            "cut must strictly violate fractional vertex"
        );
        assert!(
            act_feas >= *lc - 1e-5 && act_feas <= *uc + 1e-5,
            "cut must never cut off feasible integer point"
        );
    }
    let res = mip::solve_mip(
        &lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        50,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!((res.primal_obj - 0.0).abs() < 1e-6);
}

#[test]
fn wave14_gondzio_centrality_corrector_barrier_converges_cleanly() {
    // Skewed box LP exercising Gondzio centrality corrector path in `solve_ipm`!
    let lp = LinearProgram::from_triplets(
        4,
        2,
        0.0,
        vec![-1.0, -100.0, -0.01, 50.0],
        vec![0.0; 4],
        vec![1000.0, 1.0, 500.0, 10.0],
        vec![f64::NEG_INFINITY, 10.0],
        vec![100.0, f64::INFINITY],
        vec![false; 4],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 50.0),
            (0, 2, 0.1),
            (0, 3, -2.0),
            (1, 0, 0.5),
            (1, 1, 10.0),
            (1, 2, 0.2),
            (1, 3, 1.0),
        ],
    );
    let sol = solve_ipm(
        &lp,
        None,
        None,
        1e-6,
        40,
        Some(Instant::now() + Duration::from_secs(2)),
    )
    .expect("solve_ipm with Gondzio corrector must succeed");
    assert_eq!(sol.status, LpStatus::Optimal);
    assert!(sol.safe_dual_bound <= sol.primal_obj + 1e-3);
}

#[test]
fn wave14_lean4_theorem19_dominated_column_present_with_zero_sorry() {
    let presolve =
        std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Presolve.lean"))
            .expect("read Presolve.lean");
    assert!(presolve.contains("theorem dominated_column_fix_zero_sound"));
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
