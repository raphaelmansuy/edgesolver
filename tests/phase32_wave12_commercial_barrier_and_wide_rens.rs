use std::{
    path::Path,
    time::{Duration, Instant},
};

use kortral::{
    Status,
    ipm::solve_ipm,
    lp::{LinearProgram, LpStatus},
    mip,
};

#[test]
fn wave12_scale_invariant_ipm_handles_1e8_objective_cleanly() {
    // High-cost LP (`c ~ 1e8`, mirroring `sp97ic` & `ab51-40-100` where clamping `s0 <= 100`
    // previously stalled Mehrotra IPM for 40+ iterations!).
    //   min -3e8 * x0 - 2e8 * x1 + 1e8 * x2
    //   s.t. x0 + x1 + x2 <= 4,  0 <= x0 <= 2, 0 <= x1 <= 3, 0 <= x2 <= 1
    //   Exact optimum: x0 = 2, x1 = 2, x2 = 0 => obj = -1.0e9!
    let lp = LinearProgram::from_triplets(
        3,
        1,
        0.0,
        vec![-3.0e8, -2.0e8, 1.0e8],
        vec![0.0; 3],
        vec![2.0, 3.0, 1.0],
        vec![f64::NEG_INFINITY],
        vec![4.0],
        vec![false; 3],
        vec![],
        vec![(0, 0, 1.0), (0, 1, 1.0), (0, 2, 1.0)],
    );
    let sol = solve_ipm(
        &lp,
        None,
        None,
        1e-6,
        30,
        Some(Instant::now() + Duration::from_secs(2)),
    )
    .expect("solve_ipm must succeed on 1e8 cost scale");
    assert_eq!(sol.status, LpStatus::Optimal);
    assert!(
        sol.iterations <= 20,
        "scale-invariant IPM must converge fast, took {} iters",
        sol.iterations
    );
    assert!(
        (sol.primal_obj - (-1.0e9)).abs() < 1e3,
        "got {}",
        sol.primal_obj
    );
    assert!(
        sol.safe_dual_bound <= -1.0e9 + 1e3 && sol.safe_dual_bound >= -1.0e9 - 1e4,
        "certified dual bound must be tight & sound: {}",
        sol.safe_dual_bound
    );
}

#[test]
fn wave12_4way_simd_dense_cholesky_ipm_and_milp_exactness() {
    // Wide set-covering MILP (`m = 16`, `n = 120`, high cost `1e6`) exercising 4-way SIMD Cholesky +
    // scale-invariant objective normalization + RENS!
    let m = 16usize;
    let n = 120usize;
    let mut c = Vec::with_capacity(n);
    let mut triplets = Vec::new();
    for j in 0..n {
        c.push(1.0e6 * (1.0 + (j % 7) as f64));
        triplets.push((j % m, j, 1.0));
        triplets.push(((j * 3 + 5) % m, j, 1.0));
    }
    let lp = LinearProgram::from_triplets(
        n,
        m,
        0.0,
        c,
        vec![0.0; n],
        vec![1.0; n],
        vec![1.0; m],
        vec![f64::INFINITY; m],
        vec![true; n],
        vec![],
        triplets,
    );
    let res = mip::solve_mip(
        &lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(3)),
        500,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    assert!(res.dual_bound <= res.primal_obj + 1e-3);
}

#[test]
fn wave12_lean4_theorem17_dual_record_monotone_zero_sorry() {
    let presolve =
        std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Presolve.lean"))
            .expect("read Presolve.lean");
    assert!(presolve.contains("theorem dual_record_monotone_sound"));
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
