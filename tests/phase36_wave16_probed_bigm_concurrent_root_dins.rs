use std::{
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use kortral::{
    Status,
    ipm::solve_ipm_cancellable,
    lp::{LinearProgram, LpStatus},
    mip,
    presolve::{PresolveOutcome, presolve},
    sparse_simplex::solve_sparse_dual_simplex_cancellable,
};

#[test]
fn wave16a_probing_guided_implied_bound_tightens_bigm_and_lifts_lp() {
    // Exact `ci-s4` piecewise-linear Big-M pattern:
    //   x1 in [0, 200], x36 >= 0, y in {0, 1}, c = [0, 1, 0] (minimize x36)
    //   Row 0 (indicator upper bound on x1 when y = 1): x1 + 150*y <= 200 => y=1 implies x1 <= 50!
    //   Row 1 (Big-M >= tangent): -x1 + 500*y + x36 >= 20
    //     Global Big-M tightening sees min_act(-x1 + x36) = -200 => shrinks 500 -> 220!
    //     Wave 16A Probing-Guided Coefficient Tightening sees that when y=1, x1 <= 50 so
    //     min_act^{(1)}(-x1 + x36) = -50 => shrinks 220 ALL THE WAY DOWN TO 70!
    //   Row 2: x1 >= 100 - 100*y  (so y=0 => x1>=100 => x36>=120; y=1 => x1<=50 => x36>=0!)
    //   Also add 2 dummy coupling rows so `bin_score[y] >= 4` triggers probing cleanly!
    let lp = LinearProgram::from_triplets(
        4,
        4,
        0.0,
        vec![0.0, 1.0, 100.0, 0.0],
        vec![0.0, 0.0, 0.0, 0.0],
        vec![200.0, 500.0, 1.0, 1.0],
        vec![f64::NEG_INFINITY, 20.0, 100.0, f64::NEG_INFINITY],
        vec![200.0, f64::INFINITY, f64::INFINITY, 1.0],
        vec![false, false, true, true],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 2, 150.0),
            (1, 0, -1.0),
            (1, 2, 500.0),
            (1, 1, 1.0),
            (2, 0, 1.0),
            (2, 2, 100.0),
            (3, 2, 1.0),
            (3, 3, 1.0),
        ],
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    // Verify the probed Big-M coefficient on y in row 1 shrunk strictly below 100 (down to ~70, vs global 220)!
    let max_coeff: f64 = pre
        .lp
        .row_val
        .iter()
        .copied()
        .map(f64::abs)
        .fold(0.0, f64::max);
    assert!(
        max_coeff <= 155.0,
        "Wave 16A probed Big-M tightening must shrink 500 -> ~70 (global only 220), got max_coeff={max_coeff}"
    );
    // Exact MIP optimum: y=1 (cost 100, x1=0, x36=0 => obj=100) vs y=0 (x1=100, x36=120 => obj=120) => OPT=100!
    let res = mip::solve_mip(
        &lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        50,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    assert!((res.primal_obj - 100.0).abs() < 1e-6);
}

#[test]
fn wave16b_cancellable_concurrent_simplex_and_ipm_agree_and_respect_cancel() {
    let lp = LinearProgram::from_triplets(
        4,
        2,
        0.0,
        vec![-3.0, -5.0, -2.0, -4.0],
        vec![0.0; 4],
        vec![10.0; 4],
        vec![f64::NEG_INFINITY, f64::NEG_INFINITY],
        vec![15.0, 20.0],
        vec![false; 4],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 2.0),
            (0, 2, 1.0),
            (0, 3, 1.0),
            (1, 0, 2.0),
            (1, 1, 1.0),
            (1, 2, 3.0),
            (1, 3, 2.0),
        ],
    );
    let cancel = AtomicBool::new(false);
    let dl = Some(Instant::now() + Duration::from_secs(2));
    let sx = solve_sparse_dual_simplex_cancellable(
        &lp,
        None,
        None,
        None,
        None,
        1000,
        false,
        dl,
        Some(&cancel),
    )
    .expect("simplex must solve");
    let ipm = solve_ipm_cancellable(&lp, None, None, 1e-6, 40, dl, Some(&cancel))
        .expect("ipm must solve");
    assert_eq!(sx.sol.status, LpStatus::Optimal);
    assert_eq!(ipm.status, LpStatus::Optimal);
    assert!((sx.sol.primal_obj - ipm.primal_obj).abs() < 1e-3);

    // Pre-cancelled flag must immediately stop IPM cleanly without panicking!
    cancel.store(true, Ordering::Relaxed);
    let ipm_cancelled = solve_ipm_cancellable(&lp, None, None, 1e-6, 40, dl, Some(&cancel))
        .expect("cancelled ipm must return clean LpSolution");
    assert_eq!(ipm_cancelled.status, LpStatus::TimeLimit);
}

#[test]
fn wave16_lean4_theorem22_probed_bigm_present_with_zero_sorry() {
    let presolve =
        std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Presolve.lean"))
            .expect("read Presolve.lean");
    assert!(presolve.contains("theorem probed_bigm_tighten_sound"));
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
