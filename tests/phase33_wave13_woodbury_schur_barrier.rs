use std::{
    path::Path,
    time::{Duration, Instant},
};

use kortral::{
    ipm::solve_ipm,
    lp::{LinearProgram, LpStatus},
};

#[test]
fn wave13_woodbury_schur_complement_solves_sparse_lp_with_dense_hub_columns() {
    // Construct a 1,500-row sparse VUB-hub LP (`m = 1,500 > 1,200`, forcing Sparse LDL^T!) with
    // 3 dense hub variables `y_0, y_1, y_2` each appearing in 500 rows (`deg = 500 > 160`, which
    // previously aborted `solve_ipm` completely!) + 1,500 sparse continuous variables `x_i <= y_{i%3}`
    // and budget constraint `y_0 + y_1 + y_2 <= 2.0`:
    //   min  100*y_0 + 200*y_1 + 300*y_2 - sum_{i=0..1499} x_i
    //   s.t. 0 <= y_k <= 1, 0 <= x_i <= 1
    //        x_i - y_{i % 3} <= 0   (i = 0..1499)
    //        y_0 + y_1 + y_2 <= 2
    // Exact optimal solution: y_0 = 1, y_1 = 1, y_2 = 0; x_i = 1 for i%3 in {0,1} (1,000 vars), 0 else
    //   => obj = 100 + 200 - 1000 = -700.0!
    let hubs = 3usize;
    let leaves = 1_500usize;
    let n = hubs + leaves;
    let m = leaves + 1;
    let mut c = vec![0.0; n];
    c[0] = 100.0;
    c[1] = 200.0;
    c[2] = 300.0;
    for item in c.iter_mut().skip(hubs) {
        *item = -1.0;
    }
    let mut triplets = Vec::with_capacity(2 * leaves + hubs);
    let mut lc = vec![f64::NEG_INFINITY; m];
    let mut uc = vec![0.0; m];
    for i in 0..leaves {
        triplets.push((i, hubs + i, 1.0));
        triplets.push((i, i % hubs, -1.0));
    }
    for k in 0..hubs {
        triplets.push((leaves, k, 1.0));
    }
    lc[leaves] = f64::NEG_INFINITY;
    uc[leaves] = 2.0;

    let lp = LinearProgram::from_triplets(
        n,
        m,
        0.0,
        c,
        vec![0.0; n],
        vec![1.0; n],
        lc,
        uc,
        vec![false; n],
        vec![],
        triplets,
    );
    let sol = solve_ipm(
        &lp,
        None,
        None,
        1e-5,
        45,
        Some(Instant::now() + Duration::from_secs(5)),
    )
    .expect("Woodbury Schur-complement barrier MUST solve dense-hub sparse LP!");
    assert_eq!(
        sol.status,
        LpStatus::Optimal,
        "status={:?} iters={}",
        sol.status,
        sol.iterations
    );
    assert!(
        (sol.primal_obj - (-700.0)).abs() < 1e-2,
        "expected -700.0, got {}",
        sol.primal_obj
    );
    assert!(
        sol.safe_dual_bound <= -700.0 + 1e-2 && sol.safe_dual_bound >= -700.5,
        "certified dual bound must be tight & sound: {}",
        sol.safe_dual_bound
    );
}

#[test]
fn wave13_lean4_theorem18_woodbury_schur_present_with_zero_sorry() {
    let presolve =
        std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Presolve.lean"))
            .expect("read Presolve.lean");
    assert!(presolve.contains("theorem woodbury_schur_rank1_identity"));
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
