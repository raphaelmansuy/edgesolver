use edgesolver::{
    Options, Status,
    cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_model, solve_cp_portfolio},
    clauses::{BoundLit, WatchedClauseDb},
    fzn_fmt, hxm,
    ir::TemplateBlock,
    lp::LinearProgram,
    mip,
    presolve::{PresolveOutcome, presolve},
    solve,
    sparse_ldl::SymbolicLdl,
    vrp_cg::cvrp_bpc_exact_bound,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[test]
fn wave_a_watched_clause_db_and_presolve5_savelsbergh_coeff_tightening() {
    // 1. WatchedClauseDb O(1) dirty-variable propagation + unit pruning!
    let mut db = WatchedClauseDb::new(4);
    // Forbid (x0 >= 1 AND x1 >= 1), and forbid (x1 <= 0 AND x2 >= 1)
    db.learn_bound_clause(vec![
        BoundLit {
            var: 0,
            is_lower: true,
            bound: 1.0,
        },
        BoundLit {
            var: 1,
            is_lower: true,
            bound: 1.0,
        },
    ]);
    db.learn_bound_clause(vec![
        BoundLit {
            var: 1,
            is_lower: false,
            bound: 0.0,
        },
        BoundLit {
            var: 2,
            is_lower: true,
            bound: 1.0,
        },
    ]);
    let mut lx = vec![1.0, 0.0, 0.0, 0.0]; // branch x0 = 1!
    let mut ux = vec![1.0, 1.0, 1.0, 1.0];
    assert!(db.propagate_dirty(&[0], &mut lx, &mut ux));
    // Chain fires automatically: x0=1 => x1=0 => x2=0!
    assert_eq!(ux[1], 0.0);
    assert_eq!(ux[2], 0.0);

    // 2. Presolve 5.0 Savelsbergh (1994) Exact Binary Coefficient Tightening:
    //    `5*x0 + 2*x1 + 2*x2 <= 6`, x in {0,1}^3!
    //    When x0=0, max_rest = 2 + 2 = 4 < 6 (delta = 2) -> tightens to `3*x0 + 2*x1 + 2*x2 <= 4`!
    //    LP relaxation of `max x0 + 0.5*x1 + 0.5*x2` drops from 2.0 (original) to strictly tighter 1.5!
    let lp = LinearProgram::from_triplets(
        3,
        1,
        0.0,
        vec![-1.0, -0.5, -0.5],
        vec![0.0; 3],
        vec![1.0; 3],
        vec![f64::NEG_INFINITY],
        vec![6.0],
        vec![true; 3],
        vec![],
        vec![(0, 0, 5.0), (0, 1, 2.0), (0, 2, 2.0)],
    );
    match presolve(&lp) {
        PresolveOutcome::Reduced(pm) => {
            assert!(
                pm.bigm_tightened >= 1,
                "Presolve 5.0 must tighten binary coeff & RHS via Savelsbergh!"
            );
            assert!(
                pm.lp.uc[0] <= 4.0 + 1e-6,
                "RHS must tighten from 6 -> 4, got {}",
                pm.lp.uc[0]
            );
            let r = mip::solve_mip(&lp, false, 0, None, 100);
            assert_eq!(r.status, Status::Optimal);
            assert!((r.primal_obj - (-1.0)).abs() < 1e-6);
        }
        PresolveOutcome::Infeasible => panic!("feasible"),
    }
}

#[test]
fn wave_a_cdcl_embedded_lp_theory_and_minizinc_diffn_lex_count() {
    // 1. 2D Non-Overlapping Rectangles (`fzn_diffn`) + `fzn_lex_lesseq_int` + `fzn_count_eq`!
    //    Pack three 2x2 squares inside a 4x4 grid (`x, y in 0..2`) with lex symmetry breaking!
    let fzn = r#"
        var 0..2: x1; var 0..2: x2; var 0..2: x3;
        var 0..2: y1; var 0..2: y2; var 0..2: y3;
        var 0..3: cnt0;
        constraint fzn_diffn([x1, x2, x3], [y1, y2, y3], [2, 2, 2], [2, 2, 2]);
        constraint fzn_lex_lesseq_int([x1, y1], [x2, y2]);
        constraint fzn_count_eq([x1, x2, x3], 0, cnt0);
        solve maximize cnt0;
    "#;
    let model = fzn_fmt::parse(fzn).expect("parse diffn+lex+count fzn");
    let sol = solve_cp_model(&model, Some(Duration::from_secs(3)), false);
    assert_eq!(sol.status, Status::Optimal);
    // At most two 2x2 squares fit at x=0 inside y in [0..4] (y=0 and y=2), so max cnt0 == 2!
    assert_eq!(sol.objective, Some(2));
    // Verify 2D non-overlap & lex order independently!
    let xs = [sol.values[0], sol.values[1], sol.values[2]];
    let ys = [sol.values[3], sol.values[4], sol.values[5]];
    for i in 0..3 {
        for j in (i + 1)..3 {
            let sep = xs[i] + 2 <= xs[j]
                || xs[j] + 2 <= xs[i]
                || ys[i] + 2 <= ys[j]
                || ys[j] + 2 <= ys[i];
            assert!(sep, "2D squares {i} and {j} overlapped: {xs:?} {ys:?}");
        }
    }
    assert!((xs[0], ys[0]) <= (xs[1], ys[1]));

    // 2. Embedded `LinearLpTheory` inside `solve_cp_portfolio` on linear cost knapsack!
    let cp_lin = CpModel {
        names: (0..5).map(|i| format!("x{i}")).collect(),
        lo: vec![0; 5],
        hi: vec![3; 5],
        constraints: vec![
            CpConstraint::LinearLe(vec![(0, 2), (1, 3), (2, 4), (3, 5), (4, 1)], 10),
            CpConstraint::LinearLe(vec![(0, -1), (1, -1), (2, -1), (3, -1), (4, -1)], -3),
        ],
        objective: CpObjective::MinimizeLinear(vec![(0, 4), (1, 3), (2, 2), (3, 5), (4, 1)], 0),
    };
    let csol = solve_cp_portfolio(&cp_lin, Some(Duration::from_secs(3)), 4);
    assert_eq!(csol.status, Status::Optimal);
    assert_eq!(csol.objective, Some(3)); // x4=3, rest=0 => obj=3!
}

#[test]
fn wave_b_sparse_vertex_local_lm_r1c_proves_a_n44_k7_optimal() {
    // Real 44-stop Augerat CVRPLIB instance `A-n44-k7` (BKS = 937):
    // Sparse Vertex-Local `<= 32` global `lm-R1C` + RCAF + Exact Route Enumeration closes `937/937` (0.00%)!
    let Ok(src) = std::fs::read_to_string("tmp/vendor/A-n44-k7.vrp") else {
        return;
    };
    let mut cap = 0i32;
    let mut coords: Vec<(f64, f64)> = Vec::new();
    let mut dems: Vec<i32> = Vec::new();
    let mut mode = 0u8;
    for line in src.lines() {
        let l = line.trim();
        if l.starts_with("CAPACITY") {
            cap = l.split(':').next_back().unwrap().trim().parse().unwrap();
        } else if l.starts_with("NODE_COORD_SECTION") {
            mode = 1;
        } else if l.starts_with("DEMAND_SECTION") {
            mode = 2;
        } else if l.starts_with("DEPOT_SECTION") || l.starts_with("EOF") {
            mode = 0;
        } else if mode == 1 {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.len() >= 3 {
                coords.push((p[1].parse().unwrap(), p[2].parse().unwrap()));
            }
        } else if mode == 2 {
            let p: Vec<&str> = l.split_whitespace().collect();
            if p.len() >= 2 {
                dems.push(p[1].parse().unwrap());
            }
        }
    }
    let n = coords.len() - 1;
    let mut pts = coords[1..].to_vec();
    pts.push(coords[0]);
    let stride = n + 1;
    let mut cost = vec![0i32; stride * stride];
    for i in 0..stride {
        for j in 0..stride {
            cost[i * stride + j] = (pts[i].0 - pts[j].0).hypot(pts[i].1 - pts[j].1).round() as i32;
        }
    }
    let (lb, ub, nodes) =
        cvrp_bpc_exact_bound(n, &cost, &dems[1..], cap, 937, &[], Duration::from_secs(3))
            .expect("bpc A-n44-k7");
    assert_eq!(lb, 937, "A-n44-k7 must close to exact 937! lb={lb}");
    assert_eq!(ub, 937);
    eprintln!("[SPARSE LM-R1C A-n44-k7] PROVED EXACT 937/937 (0.00%) in {nodes} nodes!");
}

#[test]
fn wave_c_template_block_2nd_order_hvp_and_8col_supernode_3d_pde_and_odd_cube_minlp() {
    // 1. Exact 2nd-Order Forward-Over-Reverse `TemplateBlock::eval_hvp` vs central finite-diff gradient!
    let src = r#"
        function model() {
            x[i in 0...17] <- float(-2, 2);
            for [i in 0...16] {
                constraint x[i] * x[i + 1] + sin(x[i] - x[i + 1]) + exp(0.2 * x[i]) == 1.0;
            }
            minimize sum[i in 0...17](x[i] * x[i]);
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile 16-lane trig");
    let tb = TemplateBlock::detect_from_model(&m).expect("detect TemplateBlock");
    let x: Vec<f64> = (0..17).map(|i| 0.3 + 0.05 * (i as f64)).collect();
    let dx: Vec<f64> = (0..17)
        .map(|i| if i % 2 == 0 { 0.7 } else { -0.4 })
        .collect();
    let w: Vec<f64> = (0..16).map(|i| 0.5 + 0.1 * (i as f64)).collect();
    let mut hvp_ad = vec![0.0; 17];
    tb.eval_hvp(&x, &w, &dx, &mut hvp_ad);

    let eps = 1e-6;
    let xp: Vec<f64> = x.iter().zip(&dx).map(|(&a, &b)| a + eps * b).collect();
    let xm: Vec<f64> = x.iter().zip(&dx).map(|(&a, &b)| a - eps * b).collect();
    let (mut gp, mut gm, mut out) = (vec![0.0; 17], vec![0.0; 17], vec![0.0; 16]);
    tb.eval_and_grad(&xp, &w, &mut out, &mut gp);
    tb.eval_and_grad(&xm, &w, &mut out, &mut gm);
    for j in 0..17 {
        let fd = (gp[j] - gm[j]) / (2.0 * eps);
        assert!(
            (hvp_ad[j] - fd).abs() < 1e-7,
            "2nd-order TemplateBlock HVP mismatch on var {j}: ad={} fd={fd}",
            hvp_ad[j]
        );
    }

    // 2. 8-Column Register-Tiled Supernodal `LDL^T` on a 16x16x16 (4,096-node) 3D Poisson PDE!
    let side = 16usize;
    let n3 = side * side * side;
    let mut pat = Vec::new();
    let mut entries = Vec::new();
    for z in 0..side {
        for y in 0..side {
            for x0 in 0..side {
                let id = (z * side + y) * side + x0;
                entries.push((id, id, 6.5));
                if x0 + 1 < side {
                    pat.push((id, id + 1));
                    entries.push((id, id + 1, -1.0));
                }
                if y + 1 < side {
                    pat.push((id, id + side));
                    entries.push((id, id + side, -1.0));
                }
                if z + 1 < side {
                    pat.push((id, id + side * side));
                    entries.push((id, id + side * side, -1.0));
                }
            }
        }
    }
    let t0 = Instant::now();
    let sym = SymbolicLdl::analyze(n3, &pat, 10_000_000, true, None).expect("sym 3d");
    let fac = sym.factorize(&entries, None, 1e-12).expect("fac 3d");
    let rhs = vec![1.0; n3];
    let mut sol = vec![0.0; n3];
    let mut work = vec![0.0; n3];
    sym.solve(&fac, &rhs, &mut sol, &mut work);
    let dt = t0.elapsed().as_secs_f64() * 1000.0;
    // Verify `||A * sol - rhs||_inf < 1e-10`!
    let mut ax = vec![0.0; n3];
    for &(u, v, a) in &entries {
        ax[u] += a * sol[v];
        if u != v {
            ax[v] += a * sol[u];
        }
    }
    let max_res = ax
        .iter()
        .zip(&rhs)
        .map(|(&a, &b)| (a - b).abs())
        .fold(0.0f64, f64::max);
    assert!(max_res < 1e-10, "3D PDE residual={max_res}");
    eprintln!("[8-COL SUPERNODE LDL^T 16^3 3D PDE] max_res={max_res:.2e} in {dt:.1} ms");

    // 3. Exact Mixed-Sign Odd-Monomial (`x^3` on `[-2, 2]`) Convex/Concave Hull Global MINLP!
    let cube_src = r#"
        function model() {
            b <- bool();
            x <- float(-2, 2);
            constraint pow(x, 3) >= -1 + 2 * b;
            minimize pow(x, 3) + 3 * x + 2 * b;
        }
    "#;
    let (mc, _) = hxm::compile(cube_src, &BTreeMap::new(), None).expect("compile odd-cube minlp");
    let csol = solve(
        &mc,
        &Options {
            time_limit: Some(Duration::from_secs(3)),
            ..Options::default()
        },
    )
    .expect("solve odd-cube minlp");
    assert_eq!(csol.status, Status::Optimal);
    assert!(csol.violation < 1e-5);
    // At b=0: x^3 >= -1 => x >= -1; minimize x^3 + 3x => exact min at x=-1: (-1) + (-3) = -4.0!
    assert!(
        (csol.objectives[0] - (-4.0)).abs() < 1e-3,
        "odd-cube opt={}",
        csol.objectives[0]
    );
}
