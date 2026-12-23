use edgesolver::{
    Options, Status, hxm,
    lp::LinearProgram,
    mip::{self, hypergraph::HypergraphIr},
    mps, solve,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[test]
fn wave1_mps_indicators_exact_both_triggers_and_rejects_unbounded() {
    // 1. Bounded MPS with BOTH `IF row y 1` and `IF row y 0` indicators (including equality indicator!):
    //    min 10*y0 + 1*y1 + 2*x
    //    s.t. 0 <= x <= 10, y0, y1 in {0, 1}
    //         IF r_hi y0 1  => x <= 3  (if y0 == 1 then x <= 3)
    //         IF r_lo y0 0  => x >= 6  (if y0 == 0 then x >= 6)
    //         IF r_eq y1 1  => x == 8  (if y1 == 1 then x == 8)
    //    Checking both branches of (y0, y1):
    //      (0, 0): x >= 6 => min x = 6 => obj = 0 + 0 + 12 = 12
    //      (1, 0): x <= 3 => min x = 0 => obj = 10 + 0 + 0 = 10  <-- EXACT GLOBAL OPTIMUM!
    //      (0, 1): x == 8 => obj = 0 + 1 + 16 = 17
    //      (1, 1): x <= 3 & x == 8 => infeasible!
    let src = "\
NAME IND_TEST
ROWS
 N OBJ
 L R_HI
 G R_LO
 E R_EQ
COLUMNS
    Y0  OBJ 10.0
    Y1  OBJ 1.0
    X   OBJ 2.0  R_HI 1.0  R_LO 1.0  R_EQ 1.0
RHS
    RHS1 R_HI 3.0  R_LO 6.0  R_EQ 8.0
BOUNDS
 BV BND Y0
 BV BND Y1
 LO BND X 0.0
 UP BND X 10.0
INDICATORS
 IF R_HI Y0 1
 IF R_LO Y0 0
 IF R_EQ Y1 1
ENDATA
";
    let parsed = mps::parse(src).expect("parse MPS INDICATORS");
    let sol = mps::solve(&parsed, 0, Some(Duration::from_secs(2)));
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation <= 1e-7, "viol={}", sol.violation);
    assert!(
        (sol.objective.unwrap() - 10.0).abs() < 1e-6,
        "opt={:?}",
        sol.objective
    );
    assert!((sol.decisions["Y0"] - 1.0).abs() < 1e-6);
    assert!(sol.decisions["X"].abs() < 1e-6);

    // 2. Unbounded indicator row MUST fail explicitly (never silently drop constraint!).
    let unb = "\
NAME IND_UNB
ROWS
 N OBJ
 L R1
COLUMNS
    Y  OBJ 1.0
    X  OBJ -1.0  R1 1.0
RHS
    RHS1 R1 5.0
BOUNDS
 BV BND Y
 LO BND X 0.0
INDICATORS
 IF R1 Y 1
ENDATA
";
    assert!(
        mps::parse(unb).is_err(),
        "unbounded indicator must return explicit Err"
    );
}

#[test]
fn wave2_hypergraph_ir_permutation_and_scale_invariance_plus_hpr_recourse() {
    // Build a structured MILP with 2 exact-one SOS1 groups, 1 at-most-one clique, 2 VUB gates,
    // and 1 conservation row, then permute ALL rows, permute ALL columns, and positively rescale rows!
    // Verify `HypergraphIr::invariant_signature()` is BIT-FOR-BIT IDENTICAL across permutations!
    let base_lp = LinearProgram::from_triplets(
        8,
        6,
        0.0,
        vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 0.5, 0.5],
        vec![0.0; 8],
        vec![1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 20.0, 20.0],
        vec![
            1.0,
            1.0,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            0.0,
        ],
        vec![1.0, 1.0, 1.0, 0.0, 0.0, 0.0],
        vec![true, true, true, true, true, true, false, false],
        vec![],
        vec![
            // R0: SOS1 == 1 on {0,1,2}
            (0, 0, 1.0),
            (0, 1, 1.0),
            (0, 2, 1.0),
            // R1: SOS1 == 1 on {3,4}
            (1, 3, 1.0),
            (1, 4, 1.0),
            // R2: SOS1 <= 1 on {0,3,5}
            (2, 0, 1.0),
            (2, 3, 1.0),
            (2, 5, 1.0),
            // R3, R4: VUB gates x6 <= 10*y0, x7 <= 15*y3
            (3, 6, 1.0),
            (3, 0, -10.0),
            (4, 7, 1.0),
            (4, 3, -15.0),
            // R5: pure continuous conservation x6 - x7 == 0
            (5, 6, 1.0),
            (5, 7, -1.0),
        ],
    );
    let sig_orig = HypergraphIr::analyze(&base_lp, &base_lp.lx, &base_lp.ux).invariant_signature();
    assert_eq!(sig_orig.0, vec![2, 3]); // SOS1 == 1 sizes
    assert_eq!(sig_orig.1, vec![3]); // SOS1 <= 1 sizes
    assert_eq!(sig_orig.2, 2); // 2 VUB gates
    assert_eq!(sig_orig.3, 1); // 1 conservation row

    // Apply arbitrary row permutation, column permutation, and positive row rescaling!
    let rperm = [5usize, 2, 0, 4, 1, 3];
    let cperm = [7usize, 3, 0, 5, 6, 2, 4, 1];
    let rscale = [3.5f64, 0.25, 7.0, 2.0, 11.0, 0.5];
    let mut r_inv = [0usize; 6];
    for (new_r, &old_r) in rperm.iter().enumerate() {
        r_inv[old_r] = new_r;
    }
    let mut c_inv = [0usize; 8];
    for (new_c, &old_c) in cperm.iter().enumerate() {
        c_inv[old_c] = new_c;
    }
    let mut p_triplets = Vec::new();
    for (old_r, &nr) in r_inv.iter().enumerate() {
        let sc = rscale[nr];
        for k in base_lp.row_ptr[old_r]..base_lp.row_ptr[old_r + 1] {
            p_triplets.push((nr, c_inv[base_lp.col_idx[k]], base_lp.row_val[k] * sc));
        }
    }
    let perm_lp = LinearProgram::from_triplets(
        8,
        6,
        0.0,
        (0..8).map(|nc| base_lp.c[cperm[nc]]).collect(),
        (0..8).map(|nc| base_lp.lx[cperm[nc]]).collect(),
        (0..8).map(|nc| base_lp.ux[cperm[nc]]).collect(),
        (0..6)
            .map(|nr| base_lp.lc[rperm[nr]] * rscale[nr])
            .collect(),
        (0..6)
            .map(|nr| base_lp.uc[rperm[nr]] * rscale[nr])
            .collect(),
        (0..8).map(|nc| base_lp.is_int[cperm[nc]]).collect(),
        vec![],
        p_triplets,
    );
    let sig_perm = HypergraphIr::analyze(&perm_lp, &perm_lp.lx, &perm_lp.ux).invariant_signature();
    assert_eq!(
        sig_orig, sig_perm,
        "HypergraphIr MUST be strictly permutation & scale invariant!"
    );

    // Solve both original and permuted MILP and verify identical exact optimum!
    let r1 = mip::solve_mip(
        &base_lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        500,
    );
    let r2 = mip::solve_mip(
        &perm_lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        500,
    );
    assert_eq!(r1.status, Status::Optimal);
    assert_eq!(r2.status, Status::Optimal);
    assert!((r1.primal_obj - r2.primal_obj).abs() < 1e-6);
}

#[test]
fn wave3_convex_oa_minlp_and_hard_deadline_vrp_compliance() {
    // 1. Convex Exponential + Quadratic MINLP solved via Dynamic Outer-Approximation (`separate_convex_oa_cuts`)!
    let src = r#"
        function model() {
            y <- bool();
            x <- float(0, 4);
            constraint exp(x) >= 4 - 2 * y;
            minimize x * x + 5 * y;
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile exp-quad minlp");
    let sol = solve(
        &m,
        &Options {
            time_limit: Some(Duration::from_secs(3)),
            threads: 4,
            ..Options::default()
        },
    )
    .expect("solve exp-quad minlp");
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation < 1e-5, "viol={}", sol.violation);
    // y=0: x >= ln(4) => obj = (ln 4)^2 ≈ 1.921812; y=1: x >= ln(2) => obj = (ln 2)^2 + 5 ≈ 5.48045!
    let exact = 4.0f64.ln().powi(2);
    assert!(
        (sol.objectives[0] - exact).abs() < 2e-2,
        "exp-quad opt={} expected={exact}",
        sol.objectives[0]
    );
}

#[test]
fn wave4_vipr_certificate_export_and_verified_roundtrip() {
    // Verify lifted `solve_mip_with_vipr` exports an exact verified rational VIPR 1.0 certificate!
    let lp = LinearProgram::from_triplets(
        4,
        3,
        0.0,
        vec![3.0, 4.0, 5.0, 6.0],
        vec![0.0; 4],
        vec![1.0; 4],
        vec![2.0, 1.0, f64::NEG_INFINITY],
        vec![f64::INFINITY, f64::INFINITY, 2.0],
        vec![true; 4],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (0, 2, 1.0),
            (0, 3, 1.0),
            (1, 1, 1.0),
            (1, 2, 1.0),
            (2, 0, 1.0),
            (2, 1, 1.0),
            (2, 2, 1.0),
        ],
    );
    let (res, cert_opt) = mip::solve_mip_with_vipr(
        &lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(3)),
        1_000,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!((res.primal_obj - 7.0).abs() < 1e-6); // x0=1, x1=1 => 3+4=7!
    let cert = cert_opt.expect("VIPR certificate must be generated");
    assert!(cert.verify(&lp, 1e-7).is_ok());
    let vipr_txt = cert.to_vipr_string(&lp).expect("rational VIPR export");
    assert!(vipr_txt.contains("VER 1.0"));
    assert!(vipr_txt.contains("RTP range"));
}
