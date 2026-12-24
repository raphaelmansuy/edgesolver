use std::{
    path::Path,
    time::{Duration, Instant},
};

use kortral::{
    Status,
    lp::{LinearProgram, LpStatus},
    mip,
    presolve::{PresolveOutcome, presolve},
    sparse_simplex::solve_sparse_dual_simplex,
};

#[test]
fn wave15a_monotone_binary_link_substitution_collapses_auxiliary_setups() {
    // Multi-item setup pattern (`set3-20` class):
    //   y0, y1 in {0, 1}, w in {0, 1}, x0, x1 >= 0 (unbounded above!)
    //   c[y0] = 0, c[y1] = 0, c[w] = 10, c[x0] = 1, c[x1] = 1
    //   x0 - 100 * y0 <= 0  (lower bound on y0)
    //   x1 - 100 * y1 <= 0  (lower bound on y1)
    //   y0 - w <= 0         (sole upper bound on y0!)
    //   y1 - w <= 0         (sole upper bound on y1!)
    //   x0 + x1 >= 50
    // Wave 15A MUST substitute `y0 = w` and `y1 = w`, eliminating both y0 & y1 while preserving
    // exact optimal value `10 * 1 + 50 = 60` and exact postsolve reconstruction!
    let lp = LinearProgram::from_triplets(
        5,
        5,
        0.0,
        vec![0.0, 0.0, 10.0, 1.0, 1.0],
        vec![0.0; 5],
        vec![1.0, 1.0, 1.0, f64::INFINITY, f64::INFINITY],
        vec![
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            50.0,
        ],
        vec![0.0, 0.0, 0.0, 0.0, f64::INFINITY],
        vec![true, true, true, false, false],
        vec![],
        vec![
            (0, 3, 1.0),
            (0, 0, -100.0),
            (1, 4, 1.0),
            (1, 1, -100.0),
            (2, 0, 1.0),
            (2, 2, -1.0),
            (3, 1, 1.0),
            (3, 2, -1.0),
            (4, 3, 1.0),
            (4, 4, 1.0),
        ],
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    assert!(
        pre.orig_to_new[0].is_none() && pre.orig_to_new[1].is_none(),
        "both monotone binary links y0, y1 must be substituted onto w!"
    );
    let res = mip::solve_mip(
        &lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        50,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    assert!((res.primal_obj - 60.0).abs() < 1e-6);
}

#[test]
fn wave15b_safe_dual_bound_certifies_zero_cost_unbounded_inventory_chain() {
    // Exact replica of the `set3-20` zero-cost unbounded inventory chain bug:
    //   x0, x1 >= 0 (ux = +inf, c = 0.0), I0, I1 >= 0 (ux = +inf, c = 0.0),
    //   s0, s1 >= 0 (ux = +inf, c = 1.0, backlog penalty), w in [0, 1] (c = 0.0)
    //   Period 0 balance: x0 - I0 + s0 == 100
    //   Period 1 balance: I0 + x1 - I1 + s1 == 100
    //   Capacity: x0 <= 60 * w, x1 <= 60 * w
    // Exact LP optimum: produce 60 + 60 = 120, backlog s0 + s1 = 80 => OPT = 80.0!
    // Previously `safe_dual_bound` collapsed to `0.0` because basic zero-cost unbounded
    // variables `x0, x1, I0` had outward-rounded `rlo = -1e-15 < 0`!
    // Wave 15B Basis-BTRAN Dual-Interior Shift + Projected Dual-Cone Repair MUST certify >= 79.999!
    let lp = LinearProgram::from_triplets(
        7,
        4,
        0.0,
        vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0],
        vec![0.0; 7],
        vec![
            f64::INFINITY,
            f64::INFINITY,
            f64::INFINITY,
            f64::INFINITY,
            f64::INFINITY,
            f64::INFINITY,
            1.0,
        ],
        vec![100.0, 100.0, f64::NEG_INFINITY, f64::NEG_INFINITY],
        vec![100.0, 100.0, 0.0, 0.0],
        vec![false, false, false, false, false, false, true],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 2, -1.0),
            (0, 4, 1.0),
            (1, 2, 1.0),
            (1, 1, 1.0),
            (1, 3, -1.0),
            (1, 5, 1.0),
            (2, 0, 1.0),
            (2, 6, -60.0),
            (3, 1, 1.0),
            (3, 6, -60.0),
        ],
    );
    let sr = solve_sparse_dual_simplex(
        &lp,
        None,
        None,
        None,
        1_000,
        false,
        Some(Instant::now() + Duration::from_secs(2)),
    )
    .expect("sparse dual simplex must solve");
    assert_eq!(sr.sol.status, LpStatus::Optimal);
    assert!((sr.sol.primal_obj - 80.0).abs() < 1e-6);
    assert!(
        sr.sol.safe_dual_bound >= 79.999 && sr.sol.safe_dual_bound <= 80.0 + 1e-9,
        "Wave 15B must certify exact safe dual bound on zero-cost unbounded chain, got {}",
        sr.sol.safe_dual_bound
    );
}

#[test]
fn wave15c_bigm_plus_parallel_row_merge_triggers_binary_equality_subst() {
    // Exact `gasprod1-3` cascade pattern:
    //   Row 0: -x0 + 2*x1 <= 1   (Big-M tightening converts to `-x0 + x1 <= 0`)
    //   Row 1:  x0 -   x1 <= 0   (Pass 1 parallel row merge fuses with Row 0 into `x0 - x1 == 0`!)
    //   Row 2:  x0 +   x1 >= 1   (after substituting `x1 = x0`, forces `2*x0 >= 1 => x0 = x1 = 1`!)
    let lp = LinearProgram::from_triplets(
        2,
        3,
        0.0,
        vec![3.0, 5.0],
        vec![0.0, 0.0],
        vec![1.0, 1.0],
        vec![f64::NEG_INFINITY, f64::NEG_INFINITY, 1.0],
        vec![1.0, 0.0, f64::INFINITY],
        vec![true, true],
        vec![],
        vec![
            (0, 0, -1.0),
            (0, 1, 2.0),
            (1, 0, 1.0),
            (1, 1, -1.0),
            (2, 0, 1.0),
            (2, 1, 1.0),
        ],
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    assert_eq!(
        pre.lp.num_vars, 0,
        "Big-M -> parallel-row merge -> binary equality cascade must fully solve 2-var model!"
    );
    let res = mip::solve_mip(
        &lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        50,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!((res.primal_obj - 8.0).abs() < 1e-6);
}

#[test]
fn wave15_lean4_theorems_20_and_21_present_with_zero_sorry() {
    let presolve =
        std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Presolve.lean"))
            .expect("read Presolve.lean");
    let farkas = std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Farkas.lean"))
        .expect("read Farkas.lean");
    assert!(presolve.contains("theorem dual_forced_binary_subst_sound"));
    assert!(farkas.contains("theorem unbounded_dual_interior_bound_sound"));
    for (name, txt) in [("Presolve.lean", presolve), ("Farkas.lean", farkas)] {
        for line in txt.lines() {
            let t = line.trim();
            if t.starts_with("--") || t.starts_with("/-") || t.starts_with("Contains zero") {
                continue;
            }
            assert!(
                !t.split_whitespace().any(|w| w == "sorry" || w == "admit"),
                "forbidden sorry/admit in {name}: {line}"
            );
        }
    }
}
