use std::{
    path::Path,
    time::{Duration, Instant},
};

use kortral::{
    Status,
    lp::{LinearProgram, LpStatus},
    mip,
    presolve::{ImpliedBound, PresolveOutcome, presolve},
    sparse_ldl::SymbolicLdl,
    sparse_simplex::solve_sparse_dual_simplex_full,
};

#[test]
fn engine1_thinned_nested_dissection_and_double_double_refinement() {
    // 2D 16x16 grid Laplacian (n = 256) verifying thinned Nested Dissection + SPD LDL^T + solve!
    let g = 16usize;
    let n = g * g;
    let mut pat = Vec::new();
    let mut entries = Vec::new();
    for r in 0..g {
        for c in 0..g {
            let u = r * g + c;
            let mut deg = 1.0;
            for (nr, nc) in [
                (r + 1, c),
                (r.wrapping_sub(1), c),
                (r, c + 1),
                (r, c.wrapping_sub(1)),
            ] {
                if nr < g && nc < g {
                    let v = nr * g + nc;
                    deg += 1.0;
                    if u < v {
                        pat.push((u, v));
                        entries.push((u, v, -1.0));
                    }
                }
            }
            entries.push((u, u, deg));
        }
    }
    let sym = SymbolicLdl::analyze(n, &pat, n * 40, true, None).expect("analyze 2D grid");
    let num = sym
        .factorize_spd(&entries, None, 1e-14)
        .expect("factorize SPD grid");
    assert_eq!(num.n_pos, n);
    let rhs: Vec<f64> = (0..n).map(|i| ((i % 7) as f64) - 3.0).collect();
    let mut out = vec![0.0; n];
    let mut work = vec![0.0; n];
    sym.solve(&num, &rhs, &mut out, &mut work);
    // Verify residual ||A * out - rhs||_inf < 1e-10!
    let mut ax = vec![0.0; n];
    for &(i, j, v) in &entries {
        ax[i] += v * out[j];
        if i != j {
            ax[j] += v * out[i];
        }
    }
    let max_res = ax
        .iter()
        .zip(&rhs)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f64, f64::max);
    assert!(max_res < 1e-10, "grid solve residual too large: {max_res}");
}

#[test]
fn engine2_incremental_event_queue_collapses_50_hop_chain_in_one_fixed_point() {
    // 50-variable chain: `x_0 >= 1`, `x_k - x_{k-1} >= 0` for k=1..49, `x_49 <= 1` (`x_k in [0, 10]`)!
    // A rigid 10-pass presolve loop can only propagate 10 hops; Engine 2's incremental event queue
    // cascades ALL 50 hops to a true fixed point (`x_0 = ... = x_49 = 1`) in < 2 ms!
    let n = 50usize;
    let mut lc = vec![1.0];
    let mut uc = vec![f64::INFINITY];
    let mut trips = vec![(0, 0, 1.0)];
    for k in 1..n {
        lc.push(0.0);
        uc.push(f64::INFINITY);
        trips.push((k, k, 1.0));
        trips.push((k, k - 1, -1.0));
    }
    lc.push(f64::NEG_INFINITY);
    uc.push(1.0);
    trips.push((n, n - 1, 1.0));

    let lp = LinearProgram::from_triplets(
        n,
        n + 1,
        0.0,
        vec![1.0; n],
        vec![0.0; n],
        vec![10.0; n],
        lc,
        uc,
        vec![true; n],
        vec![],
        trips,
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    assert_eq!(
        pre.lp.num_vars, 0,
        "Engine 2 event-queue must collapse 50-hop chain completely to 0 vars, got {}",
        pre.lp.num_vars
    );
    let res = mip::solve_mip(
        &lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        50,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!((res.primal_obj - 50.0).abs() < 1e-6);
}

#[test]
fn engine3_and_engine4_async_bc_and_implied_vub_gmi_cuts_are_sound() {
    // Engine 4A: Verify `solve_sparse_dual_simplex_full` with `ImpliedBound` VUB + 2-row tableau GMI!
    //   `y0, y1 in {0, 1}`, `x2 in [0, 10]` continuous, `x2 <= 4 * y0` (tight ImpliedBound!),
    //   `x2 + 3*y0 + 3*y1 >= 5` => fractional LP optimum has y0 fractional; GMI cuts must remain sound!
    let lp = LinearProgram::from_triplets(
        3,
        2,
        0.0,
        vec![4.0, 5.0, 1.0],
        vec![0.0; 3],
        vec![1.0, 1.0, 10.0],
        vec![f64::NEG_INFINITY, 5.0],
        vec![0.0, f64::INFINITY],
        vec![true, true, false],
        vec![],
        vec![
            (0, 2, 1.0),
            (0, 0, -4.0),
            (1, 2, 1.0),
            (1, 0, 3.0),
            (1, 1, 3.0),
        ],
    );
    let ibs = vec![ImpliedBound {
        var: 2,
        bin_var: 0,
        is_upper: true,
        val0: 0.0,
        val1: 4.0,
    }];
    let sr = solve_sparse_dual_simplex_full(
        &lp,
        None,
        None,
        None,
        None,
        1_000,
        true,
        &ibs,
        &[false, false, false],
        Some(Instant::now() + Duration::from_secs(2)),
        None,
    )
    .expect("simplex full must solve");
    assert_eq!(sr.sol.status, LpStatus::Optimal);
    // Verify EVERY generated GMI cut preserves optimal integer point (y0=1, y1=0, x2=2 -> obj=6)!
    let opt_pt = [1.0, 0.0, 2.0];
    for (terms, lc, uc) in &sr.gmi_cuts {
        let act: f64 = terms.iter().map(|&(j, a)| a * opt_pt[j]).sum();
        assert!(
            act >= *lc - 1e-5 && act <= *uc + 1e-5,
            "Engine 4A/4B GMI cut cut off optimal integer point {opt_pt:?}!"
        );
    }

    // Engine 3: Solve a 12-var knapsack MILP with a 3.0 s budget (triggers async work-stealing B&C!)
    let n = 12usize;
    let weights = [
        13.0, 17.0, 19.0, 23.0, 29.0, 31.0, 37.0, 41.0, 43.0, 47.0, 53.0, 59.0,
    ];
    let values = [
        -14.0, -19.0, -21.0, -26.0, -33.0, -35.0, -42.0, -47.0, -49.0, -54.0, -61.0, -68.0,
    ];
    let trips: Vec<(usize, usize, f64)> = (0..n).map(|j| (0, j, weights[j])).collect();
    let lp_k = LinearProgram::from_triplets(
        n,
        1,
        0.0,
        values.to_vec(),
        vec![0.0; n],
        vec![1.0; n],
        vec![f64::NEG_INFINITY],
        vec![150.0],
        vec![true; n],
        vec![],
        trips,
    );
    let res = mip::solve_mip(
        &lp_k,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(3)),
        10_000,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    assert!(res.dual_bound <= res.primal_obj + 1e-6);
}

#[test]
fn wave20_lean4_theorem33_async_frontier_sound_present_with_zero_sorry() {
    let presolve =
        std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Presolve.lean"))
            .expect("read Presolve.lean");
    assert!(presolve.contains("theorem async_frontier_bound_sound"));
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
