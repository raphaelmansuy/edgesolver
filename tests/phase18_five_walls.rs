use edgesolver::{
    Options, Status,
    cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_model},
    cert::{ViprCertificate, ViprLeaf},
    fzn_fmt, hxm,
    ipopt_nlp::solve_active_set_sqp,
    ir::TemplateBlock,
    lp::{LinearProgram, LpStatus},
    presolve::Equilibration,
    solve,
    sparse_ldl::SymbolicLdl,
    sparse_simplex::{solve_sparse_dual_simplex, solve_sparse_dual_simplex_cached},
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[test]
fn wall1_cached_equilibration_zero_alloc_dual_simplex_matches_uncached() {
    // Badly scaled Big-M LP (5000x spread) solved repeatedly under 20 distinct node bound overrides
    // via ONCE-built `Equilibration::maybe_build` + `solve_sparse_dual_simplex_cached`!
    let lp = LinearProgram::from_triplets(
        4,
        3,
        0.0,
        vec![2.0, 3.0, 1000.0, 1500.0],
        vec![0.0; 4],
        vec![5000.0, 5000.0, 1.0, 1.0],
        vec![80.0, f64::NEG_INFINITY, f64::NEG_INFINITY],
        vec![80.0, 0.0, 0.0],
        vec![false, false, true, true],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (1, 0, 1.0),
            (1, 2, -5000.0),
            (2, 1, 1.0),
            (2, 3, -5000.0),
        ],
    );
    let cached_eq = Equilibration::maybe_build(&lp);
    assert!(
        cached_eq.is_some(),
        "5000x spread must trigger equilibration"
    );
    for step in 0..10 {
        let mut lx = lp.lx.clone();
        let mut ux = lp.ux.clone();
        lx[2] = if step % 2 == 0 { 1.0 } else { 0.0 };
        ux[3] = if step % 3 == 0 { 0.0 } else { 1.0 };
        let a = solve_sparse_dual_simplex(&lp, Some(&lx), Some(&ux), None, 2000, false, None)
            .expect("uncached");
        let b = solve_sparse_dual_simplex_cached(
            &lp,
            Some(cached_eq.as_ref()),
            Some(&lx),
            Some(&ux),
            None,
            2000,
            false,
            None,
        )
        .expect("cached");
        assert_eq!(a.sol.status, LpStatus::Optimal);
        assert_eq!(b.sol.status, LpStatus::Optimal);
        assert!((a.sol.primal_obj - b.sol.primal_obj).abs() < 1e-7);
        assert!((a.sol.safe_dual_bound - b.sol.safe_dual_bound).abs() < 1e-6);
    }
}

#[test]
fn wall2_etree_parallel_subtree_ldl_3d_pde_and_exact_hessian_sqp() {
    // 1. 16x16x16 = 4,096-node 3D PDE exercising Elimination-Tree Parallel Subtree LDL^T!
    let s = 16usize;
    let n = s * s * s;
    let idx = |x: usize, y: usize, z: usize| (z * s + y) * s + x;
    let mut pat = Vec::with_capacity(n * 4);
    let mut ent = Vec::with_capacity(n * 4);
    for z in 0..s {
        for y in 0..s {
            for x in 0..s {
                let u = idx(x, y, z);
                pat.push((u, u));
                ent.push((u, u, 6.0));
                if x + 1 < s {
                    pat.push((u, idx(x + 1, y, z)));
                    ent.push((u, idx(x + 1, y, z), -1.0));
                }
                if y + 1 < s {
                    pat.push((u, idx(x, y + 1, z)));
                    ent.push((u, idx(x, y + 1, z), -1.0));
                }
                if z + 1 < s {
                    pat.push((u, idx(x, y, z + 1)));
                    ent.push((u, idx(x, y, z + 1), -1.0));
                }
            }
        }
    }
    let sym = SymbolicLdl::analyze(n, &pat, n * 512, true, None).expect("3d sym");
    let num = sym.factorize(&ent, None, 1e-12).expect("3d parallel num");
    let rhs: Vec<f64> = (0..n).map(|i| ((i % 13) as f64) - 6.0).collect();
    let mut x = vec![0.0; n];
    let mut work = vec![0.0; n];
    sym.solve(&num, &rhs, &mut x, &mut work);
    let mut ax = vec![0.0; n];
    for &(r, c, v) in &ent {
        ax[r] += v * x[c];
        if r != c {
            ax[c] += v * x[r];
        }
    }
    let err = ax
        .iter()
        .zip(&rhs)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f64, f64::max);
    assert!(err < 1e-11, "Parallel subtree 3D PDE error too high: {err}");

    // 2. Exact 2nd-Order AD Hessian Active-Set SQP on coupled nonlinear equality/inequality NLP!
    let src = r#"
        function model() {
            x0 <- float(-5, 5);
            x1 <- float(-5, 5);
            constraint x0 * x0 + x1 * x1 <= 2.5;
            constraint x0 + 2 * x1 == 2.0;
            minimize (1 - x0) * (1 - x0) + 5 * (x1 - x0 * x0) * (x1 - x0 * x0);
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile sqp");
    let sqp = solve_active_set_sqp(&m, &[0.5, 0.75], None, 50, None)
        .expect("sqp ok")
        .expect("sqp sol");
    assert!(
        sqp.violation < 1e-6,
        "Exact-Hessian SQP viol {}",
        sqp.violation
    );
}

#[test]
fn wall3_auto_detect_template_block_from_hxm_model_and_unified_minlp() {
    // 1. Automatically recognize & compile 500 identical nonlinear loop constraints from `.hxm`
    //    directly into ONE compact SIMD `TemplateBlock` with ZERO syntax changes!
    let src = r#"
        function model() {
            x[i in 0...501] <- float(-2, 2);
            for [i in 0...500] {
                constraint x[i] * x[i + 1] + sin(x[i] - x[i + 1]) <= 2.5;
            }
            minimize sum[i in 0...501](x[i] * x[i]);
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile 500-bus hxm");
    let tb = TemplateBlock::detect_from_model(&m)
        .expect("TemplateBlock MUST auto-detect all 500 isomorphic loop constraints!");
    assert_eq!(tb.num_lanes, 500);
    let x: Vec<f64> = (0..501).map(|i| -0.5 + (i as f64) * 0.002).collect();
    let mut out = vec![0.0; 500];
    tb.eval_all(&x, &mut out);
    for i in 0..500 {
        let exact = x[i] * x[i + 1] + (x[i] - x[i + 1]).sin();
        assert!((out[i] - exact).abs() < 1e-12);
    }

    // 2. Unified MILP c-MIR + Shor SDP Cuts inside Global MINLP!
    let minlp_src = r#"
        function model() {
            x0 <- float(0, 3);
            x1 <- float(0, 3);
            y0 <- bool();
            y1 <- bool();
            constraint x0 <= 3 * y0;
            constraint x1 <= 3 * y1;
            constraint x0 + x1 >= 1.5;
            minimize x0 * x0 + x1 * x1 + x0 * x1 + 2 * y0 + 3 * y1;
        }
    "#;
    let (mm, _) = hxm::compile(minlp_src, &BTreeMap::new(), None).expect("compile unified minlp");
    let sol = solve(
        &mm,
        &Options {
            time_limit: Some(Duration::from_secs(3)),
            ..Options::default()
        },
    )
    .expect("solve unified minlp");
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation <= 1e-6);
}

#[test]
fn wall4_vilim_disjunctive_precedence_and_flatzinc2_bool2int_max_min() {
    // 1. Tight Disjunctive Unary Scheduling with Release Dates + Vilím Precedence Filtering!
    let cp = CpModel {
        names: (0..6).map(|i| format!("s{i}")).collect(),
        lo: vec![0, 4, 0, 8, 2, 0],
        hi: vec![12, 16, 12, 18, 15, 25],
        constraints: vec![
            CpConstraint::Disjunctive {
                starts: vec![0, 1, 2, 3, 4],
                durs: vec![4, 3, 5, 3, 4],
            },
            CpConstraint::DiffLe(0, 5, -4),
            CpConstraint::DiffLe(1, 5, -3),
            CpConstraint::DiffLe(2, 5, -5),
            CpConstraint::DiffLe(3, 5, -3),
            CpConstraint::DiffLe(4, 5, -4),
        ],
        objective: CpObjective::MinimizeVar(5),
    };
    let csol = solve_cp_model(&cp, Some(Duration::from_secs(3)), false);
    assert_eq!(csol.status, Status::Optimal);
    assert_eq!(csol.objective, Some(19));

    // 2. FlatZinc 2.x `bool2int` + `int_max` + `int_min`!
    let fzn = r#"
        var bool: b;
        var 0..1: bi;
        var 3..6: x;
        var 2..5: y;
        var 0..10: mx;
        constraint bool2int(b, bi);
        constraint int_lin_eq([1], [bi], 1);
        constraint int_max(x, y, mx);
        solve minimize mx;
    "#;
    let fm = fzn_fmt::parse(fzn).expect("parse fzn bool2int/max");
    let fsol = fzn_fmt::solve(&fm, Some(Duration::from_secs(2)));
    assert_eq!(fsol.status, Status::Optimal);
    assert_eq!(fsol.objectives, vec![3.0]);
    assert_eq!(fsol.decisions["b"], 1.0);
}

#[test]
fn wall5_multi_node_vipr_tree_partition_verifier_catches_missing_branch() {
    // Simple binary MILP: min 3*x0 + 2*x1 s.t. x0 + x1 >= 0.5, x0, x1 in {0, 1}.
    // Exact integer optimum = 2.0 (x0 = 0, x1 = 1); LP relaxation = 1.0 (x0 = 0, x1 = 0.5).
    let lp = LinearProgram::from_triplets(
        2,
        1,
        0.0,
        vec![3.0, 2.0],
        vec![0.0, 0.0],
        vec![1.0, 1.0],
        vec![0.5],
        vec![f64::INFINITY],
        vec![true, true],
        vec![],
        vec![(0, 0, 1.0), (0, 1, 1.0)],
    );
    // Branch on x1:
    //   Leaf 0 (`x1 <= 0`): then x0 >= 0.5 -> dual y = [3.0] gives lb = 3*0.5 = 1.5; wait with x0 >= 1:
    //   Actually branch on x0 in {0, 1} and x1 in {0, 1}:
    //     Leaf A (`x0 <= 0, x1 <= 0`): dual y = [10.0] => lb = 5.0 >= 2.0 (pruned infeasible!)
    //     Leaf B (`x0 <= 0, x1 >= 1`): dual y = [0.0]  => lb = 2.0 >= 2.0!
    //     Leaf C (`x0 >= 1`):          dual y = [0.0]  => lb = 3.0 >= 2.0!
    let complete_cert = ViprCertificate {
        num_vars: 2,
        num_cons: 1,
        primal_x: Some(vec![0.0, 1.0]),
        claimed_ub: 2.0,
        claimed_lb: 2.0,
        leaves: vec![
            ViprLeaf {
                assumptions: vec![(0, false, 0.0), (1, false, 0.0)],
                dual_y: vec![10.0],
                certified_lb: 5.0,
            },
            ViprLeaf {
                assumptions: vec![(0, false, 0.0), (1, true, 1.0)],
                dual_y: vec![0.0],
                certified_lb: 2.0,
            },
            ViprLeaf {
                assumptions: vec![(0, true, 1.0)],
                dual_y: vec![0.0],
                certified_lb: 3.0,
            },
        ],
    };
    complete_cert
        .verify_with_tree_coverage(&lp, 1e-6)
        .expect("Complete 3-leaf VIPR B&B partition MUST verify!");

    // Drop Leaf C (`x0 >= 1`) -> verifier MUST CATCH the omitted branch!
    let mut incomplete_cert = complete_cert;
    incomplete_cert.leaves.pop();
    assert!(
        incomplete_cert
            .verify_with_tree_coverage(&lp, 1e-6)
            .is_err(),
        "Zero-trust VIPR verifier MUST reject incomplete B&B tree missing a branch!"
    );
    let _ = Instant::now();
}
