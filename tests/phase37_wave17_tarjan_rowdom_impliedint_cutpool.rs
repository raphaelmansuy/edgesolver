use std::{
    path::Path,
    time::{Duration, Instant},
};

use kortral::{
    Status,
    cuts::filter_cuts_with_obj,
    lp::LinearProgram,
    mip,
    presolve::{PresolveOutcome, presolve},
};

#[test]
fn wave17a_tarjan_scc_collapses_3_cycle_binary_implications_and_proves_2sat_infeas() {
    // 3-cycle of strict 1-way binary implications:
    //   y0 <= y1  (y0 - y1 <= 0)
    //   y1 <= y2  (y1 - y2 <= 0)
    //   y2 <= y0  (y2 - y0 <= 0)
    //   y0 + y1 + y2 >= 1   (with c = [2, 3, 5] => optimal is y0=y1=y2=1, obj = 10!)
    // Pairwise equality merging CANNOT see any equality here (every row is a strict `<=`),
    // whereas Wave 17A Tarjan SCC collapses the entire 3-cycle `{y0, y1, y2}` immediately!
    let lp = LinearProgram::from_triplets(
        3,
        4,
        0.0,
        vec![2.0, 3.0, 5.0],
        vec![0.0; 3],
        vec![1.0; 3],
        vec![f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY, 1.0],
        vec![0.0, 0.0, 0.0, f64::INFINITY],
        vec![true; 3],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, -1.0),
            (1, 1, 1.0),
            (1, 2, -1.0),
            (2, 2, 1.0),
            (2, 0, -1.0),
            (3, 0, 1.0),
            (3, 1, 1.0),
            (3, 2, 1.0),
        ],
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    assert!(
        pre.lp.num_vars <= 1,
        "Tarjan SCC must collapse 3-cycle into <= 1 var, got {}",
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
    assert!(res.violation <= 1e-7);
    assert!((res.primal_obj - 10.0).abs() < 1e-6);

    // Unsatisfiable 2-SAT odd-negation cycle:
    //   y0 == y1, y1 == y2, y2 == 1 - y0  (via inequalities: y0<=y1, y1<=y2, y2+y0<=1, y0+y2>=1, y1>=y0, y2>=y1)
    let lp_infeas = LinearProgram::from_triplets(
        3,
        6,
        0.0,
        vec![1.0; 3],
        vec![0.0; 3],
        vec![1.0; 3],
        vec![
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            1.0,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        vec![0.0, 0.0, 1.0, f64::INFINITY, 0.0, 0.0],
        vec![true; 3],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, -1.0),
            (1, 1, 1.0),
            (1, 2, -1.0),
            (2, 2, 1.0),
            (2, 0, 1.0),
            (3, 2, 1.0),
            (3, 0, 1.0),
            (4, 1, 1.0),
            (4, 0, -1.0),
            (5, 2, 1.0),
            (5, 1, -1.0),
        ],
    );
    assert!(
        matches!(presolve(&lp_infeas), PresolveOutcome::Infeasible),
        "Tarjan SCC must prove unsatisfiable 2-SAT cycle infeasible directly in presolve!"
    );
}

#[test]
fn wave17b_shifted_same_support_row_domination_prunes_redundant_envelopes() {
    // 18 rows over 3 variables `(x0, x1, x2)` (`x0 in [10, 100]`, `x1, x2 in {0, 1}`):
    //   Row 0: 3*x0 + 5*x1 + 7*x2 <= 100 (STRONGEST!)
    //   Rows 1..17: strictly weaker same-support `<=` rows (smaller coeffs & larger RHS) — MUST be pruned!
    let mut lc = vec![f64::NEG_INFINITY; 18];
    let mut uc = Vec::with_capacity(18);
    let mut triplets = Vec::new();
    uc.push(100.0);
    triplets.extend([(0, 0, 3.0), (0, 1, 5.0), (0, 2, 7.0)]);
    for r in 1..18 {
        uc.push(100.0 + (r as f64) * 5.0);
        triplets.extend([
            (r, 0, 3.0 - 0.05 * (r as f64)),
            (r, 1, 5.0 - 0.1 * (r as f64)),
            (r, 2, 7.0 - 0.1 * (r as f64)),
        ]);
    }
    lc[0] = f64::NEG_INFINITY;
    let lp = LinearProgram::from_triplets(
        3,
        18,
        0.0,
        vec![-1.0, -10.0, -12.0],
        vec![10.0, 0.0, 0.0],
        vec![100.0, 1.0, 1.0],
        lc,
        uc,
        vec![false, true, true],
        vec![],
        triplets,
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    assert!(
        pre.lp.num_cons <= 2,
        "Wave 17B row domination must prune all 17 dominated same-support rows, got {}",
        pre.lp.num_cons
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
}

#[test]
fn wave17c_implied_integer_detection_and_scip10_obj_parallelism_cut_scoring() {
    // Continuous `x2` is strictly implied-integer via equality `x2 + 2*y0 + 3*y1 == 10`!
    // Add extra constraints so `x2` isn't trivially degree-1 eliminated before `detect_implied_integers`.
    let lp = LinearProgram::from_triplets(
        3,
        3,
        0.0,
        vec![1.0, 2.0, 3.0],
        vec![0.0, 0.0, 0.0],
        vec![1.0, 1.0, 10.0],
        vec![10.0, 1.0, 2.0],
        vec![10.0, 8.0, 9.0],
        vec![true, true, false],
        vec![],
        vec![
            (0, 0, 2.0),
            (0, 1, 3.0),
            (0, 2, 1.0),
            (1, 0, 1.0),
            (1, 2, 0.5),
            (2, 1, 1.0),
            (2, 2, 0.7),
        ],
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    if let Some(nx2) = pre.orig_to_new[2] {
        assert!(!pre.lp.is_int[nx2], "x2 stays continuous (not branched)");
        assert!(
            pre.implied_int[nx2],
            "Wave 17C must certify x2 as exact implied_int for full MIR cut strength!"
        );
    }

    // Verify SCIP 10.1 `filter_cuts_with_obj` ranks an objective-aligned cut above an orthogonal equal-efficacy cut!
    let x_star = [0.5, 0.5];
    let c = [10.0, 0.0];
    let is_int = [true, true];
    let c_ortho = (vec![(1, 1.0)], f64::NEG_INFINITY, 0.0); // eff = 0.5, obj_par = 0
    let c_align = (vec![(0, 1.0)], f64::NEG_INFINITY, 0.0); // eff = 0.5, obj_par = 1.0!
    let best = filter_cuts_with_obj(vec![c_ortho, c_align], &x_star, &c, &is_int, 1);
    assert_eq!(best.len(), 1);
    assert_eq!(
        best[0].0[0].0, 0,
        "SCIP 10.1 cut scorer must select the objective-parallel cut first!"
    );
}

#[test]
fn wave17_lean4_theorems_23_24_25_present_with_zero_sorry() {
    let presolve =
        std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Presolve.lean"))
            .expect("read Presolve.lean");
    assert!(presolve.contains("theorem implication_cycle_equiv_sound"));
    assert!(presolve.contains("theorem dominated_row_prune_sound"));
    assert!(presolve.contains("theorem implied_integer_equality_sound"));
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
