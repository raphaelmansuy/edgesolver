//! Regressions for the December 2026 first-principles assessment.
use edgesolver::{Status, fzn_fmt, lp::LinearProgram, lp_fmt, mip, mps};

fn fzn(s: &str) -> edgesolver::Solution {
    fzn_fmt::solve(&fzn_fmt::parse(s).unwrap(), None)
}

#[test]
fn flat_zinc_equality_is_enforced_and_unsupported_semantics_fail_closed() {
    let result = fzn(include_str!("../specs/assessment/equality.fzn"));
    assert_eq!(result.status, Status::Optimal);
    assert_eq!(result.decisions["x"], 1.);
    assert_eq!(result.objectives, [1.]);
    for statement in [
        "constraint unknown(x,1); solve minimize x;",
        "constraint int_eq(x); solve minimize x;",
        "constraint int_lin_eq([1,2],[x],0); solve satisfy;",
        "solve maximize missing;",
        "constraint int_eq(x,1);",
    ] {
        assert!(fzn_fmt::parse(&format!("var 0..1: x; {statement}")).is_err());
    }
}

#[test]
fn reification_is_bidirectional_and_auxiliaries_are_private() {
    for condition in [
        "int_eq_reif(x,y,b)",
        "int_le_reif(x,y,b)",
        "int_lin_le_reif([1],[x],1,b)",
    ] {
        let s = fzn(&format!(
            "var 1..1: x; var 1..1: y; var bool: b;
                constraint {condition}; solve minimize b;"
        ));
        assert_eq!(s.status, Status::Optimal);
        assert_eq!(s.decisions.len(), 3);
        assert_eq!(s.decisions["b"], 1.);
    }
    let s = fzn("var 0..5: x; var 1..1: y; var bool: b;
        constraint int_le_reif(x,y,b); constraint bool_eq(b,false); solve minimize x;");
    assert_eq!(s.objectives, [2.]);
}

#[test]
fn extrema_must_equal_an_operand_even_with_an_adverse_objective() {
    for (predicate, sense, want) in [("int_max", "maximize", 3.), ("int_min", "minimize", 1.)] {
        let s = fzn(&format!(
            "var 1..1: x; var 3..3: y; var 0..8: z;
                constraint {predicate}(x,y,z); solve {sense} z;"
        ));
        assert_eq!(s.objectives, [want]);
    }
}

#[test]
fn primal_validation_covers_integrality_box_bounds_and_nonfinite_values() {
    let lp = LinearProgram::from_triplets(
        2,
        1,
        0.,
        vec![1., 1.],
        vec![0.; 2],
        vec![1.; 2],
        vec![1.],
        vec![1.],
        vec![true; 2],
        vec![],
        vec![(0, 0, 1.), (0, 1, 1.)],
    );
    assert!(mip::eval_primal(&lp, &[0.0000518491, 0.9999481509]).0 > 5e-5);
    assert_eq!(mip::eval_primal(&lp, &[2., -1.]).0, 1.);
    assert_eq!(mip::eval_primal(&lp, &[0., 1.]), (0., 1.));
    for x in [&[0.][..], &[f64::NAN, 0.], &[0., f64::INFINITY]] {
        assert!(mip::eval_primal(&lp, x).0.is_infinite());
    }
}

#[test]
fn unbounded_lp_requires_a_feasible_base_and_improving_ray() {
    let src = include_str!("../specs/assessment/unbounded.lp");
    let p = lp_fmt::parse(src).unwrap();
    let s = mps::solve(&p, 0, None);
    assert_eq!(s.status, Status::Unbounded);
    assert!(s.objective.is_none());
    assert!(s.decisions["x"] >= 1.);
    assert_eq!(s.unbounded_ray.unwrap()["x"], 1.);
    let boxed = lp_fmt::parse(&src.replace(" x >= 0", " 0 <= x <= 3")).unwrap();
    let s = mps::solve(&boxed, 0, None);
    assert_eq!(s.status, Status::Optimal);
    assert_eq!(s.objective, Some(-3.));
    assert_eq!(s.method, "rpdhg-lp");
    assert!(s.unbounded_ray.is_none());
}

#[test]
fn cancellation_cannot_make_a_lower_bound_exceed_an_attained_minimum() {
    let n = 8193;
    let offset = (1_u64 << 54) as f64;
    for j in [0, n / 2, n - 1] {
        let mut c = vec![-1.; n];
        c[j] = -offset;
        let lp = LinearProgram::from_triplets(
            n,
            0,
            offset,
            c,
            vec![0.; n],
            vec![1.; n],
            vec![],
            vec![],
            vec![false; n],
            vec![],
            vec![],
        );
        assert_eq!(mip::eval_primal(&lp, &vec![1.; n]).1, -8192.);
        let bound = lp.safe_dual_bound(&[], &lp.lx, &lp.ux);
        assert!((-8192.00001..=-8192.).contains(&bound), "{bound}");
    }
}

#[cfg(feature = "vipr")]
#[test]
fn vipr_reconstructs_a_complete_tree_and_rejects_incomplete_and_inexact_claims() {
    let lp = LinearProgram::from_triplets(
        3,
        1,
        0.,
        vec![2., 3., 2.],
        vec![0.; 3],
        vec![1.; 3],
        vec![1.5],
        vec![f64::INFINITY],
        vec![true; 3],
        vec![],
        vec![(0, 0, 2.), (0, 1, 2.), (0, 2, 2.)],
    );
    let (_, cert) = mip::solve_mip_with_vipr(&lp, true, 0, None, 500);
    let mut cert = cert.unwrap();
    let text = cert.to_vipr_string(&lp).unwrap();
    for token in [
        "INT 3",
        "OBJ min",
        "CON 7 6",
        "RTP range 2 2",
        "{ asm }",
        "{ lin ",
        "{ uns ",
    ] {
        assert!(text.contains(token), "{text}");
    }
    let mut bad = cert.clone();
    bad.leaves[0].dual_y[0] = f64::NAN;
    assert!(bad.to_vipr_string(&lp).is_err());
    cert.leaves.pop();
    assert!(cert.to_vipr_string(&lp).is_err());
    let p = lp_fmt::parse(
        "Minimize\n obj: x\nSubject To\n c: x >= 1.000000001\nBounds\n 0 <= x <= 2\nEnd",
    )
    .unwrap();
    let bad = edgesolver::cert::ViprCertificate::from_root_dual(&p.lp, Some(vec![1.]), vec![1.]);
    assert!(bad.to_vipr_string(&p.lp).is_err());
}

#[test]
fn objective_offsets_and_nonfinite_coefficients_are_not_silently_lost() {
    let src = "NAME demo\nROWS\n N cost\n G floor\nCOLUMNS\n x cost 2 floor 1\nRHS\n rhs floor 1 cost -0.5\nBOUNDS\n BV b x\nENDATA\n";
    let model = mps::parse(src).unwrap();
    assert!(!model.integer_obj);
    assert_eq!(mps::solve(&model, 0, None).objective, Some(2.5));
    assert!(mps::parse(&src.replace("floor 1", "floor NaN")).is_err());
}

#[test]
fn scalar_operands_and_interval_sets_are_checked_without_enumeration() {
    let s = fzn(
        "var 0..5: x; constraint set_in(x,1..1000000000); constraint int_lt(x,4); constraint int_ne(x,3); solve maximize x;",
    );
    assert_eq!(s.objectives, [2.]);
    assert_eq!(s.decisions.len(), 1);
}
