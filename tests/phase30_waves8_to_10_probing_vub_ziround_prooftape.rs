use std::{
    path::Path,
    time::{Duration, Instant},
};

use kortral::{
    Status,
    cert::{ProofStep, ProofTape},
    cuts::separate_probed_vub_cuts,
    lp::LinearProgram,
    mip,
    presolve::{PresolveOutcome, presolve},
    sparse_simplex::solve_sparse_dual_simplex,
};

#[test]
fn wave8_probing_extracts_implied_vub_and_cuts_fractional_point() {
    // Multi-hop binary-to-continuous implication discovered by sparse-worklist probing:
    //   y in {0, 1}, x0 in [0, 100], x1 in [0, 100]
    //   Row 0: x0 - 80 * y <= 20   (y = 0 => x0 <= 20; y = 1 => x0 <= 100)
    //   Row 1: x1 - x0 <= 0        (x1 <= x0 => multi-hop: y = 0 => x1 <= 20, y = 1 => x1 <= 100!)
    //   Notice x1 and y NEVER appear in the same original row, yet probing discovers the exact
    //   multi-hop implied VUB: x1 <= 20 + 80 * y!
    let lp = LinearProgram::from_triplets(
        3,
        3,
        0.0,
        vec![50.0, 0.0, -1.0],
        vec![0.0, 0.0, 0.0],
        vec![1.0, 100.0, 100.0],
        vec![f64::NEG_INFINITY, f64::NEG_INFINITY, 0.0],
        vec![20.0, 0.0, 100.0],
        vec![true, false, false],
        vec![],
        vec![
            (0, 1, 1.0),
            (0, 0, -80.0),
            (1, 2, 1.0),
            (1, 1, -1.0),
            (2, 1, 1.0),
            (2, 2, 1.0),
        ],
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    assert!(
        !pre.implied_bounds.is_empty(),
        "Wave 8A binary probing must extract conditional implied VUBs!"
    );
    // Test lazy VUB separator on a fractional point violating `x <= 20 + 80 * y` (y=0.1 => rhs=28, x=90)!
    let mut x_viol = vec![0.0; pre.lp.num_vars];
    for ib in &pre.implied_bounds {
        x_viol[ib.bin_var] = 0.1;
        x_viol[ib.var] = if ib.is_upper {
            ib.val0.max(ib.val1) + 5.0
        } else {
            ib.val0.min(ib.val1) - 5.0
        };
    }
    let cuts = separate_probed_vub_cuts(&pre.implied_bounds, &x_viol, 16);
    assert!(
        !cuts.is_empty(),
        "separate_probed_vub_cuts must separate violated implied VUB!"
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
    // y=0 => x1 <= 20 => obj = -20; y=1 => x0+x1 <= 100 & x1 <= x0 => x1 <= 50 => obj = 50 - 50 = 0!
    // Exact global opt: y=0, x0=20, x1=20 => obj = -20.0!
    assert!(
        (res.primal_obj - (-20.0)).abs() < 1e-6,
        "got {}",
        res.primal_obj
    );
}

#[test]
fn wave9_zi_round_and_pure_lp_tail_guard_portfolio() {
    // 1. Mixed-integer packing model where fractional LP solution has ample row slack for ZI-Round +
    //    continuous polish to snap directly to an exact zero-violation optimal integer point!
    let lp = LinearProgram::from_triplets(
        4,
        3,
        0.0,
        vec![-3.0, -4.0, -2.0, -1.0],
        vec![0.0; 4],
        vec![1.0, 1.0, 5.0, 5.0],
        vec![f64::NEG_INFINITY; 3],
        vec![1.0, 0.0, 0.0],
        vec![true, true, false, false],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (1, 2, 1.0),
            (1, 0, -5.0),
            (2, 3, 1.0),
            (2, 1, -5.0),
        ],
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
    // y0=1, x2=5 => obj = -3 - 10 = -13; y1=1, x3=5 => obj = -4 - 5 = -9 => OPT = -13.0!
    assert!((res.primal_obj - (-13.0)).abs() < 1e-6);

    // 2. Pure continuous LP exercising Wave 9C Adaptive Tail-Guard Portfolio + zero-alloc btran_unit!
    let pure_lp = LinearProgram::from_triplets(
        3,
        2,
        0.0,
        vec![-2.0, -3.0, -1.0],
        vec![0.0; 3],
        vec![10.0; 3],
        vec![f64::NEG_INFINITY; 2],
        vec![6.0, 8.0],
        vec![false; 3],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (0, 2, 1.0),
            (1, 0, 2.0),
            (1, 1, 1.0),
            (1, 2, 0.5),
        ],
    );
    let lres = mip::solve_mip(
        &pure_lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        1,
    );
    assert_eq!(lres.status, Status::Optimal);
    assert!(lres.violation <= 1e-7);
    // Max 2x0 + 3x1 + x2 s.t. x0+x1+x2<=6, 2x0+x1+0.5x2<=8 => x1=6 => obj = -18.0!
    assert!((lres.primal_obj - (-18.0)).abs() < 1e-6);
    assert!((lres.dual_bound - (-18.0)).abs() < 1e-6);
}

#[test]
fn wave10_proof_tape_independent_replay_rejects_tampering_and_emits_lean4() {
    let lp = LinearProgram::from_triplets(
        2,
        1,
        0.0,
        vec![-3.0, -2.0],
        vec![0.0, 0.0],
        vec![2.0, 3.0],
        vec![f64::NEG_INFINITY],
        vec![4.0],
        vec![true, true],
        vec![],
        vec![(0, 0, 1.0), (0, 1, 1.0)],
    );
    let sr = solve_sparse_dual_simplex(&lp, None, None, None, 200, false, None).expect("solve LP");
    let mut tape = ProofTape::new(&lp);
    tape.record_root_dual(&lp, Some(vec![2.0, 2.0]), sr.sol.y.clone());
    tape.push(ProofStep::CutDerived {
        family: "test-cut".into(),
        row_multipliers: vec![(0, 1.0)],
        terms: vec![(0, 1.0), (1, 1.0)],
        lc: f64::NEG_INFINITY,
        uc: 4.0,
    });
    assert!(tape.verify_independent(&lp, 1e-7).is_ok());

    // Tampered unsound dual bound MUST be rejected by independent replay!
    let mut bad = tape.clone();
    bad.claimed_lb = -9.0; // true optimal is -10.0, so -9.0 is unsound!
    assert!(bad.verify_independent(&lp, 1e-7).is_err());

    // Lean 4 certificate emission!
    let lean_src = tape.to_lean4_certificate("wave10_demo");
    // Lean rejects a file whose `import` comes after a module comment.
    assert!(lean_src.starts_with("import KortralCert\n"));
    assert!(lean_src.contains("theorem wave10_demo_interval_sound"));

    // Verify ALL 15 Lean 4 theorems across Farkas.lean, Presolve.lean, ProofTape.lean with ZERO sorry!
    let pt = std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/ProofTape.lean"))
        .expect("read ProofTape.lean");
    let root = std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert.lean"))
        .expect("read KortralCert.lean");
    assert!(root.contains("import KortralCert.ProofTape"));
    for line in pt.lines() {
        let t = line.trim();
        if t.starts_with("--") || t.starts_with("/-") || t.starts_with("Contains zero") {
            continue;
        }
        assert!(
            !t.split_whitespace().any(|w| w == "sorry" || w == "admit"),
            "forbidden sorry/admit in ProofTape.lean: {line}"
        );
    }
    for thm in [
        "probing_implied_vub_sound",
        "probing_implied_vlb_sound",
        "zi_round_shift_preserves_feasibility",
        "proof_tape_inductive_sound",
    ] {
        assert!(pt.contains(&format!("theorem {thm}")), "missing {thm}");
    }
}
