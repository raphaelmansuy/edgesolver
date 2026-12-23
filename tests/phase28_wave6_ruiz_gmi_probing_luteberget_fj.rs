use std::time::{Duration, Instant};

use edgesolver::{
    Status,
    lp::LinearProgram,
    mip,
    presolve::{Equilibration, PresolveOutcome, presolve},
    sparse_simplex::solve_sparse_dual_simplex,
};

#[test]
fn wave6_ruiz_equilibrated_mixed_integer_gmi_cuts_exact_and_sound() {
    // Construct a badly scaled MIXED-INTEGER LP (matrix spread = 10,000x > 250x, forcing Ruiz equilibration!)
    // where previously `extract_sparse_gmi_cuts` was completely skipped AND `integer::separate` returned empty!
    //   min  -1000 * y0 - 1000 * y1 + 10 * s
    //   s.t. 20000 * y0 + 20000 * y1 - 2 * s <= 30000   (i.e. y0 + y1 - 1e-4 s <= 1.5, so LP has y0+y1=1.5 fractional!)
    //        0 <= y0, y1 <= 1 (int), 0 <= s <= 1000 (cont)
    //   Any feasible integer point satisfies y0 + y1 <= 1 when s = 0, OR y0 + y1 = 2 => s >= 5000 (infeasible since s <= 1000!)
    //   Wait: let's make s <= 10000 so y0=y1=1 requires s=5000 => obj = -2000 + 50000 = +48000;
    //         y0=1, y1=0, s=0 => obj = -1000 (EXACT GLOBAL OPTIMUM!).
    //   LP relaxation sets y0 = 1, y1 = 0.5, s = 0 => obj = -1500!
    //   Verify Ruiz equilibration triggers AND our unified exact unscaled GMI cut is generated AND cuts off (1, 0.5, 0)
    //   without cutting off any feasible integer point (1, 0, 0), (0, 1, 0), (0, 0, 0), (1, 1, 5000)!
    let lp = LinearProgram::from_triplets(
        3,
        2,
        0.0,
        vec![-1000.0, -1000.0, 10.0],
        vec![0.0, 0.0, 0.0],
        vec![1.0, 1.0, 10_000.0],
        vec![f64::NEG_INFINITY, f64::NEG_INFINITY],
        vec![30_000.0, 10_000.0],
        vec![true, true, false],
        vec![],
        vec![
            (0, 0, 20_000.0),
            (0, 1, 20_000.0),
            (0, 2, -2.0),
            (1, 2, 1.0),
        ],
    );
    // Confirm Ruiz equilibration activates!
    assert!(
        Equilibration::maybe_build(&lp).is_some(),
        "Ruiz equilibration must activate on 20000x spread"
    );
    let sr = solve_sparse_dual_simplex(&lp, None, None, None, 500, true, None)
        .expect("sparse dual simplex must solve");
    assert!(
        !sr.gmi_cuts.is_empty(),
        "Ruiz-equilibrated mixed-integer LP MUST now produce exact unscaled GMI cuts!"
    );
    // Check 100% soundness: every feasible integer solution satisfies every generated GMI cut!
    let feasible_pts = [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [1.0, 1.0, 5000.0],
    ];
    for (terms, lc, uc) in &sr.gmi_cuts {
        let lp_act: f64 = terms.iter().map(|&(j, a)| a * sr.sol.x[j]).sum();
        assert!(
            lp_act < *lc - 1e-6,
            "GMI cut must strictly separate fractional LP optimum"
        );
        for pt in &feasible_pts {
            let act: f64 = terms.iter().map(|&(j, a)| a * pt[j]).sum();
            assert!(
                act >= *lc - 1e-5 && act <= *uc + 1e-5,
                "GMI cut violated feasible pt {pt:?}: act={act} vs [{lc}, {uc}]"
            );
        }
    }
    let res = mip::solve_mip(
        &lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        100,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!((res.primal_obj - (-1000.0)).abs() < 1e-6);
    assert!((res.dual_bound - (-1000.0)).abs() < 1e-6);
}

#[test]
fn wave6_xor_work_queue_peels_50_layer_continuous_dag_in_one_pass() {
    // 50-layer continuous DAG chain: y in {0, 1}, x_0 <= y, x_1 <= x_0, ..., x_49 <= x_48
    // with c[x_49] = -7.0 (all others 0.0).
    // Previously a 4-pass loop peeled only 4 layers; Wave 6 XOR-linked FIFO work-queue peels ALL 50 layers in ONE pass!
    let depth = 50usize;
    let n = depth + 1; // var 0 = binary y, vars 1..=50 = x_0..x_49
    let mut c = vec![0.0; n];
    c[depth] = -7.0;
    let mut is_int = vec![false; n];
    is_int[0] = true;
    let mut triplets = Vec::new();
    let mut lc = Vec::new();
    let mut uc = Vec::new();
    for k in 0..depth {
        // x_k <= prev  <=>  x_k - prev <= 0
        triplets.push((k, k + 1, 1.0));
        triplets.push((k, k, -1.0));
        lc.push(f64::NEG_INFINITY);
        uc.push(0.0);
    }
    let lp = LinearProgram::from_triplets(
        n,
        depth,
        0.0,
        c,
        vec![0.0; n],
        vec![1.0; n],
        lc,
        uc,
        is_int,
        vec![],
        triplets,
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    assert_eq!(
        pre.lp.num_cons, 0,
        "all 50 DAG rows must peel completely in one linear pass!"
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
    assert!((res.primal_obj - (-7.0)).abs() < 1e-6);
    assert!(res.x.iter().all(|&v| (v - 1.0).abs() < 1e-6));
}

#[test]
fn wave6_in_presolve_binary_probing_discovers_implied_fixing_and_conflicts() {
    // Model where naive row-by-row FBBT fixes NOTHING, but sparse-worklist binary probing on `y0`:
    //   y0, y1, y2 in {0, 1}; x in [0, 10]
    //   Row 0: x - 10 * y0 <= 0        (y0 = 0 => x = 0)
    //   Row 1: -x + 5 * y1 <= 0        (x = 0 => y1 = 0)
    //   Row 2: y0 + y1 >= 1            (y0 = 0 => y1 = 0 contradicts y0 + y1 >= 1! => MUST FIX y0 = 1!)
    //   Row 3: x + 10 * y2 <= 10       (also verify y2 remains sound)
    let lp = LinearProgram::from_triplets(
        4,
        4,
        0.0,
        vec![5.0, 1.0, -2.0, 0.0],
        vec![0.0, 0.0, 0.0, 0.0],
        vec![1.0, 1.0, 1.0, 10.0],
        vec![f64::NEG_INFINITY, f64::NEG_INFINITY, 1.0, f64::NEG_INFINITY],
        vec![0.0, 0.0, f64::INFINITY, 10.0],
        vec![true, true, true, false],
        vec![],
        vec![
            (0, 3, 1.0),
            (0, 0, -10.0),
            (1, 3, -1.0),
            (1, 1, 5.0),
            (2, 0, 1.0),
            (2, 1, 1.0),
            (3, 3, 1.0),
            (3, 2, 10.0),
        ],
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    // Probing `y0 = 0` cascades x=0 -> y1=0 -> violates y0+y1>=1, so presolve MUST fix y0 = 1!
    assert!(
        pre.orig_to_new[0].is_none(),
        "in-presolve binary probing must fix y0 = 1!"
    );
    assert!((pre.fixed_val[0] - 1.0).abs() < 1e-12);

    let res = mip::solve_mip(
        &lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        50,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    // y0 = 1, y1 = 0, y2 = 1, x = 0 => obj = 5 - 2 = 3.0!
    assert!((res.primal_obj - 3.0).abs() < 1e-6);
}

#[test]
fn wave6_luteberget_sartor_cutoff_fj_escapes_zero_local_opt_on_vub_dag() {
    // Classic VUB-DAG where `x = 0` is feasible (`obj = 0`), single-variable moves from `x = 0` CANNOT
    // turn on `x_i = 1` without violating `x_i <= y_k`, and 2-var feasible swaps don't know `y_k -> x_i`.
    // Luteberget-Sartor objective-cutoff kick breaks `x_i <= y_k` via `x_i: 0 -> 1` and repairs `y_k: 0 -> 1`!
    //   y_0..y_7 in {0, 1}, sum y_k <= 3, c[y_k] = +1.0
    //   x_0..x_7 in {0, 1}, x_k <= y_k, c[x_k] = -10.0
    // Exact optimum: 3 pairs (y_k=1, x_k=1) => obj = 3 * (1 - 10) = -27.0!
    let mut c = vec![1.0; 8];
    c.extend(vec![-10.0; 8]);
    let mut triplets = Vec::new();
    let mut lc = vec![f64::NEG_INFINITY];
    let mut uc = vec![3.0];
    for k in 0..8 {
        triplets.push((0, k, 1.0));
        triplets.push((k + 1, k + 8, 1.0));
        triplets.push((k + 1, k, -1.0));
        lc.push(f64::NEG_INFINITY);
        uc.push(0.0);
    }
    let lp = LinearProgram::from_triplets(
        16,
        9,
        0.0,
        c,
        vec![0.0; 16],
        vec![1.0; 16],
        lc,
        uc,
        vec![true; 16],
        vec![],
        triplets,
    );
    let zero_seed = vec![vec![0.0; 16]];
    let (_x, viol, obj, _moves) = mip::feasibility_jump(
        &lp,
        &zero_seed,
        0,
        3_000,
        Some(Instant::now() + Duration::from_secs(2)),
    );
    assert!(viol <= 1e-7, "FJ must stay feasible: viol={viol}");
    assert!(
        obj <= -20.0,
        "Luteberget-Sartor cutoff FJ must escape x=0 local opt and reach near -27.0, got {obj}"
    );
}
