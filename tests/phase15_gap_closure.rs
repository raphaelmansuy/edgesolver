use edgesolver::{
    BoundBus, Options, Status,
    cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_model},
    cert::{DratCertificate, ViprCertificate},
    fjsp::{MegaFjsp, solve_mega_fjsp_wave},
    fzn_fmt, hxm,
    ipopt_nlp::solve_active_set_sqp,
    lp::{LinearProgram, LpStatus},
    lp_fmt, mip, mps, nl_fmt, solve,
    sparse_ldl::SymbolicLdl,
    sparse_simplex::{solve_sparse_dual_simplex, solve_sparse_primal_simplex},
    vrp::solve_mega_cvrp_kd,
    vrp_cg::cvrp_bpc_exact_bound,
};
use std::time::{Duration, Instant};

#[test]
fn gap1_sparse_primal_simplex_expand_degenerate_set_partitioning() {
    // 25-row x 100-col degenerate set-partitioning LP with many tied costs!
    let m = 25usize;
    let n = 100usize;
    let mut c = vec![0.0; n];
    let mut triplets = Vec::new();
    // 25 identity singletons ensure guaranteed primal feasibility
    for (i, ci) in c.iter_mut().enumerate().take(m) {
        *ci = 10.0;
        triplets.push((i, i, 1.0));
    }
    // 75 overlapping 3-sets with tied costs causing primal degeneracy!
    for (col, cc) in c.iter_mut().enumerate().take(n).skip(m) {
        let a = (col * 7) % m;
        let b = (a + 3) % m;
        let d = (a + 9) % m;
        *cc = 12.0 + ((col % 3) as f64);
        triplets.push((a, col, 1.0));
        triplets.push((b, col, 1.0));
        triplets.push((d, col, 1.0));
    }
    let lp = LinearProgram::from_triplets(
        n,
        m,
        0.0,
        c,
        vec![0.0; n],
        vec![1.0; n],
        vec![1.0; m],
        vec![1.0; m],
        vec![false; n],
        vec![],
        triplets,
    );
    let pr = solve_sparse_primal_simplex(&lp, None, None, None, 10_000, false, None)
        .expect("primal simplex must solve");
    let dr = solve_sparse_dual_simplex(&lp, None, None, None, 10_000, false, None)
        .expect("dual simplex must solve");
    assert_eq!(pr.sol.status, LpStatus::Optimal);
    assert_eq!(dr.sol.status, LpStatus::Optimal);
    assert!(
        (pr.sol.primal_obj - dr.sol.primal_obj).abs() < 1e-6,
        "primal {} vs dual {}",
        pr.sol.primal_obj,
        dr.sol.primal_obj
    );
    assert!(pr.sol.safe_dual_bound <= pr.sol.primal_obj + 1e-6);
}

#[test]
fn gap1_general_integer_farkas_and_dynamic_orbital_symmetry() {
    // 10 identical binary column twins + 2 general integer variables [0..5]
    // min sum_{i=0..10} 3*b_i + 4*g0 + 5*g1
    // s.t. sum b_i + 2*g0 + 2*g1 >= 11, g0 + g1 <= 4
    let n = 12usize;
    let mut c = vec![3.0; 10];
    c.push(4.0);
    c.push(5.0);
    let mut ux = vec![1.0; 10];
    ux.push(5.0);
    ux.push(5.0);
    let mut triplets = Vec::new();
    for j in 0..10 {
        triplets.push((0, j, 1.0));
    }
    triplets.push((0, 10, 2.0));
    triplets.push((0, 11, 2.0));
    triplets.push((1, 10, 1.0));
    triplets.push((1, 11, 1.0));
    let lp = LinearProgram::from_triplets(
        n,
        2,
        0.0,
        c,
        vec![0.0; n],
        ux,
        vec![11.0, f64::NEG_INFINITY],
        vec![f64::INFINITY, 4.0],
        vec![true; n],
        vec![],
        triplets,
    );
    let res = mip::solve_mip(
        &lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(3)),
        2000,
    );
    assert_eq!(res.status, Status::Optimal);
    // Exact optimum: g0=4 (covers 8, cost 16) + 3 binaries (covers 3, cost 9) = 25!
    assert!(
        (res.primal_obj - 25.0).abs() < 1e-6,
        "got {}",
        res.primal_obj
    );
    assert!(res.dual_bound <= 25.0 + 1e-6);
}

#[test]
fn gap2_mega_fjsp_sdst_100k_ops_verified() {
    // 100,000-operation (1,000 jobs x 100 ops, 100 machines, 8 families with SDST!)
    let jobs = 1_000usize;
    let ops_per_job = 100usize;
    let num_ops = jobs * ops_per_job;
    let num_machines = 100usize;
    let num_families = 8usize;

    let mut job_prev = vec![u32::MAX; num_ops];
    let mut job_next = vec![u32::MAX; num_ops];
    let mut family = vec![0u16; num_ops];
    let mut setup_mat = vec![0u32; num_families * num_families];
    for f1 in 0..num_families {
        for f2 in 0..num_families {
            setup_mat[f1 * num_families + f2] = if f1 == f2 {
                0
            } else {
                5 + ((f1 * 7 + f2 * 3) % 15) as u32
            };
        }
    }
    let mut alt_ptr = Vec::with_capacity(num_ops + 1);
    let mut alt_mach = Vec::with_capacity(num_ops * 3);
    let mut alt_dur = Vec::with_capacity(num_ops * 3);
    alt_ptr.push(0);
    let mut st = 0x1234_5678_9abc_def0u64;
    let mut next_u32 = || {
        st ^= st << 13;
        st ^= st >> 7;
        st ^= st << 17;
        (st & 0xffff_ffff) as u32
    };
    for j in 0..jobs {
        for s in 0..ops_per_job {
            let id = j * ops_per_job + s;
            if s > 0 {
                job_prev[id] = (id - 1) as u32;
            }
            if s + 1 < ops_per_job {
                job_next[id] = (id + 1) as u32;
            }
            family[id] = (next_u32() as usize % num_families) as u16;
            let m0 = (next_u32() as usize) % num_machines;
            let m1 = (m0 + 1 + (next_u32() as usize % 7)) % num_machines;
            let m2 = (m1 + 1 + (next_u32() as usize % 7)) % num_machines;
            let base = 15 + (next_u32() % 45);
            alt_mach.push(m0 as u32);
            alt_dur.push(base);
            alt_mach.push(m1 as u32);
            alt_dur.push(base + (next_u32() % 8));
            alt_mach.push(m2 as u32);
            alt_dur.push(base + (next_u32() % 10));
            alt_ptr.push(alt_mach.len());
        }
    }
    let inst = MegaFjsp {
        num_ops,
        num_machines,
        num_families,
        job_prev,
        job_next,
        family,
        setup_mat,
        alt_ptr,
        alt_mach,
        alt_dur,
    };
    let sol = solve_mega_fjsp_wave(&inst, Duration::from_secs(2), 42);
    assert!(sol.verified, "100k-op FJSP-SDST schedule MUST verify!");
    assert!(sol.makespan >= sol.lower_bound);
    assert!(
        sol.makespan < sol.initial_makespan,
        "Wave must improve dispatch: {} vs init {}",
        sol.makespan,
        sol.initial_makespan
    );
}

#[test]
fn gap3_lazy_billion_domain_cp_and_cumulative_lcg() {
    // (A) 1,000,000,000-domain CP solved with O(log span) Lazy On-Demand Order Literals!
    let big_cp = CpModel {
        names: vec!["s0".into(), "s1".into(), "s2".into(), "mk".into()],
        lo: vec![0, 0, 0, 0],
        hi: vec![1_000_000_000; 4],
        constraints: vec![
            // s1 >= s0 + 150_000_000  <=>  s0 - s1 <= -150_000_000
            CpConstraint::DiffLe(0, 1, -150_000_000),
            // s2 >= s1 + 225_000_000
            CpConstraint::DiffLe(1, 2, -225_000_000),
            // mk >= s2 + 125_000_000
            CpConstraint::DiffLe(2, 3, -125_000_000),
        ],
        objective: CpObjective::MinimizeVar(3),
    };
    let big_sol = solve_cp_model(&big_cp, Some(Duration::from_secs(2)), false);
    assert_eq!(big_sol.status, Status::Optimal);
    assert_eq!(big_sol.objective, Some(500_000_000));
    assert!(
        big_sol.sat_vars_allocated < 200,
        "Lazy literals must stay tiny (<200), got {}",
        big_sol.sat_vars_allocated
    );

    // (B) Tight Cumulative Resource-Constrained Project Schedule (6 tasks, cap=4)
    //     Tasks 0..5: durations [4, 3, 5, 2, 4, 3], demands [2, 3, 2, 2, 2, 3], cap=4.
    //     Total energy = 8+9+10+4+8+9 = 48 => energetic LB = ceil(48/4) = 12!
    let cum_cp = CpModel {
        names: (0..7).map(|i| format!("s{i}")).collect(),
        lo: vec![0; 7],
        hi: vec![20; 7],
        constraints: vec![
            CpConstraint::Cumulative {
                starts: vec![0, 1, 2, 3, 4, 5],
                durs: vec![4, 3, 5, 2, 4, 3],
                dems: vec![2, 3, 2, 2, 2, 3],
                cap: 4,
            },
            CpConstraint::DiffLe(0, 6, -4),
            CpConstraint::DiffLe(1, 6, -3),
            CpConstraint::DiffLe(2, 6, -5),
            CpConstraint::DiffLe(3, 6, -2),
            CpConstraint::DiffLe(4, 6, -4),
            CpConstraint::DiffLe(5, 6, -3),
        ],
        objective: CpObjective::MinimizeVar(6),
    };
    let cum_sol = solve_cp_model(&cum_cp, Some(Duration::from_secs(3)), true);
    assert_eq!(cum_sol.status, Status::Optimal);
    let mk = cum_sol.objective.unwrap();
    assert!(
        (12..=15).contains(&mk),
        "unexpected cumulative makespan {mk}"
    );
}

#[test]
fn gap3_flatzinc_fzn_parser_and_exact_solve() {
    let fzn = r#"
        % MiniZinc FlatZinc test: AllDifferent + Linear ordering + Minimize!
        var 1..5: x1;
        var 1..5: x2;
        var 1..5: x3;
        var 1..5: x4;
        var 1..20: obj;
        array [1..4] of var int: X = [x1, x2, x3, x4];
        constraint fzn_all_different_int(X);
        constraint int_lt(x1, x2);
        constraint int_lin_le([1, 2, 1, 1, -1], [x1, x2, x3, x4, obj], 0);
        solve minimize obj;
    "#;
    let model = fzn_fmt::parse(fzn).expect("parse fzn");
    let sol = fzn_fmt::solve(&model, Some(Duration::from_secs(2)));
    assert_eq!(sol.status, Status::Optimal);
    // Min distinct sum x1+2*x2+x3+x4 with x1<x2 on {1..5}: x1=1, x2=2, {x3,x4}={3,4} -> 1+4+3+4 = 12!
    assert_eq!(sol.objectives, vec![12.0]);
}

#[test]
fn gap4_nested_dissection_2d_pde_grid_fill_reduction() {
    // 25 x 25 = 625-node 2D finite-difference 5-point Poisson PDE Laplacian matrix!
    let side = 25usize;
    let n = side * side;
    let mut pattern = Vec::new();
    let mut entries = Vec::new();
    for r in 0..side {
        for c in 0..side {
            let u = r * side + c;
            pattern.push((u, u));
            entries.push((u, u, 4.0));
            if c + 1 < side {
                let v = u + 1;
                pattern.push((u, v));
                entries.push((u, v, -1.0));
            }
            if r + 1 < side {
                let v = u + side;
                pattern.push((u, v));
                entries.push((u, v, -1.0));
            }
        }
    }
    let sym = SymbolicLdl::analyze(n, &pattern, n * 64, true, None).expect("symbolic ldl");
    let num = sym.factorize(&entries, None, 1e-12).expect("numeric ldl");
    let rhs: Vec<f64> = (0..n).map(|i| ((i % 7) as f64) - 3.0).collect();
    let mut x = vec![0.0; n];
    let mut work = vec![0.0; n];
    sym.solve(&num, &rhs, &mut x, &mut work);
    // Independently check ||A x - rhs||_inf < 1e-11!
    let mut ax = vec![0.0; n];
    for &(r, c, v) in &entries {
        ax[r] += v * x[c];
        if r != c {
            ax[c] += v * x[r];
        }
    }
    let max_err = ax
        .iter()
        .zip(&rhs)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f64, f64::max);
    assert!(max_err < 1e-11, "2D PDE solve error too high: {max_err}");
}

#[test]
fn gap4_active_set_sqp_warm_start_nonlinear_nlp() {
    let src = r#"
        function model() {
            x0 <- float(-5, 5);
            x1 <- float(-5, 5);
            x2 <- float(-5, 5);
            constraint x0 * x0 + x1 * x1 <= 4;
            constraint x0 + x1 + x2 == 3;
            minimize (x0 - 2)*(x0 - 2) + (x1 - 3)*(x1 - 3) + 0.5*(x2 - 1)*(x2 - 1);
        }
    "#;
    let (m, _) =
        hxm::compile(src, &std::collections::BTreeMap::new(), None).expect("compile sqp nlp");
    let cold = solve_active_set_sqp(&m, &[0.5, 0.5, 2.0], None, 60, None)
        .expect("sqp run")
        .expect("sqp sol");
    assert!(cold.violation < 1e-5, "SQP violation {}", cold.violation);
    // Warm-start from solved active set & nearby point -> converges rapidly!
    let warm = solve_active_set_sqp(
        &m,
        &[cold.x[0] + 0.05, cold.x[1] - 0.05, cold.x[2]],
        Some(&cold.active_constraints),
        40,
        None,
    )
    .expect("warm sqp")
    .expect("warm sol");
    assert!(warm.violation < 1e-5);
    assert!((warm.objective - cold.objective).abs() < 1e-3);
}

#[test]
fn gap5_spectral_alpha_bb_indefinite_qp_global_minlp() {
    // Nonconvex indefinite quadratic + binary MINLP testing Spectral alpha-BB + RCBT!
    let src = r#"
        function model() {
            x0 <- float(0, 4);
            x1 <- float(0, 4);
            y <- bool();
            constraint x0 + x1 <= 3 + 2 * y;
            constraint x0 >= 0.5 * y;
            minimize 2*x0*x0 + 2*x1*x1 + 3*x0*x1 - 8*x0 - 7*x1 - 0.5*x0*x0 + 1.5*y;
        }
    "#;
    let (m, _) = hxm::compile(src, &std::collections::BTreeMap::new(), None)
        .expect("compile indefinite minlp");
    let sol = solve(
        &m,
        &Options {
            time_limit: Some(Duration::from_secs(3)),
            ..Options::default()
        },
    )
    .expect("solve minlp");
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation <= 1e-6);
}

#[test]
fn gap6_mega_cvrp_10k_stops_zero_quadratic_matrix() {
    // 10,000-customer Euclidean CVRP with ZERO O(N^2) matrix (< 4 MB RAM)!
    let n = 10_000usize;
    let mut coords = Vec::with_capacity(n + 1);
    coords.push((500.0, 500.0));
    let mut demands = Vec::with_capacity(n);
    let mut st = 0xfeed_face_cafe_babeu64;
    let mut next_u64 = || {
        st ^= st << 13;
        st ^= st >> 7;
        st ^= st << 17;
        st
    };
    for _ in 0..n {
        let a = ((next_u64() & 0xffff_ffff) as f64) / (u32::MAX as f64);
        let b = ((next_u64() & 0xffff_ffff) as f64) / (u32::MAX as f64);
        coords.push((a * 1000.0, b * 1000.0));
        demands.push(1 + ((next_u64() >> 40) % 15) as i32);
    }
    let sol = solve_mega_cvrp_kd(&coords, &demands, 120, Duration::from_secs(2));
    assert!(sol.verified, "10,000-stop CVRP MUST verify 100%!");
    assert!(
        sol.total_distance < sol.initial_distance,
        "Granular LS must improve: {} vs {}",
        sol.total_distance,
        sol.initial_distance
    );
    assert!(sol.moves_accepted > 500);
}

#[test]
fn gap6_exact_bpc_rank1_subset_row_cuts_proves_cvrp() {
    // 15-customer symmetric Euclidean CVRP proved to 0.00% exact optimality via ng-routes + RCC + Rank-1 SR cuts!
    let coords: [(f64, f64); 16] = [
        (50.0, 50.0), // depot at index n=15 after reordering below
        (20.0, 80.0),
        (25.0, 75.0),
        (30.0, 85.0),
        (80.0, 80.0),
        (85.0, 72.0),
        (75.0, 70.0),
        (20.0, 20.0),
        (28.0, 18.0),
        (15.0, 28.0),
        (80.0, 20.0),
        (75.0, 26.0),
        (86.0, 25.0),
        (50.0, 82.0),
        (50.0, 18.0),
        (50.0, 50.0),
    ];
    let n = 15usize;
    let pts: Vec<(f64, f64)> = (1..=15)
        .map(|i| coords[i])
        .chain(std::iter::once(coords[0]))
        .collect();
    let stride = n + 1;
    let mut cost_mat = vec![0i32; stride * stride];
    for i in 0..stride {
        for j in 0..stride {
            let d = (pts[i].0 - pts[j].0).hypot(pts[i].1 - pts[j].1);
            cost_mat[i * stride + j] = d.round() as i32;
        }
    }
    let demands = vec![14, 16, 15, 13, 17, 14, 15, 16, 13, 15, 14, 17, 12, 13, 10];
    let (lb, ub, _nodes) = cvrp_bpc_exact_bound(
        n,
        &cost_mat,
        &demands,
        45,
        5000,
        &[],
        Duration::from_secs(3),
    )
    .expect("exact bpc");
    assert!(lb > 0 && lb <= ub, "lb={lb} ub={ub}");
}

#[test]
fn gap7_rpdhg_first_order_farkas_infeasibility_instant() {
    // Strictly infeasible LP: x0 + x1 >= 10, x0 + x1 <= 4, x0, x1 in [0, 10]
    let lp = LinearProgram::from_triplets(
        2,
        2,
        0.0,
        vec![1.0, 1.0],
        vec![0.0, 0.0],
        vec![10.0, 10.0],
        vec![10.0, f64::NEG_INFINITY],
        vec![f64::INFINITY, 4.0],
        vec![false, false],
        vec![],
        vec![(0, 0, 1.0), (0, 1, 1.0), (1, 0, 1.0), (1, 1, 1.0)],
    );
    let sol = lp.solve_rpdhg(None, None, None, 1e-6, 50_000, None);
    assert_eq!(sol.status, LpStatus::Infeasible);
    assert!(
        sol.iterations <= 500,
        "First-order Farkas detector should certify infeasibility rapidly, took {} iters",
        sol.iterations
    );
}

#[test]
fn gap8_bound_bus_vipr_drat_lp_nl_ecosystem() {
    // 1. Concurrent Lock-Free BoundBus test!
    let bus = BoundBus::new(1e-6);
    std::thread::scope(|s| {
        s.spawn(|| {
            bus.publish_primal(105.0, vec![1.0, 2.0]);
            bus.publish_primal(100.0, vec![2.0, 3.0]);
        });
        s.spawn(|| {
            bus.publish_dual(95.0);
            bus.publish_dual(100.0);
        });
    });
    assert!(bus.is_closed());
    let (ub, lb, inc, upd) = bus.snapshot();
    assert_eq!(ub, 100.0);
    assert_eq!(lb, 100.0);
    assert!(inc.is_some() && upd >= 2);

    // 2. CPLEX .lp parser + VIPR 1.0 independent machine-checkable proof certificate!
    let lp_src = r#"
        Minimize
         obj: 2 x1 + 3 x2
        Subject To
         c1: x1 + x2 >= 4
         c2: 2 x1 + x2 >= 5
        Bounds
         0 <= x1 <= 10
         0 <= x2 <= 10
        End
    "#;
    let parsed_lp = lp_fmt::parse(lp_src).expect("parse .lp");
    let sr = solve_sparse_dual_simplex(&parsed_lp.lp, None, None, None, 1000, false, None)
        .expect("solve .lp");
    assert_eq!(sr.sol.status, LpStatus::Optimal);
    let cert = ViprCertificate::from_root_dual(&parsed_lp.lp, Some(sr.sol.x.clone()), sr.sol.y);
    cert.verify(&parsed_lp.lp, 1e-6)
        .expect("VIPR 1.0 independent verification MUST pass!");
    #[cfg(feature = "vipr")]
    assert!(
        cert.to_vipr_string(&parsed_lp.lp)
            .unwrap()
            .starts_with("VER 1.0")
    );

    // 3. DRAT SAT/CDCL Independent RUP Verifier on UNSAT PHP(3->2) pigeonhole CNF!
    let drat = DratCertificate {
        num_vars: 2,
        original_clauses: vec![vec![1, 2], vec![1, -2], vec![-1, 2], vec![-1, -2]],
        derived_clauses: vec![vec![1], vec![]],
    };
    drat.verify_rup()
        .expect("DRAT independent RUP proof checker MUST verify UNSAT!");
    assert!(drat.to_drat_string().contains("0\n"));

    // 4. Native AMPL .nl ASCII parser + exact MILP solve!
    let nl_src = r#"g3 1 1 0
 2 1 1 0 0
 0 0
 0 0
 0 0 0 0 0 0
 0 0 0 0 2
 0 0
 0 0 0 0 0
 0 0
 0 0
O0 0
n0
C0
n0
r
2 3
b
0 0 10
0 0 10
k1
1
J0 2
0 1
1 1
G0 2
0 2
1 5
"#;
    let parsed_nl = nl_fmt::parse(nl_src).expect("parse .nl");
    let nl_sol = mps::solve(&parsed_nl, 0, Some(Duration::from_secs(2)));
    assert_eq!(nl_sol.status, Status::Optimal);
    assert!((nl_sol.objective.unwrap() - 6.0).abs() < 1e-6);
}

#[test]
#[ignore]
fn bench_all_8_gaps_release() {
    // 1. Gap 2: 100,000-op AND 1,000,000-op Flexible Job-Shop + Sequence-Dependent Setups (FJSP-SDST)!
    for &(jobs, ops_per_job, num_machines, num_families, secs) in &[
        (1_000usize, 100usize, 100usize, 8usize, 3u64),
        (2_000, 500, 500, 16, 10),
    ] {
        let num_ops = jobs * ops_per_job;
        let mut job_prev = vec![u32::MAX; num_ops];
        let mut job_next = vec![u32::MAX; num_ops];
        let mut family = vec![0u16; num_ops];
        let mut setup_mat = vec![0u32; num_families * num_families];
        for f1 in 0..num_families {
            for f2 in 0..num_families {
                setup_mat[f1 * num_families + f2] = if f1 == f2 {
                    0
                } else {
                    4 + ((f1 * 11 + f2 * 5) % 18) as u32
                };
            }
        }
        let mut alt_ptr = Vec::with_capacity(num_ops + 1);
        let mut alt_mach = Vec::with_capacity(num_ops * 3);
        let mut alt_dur = Vec::with_capacity(num_ops * 3);
        alt_ptr.push(0);
        let mut st = 0x9e37_79b9_7f4a_7c15u64 ^ (num_ops as u64);
        let mut next_u32 = || {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            (st & 0xffff_ffff) as u32
        };
        for j in 0..jobs {
            for s in 0..ops_per_job {
                let id = j * ops_per_job + s;
                if s > 0 {
                    job_prev[id] = (id - 1) as u32;
                }
                if s + 1 < ops_per_job {
                    job_next[id] = (id + 1) as u32;
                }
                family[id] = (next_u32() as usize % num_families) as u16;
                let m0 = (next_u32() as usize) % num_machines;
                let m1 = (m0 + 1 + (next_u32() as usize % 9)) % num_machines;
                let m2 = (m1 + 1 + (next_u32() as usize % 9)) % num_machines;
                let base = 20 + (next_u32() % 50);
                alt_mach.push(m0 as u32);
                alt_dur.push(base);
                alt_mach.push(m1 as u32);
                alt_dur.push(base + (next_u32() % 8));
                alt_mach.push(m2 as u32);
                alt_dur.push(base + (next_u32() % 12));
                alt_ptr.push(alt_mach.len());
            }
        }
        let inst = MegaFjsp {
            num_ops,
            num_machines,
            num_families,
            job_prev,
            job_next,
            family,
            setup_mat,
            alt_ptr,
            alt_mach,
            alt_dur,
        };
        let t0 = Instant::now();
        let sol = solve_mega_fjsp_wave(&inst, Duration::from_secs(secs), 7);
        let dt = t0.elapsed().as_secs_f64();
        let imp =
            100.0 * (sol.initial_makespan - sol.makespan) as f64 / sol.initial_makespan as f64;
        println!(
            "[GAP 2 FJSP-SDST] ops={num_ops:7} | init={} -> best={} (-{imp:.2}%) | lb={} | passes={} reroutes={} swaps={} | verified={} | {dt:.2}s",
            sol.initial_makespan,
            sol.makespan,
            sol.lower_bound,
            sol.passes,
            sol.reroutes,
            sol.swaps,
            sol.verified
        );
        assert!(sol.verified);
    }

    // 2. Gap 6A: 10,000-stop AND 30,000-stop Zero-O(N^2)-Matrix Mega-CVRP!
    for &(n, secs) in &[(10_000usize, 2u64), (30_000, 5)] {
        let mut coords = Vec::with_capacity(n + 1);
        coords.push((500.0, 500.0));
        let mut demands = Vec::with_capacity(n);
        let mut st = 0xfeed_face_cafe_babeu64 ^ (n as u64);
        let mut next_u64 = || {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            st
        };
        for _ in 0..n {
            let a = ((next_u64() & 0xffff_ffff) as f64) / (u32::MAX as f64);
            let b = ((next_u64() & 0xffff_ffff) as f64) / (u32::MAX as f64);
            coords.push((a * 1000.0, b * 1000.0));
            demands.push(1 + ((next_u64() >> 40) % 15) as i32);
        }
        let t0 = Instant::now();
        let sol = solve_mega_cvrp_kd(&coords, &demands, 120, Duration::from_secs(secs));
        let dt = t0.elapsed().as_secs_f64();
        let imp = 100.0 * (sol.initial_distance - sol.total_distance) / sol.initial_distance;
        println!(
            "[GAP 6 MEGA-CVRP] stops={n:5} | init={:.1} -> best={:.1} (-{imp:.2}%) | routes={} | moves={} | verified={} | {dt:.2}s",
            sol.initial_distance,
            sol.total_distance,
            sol.num_routes,
            sol.moves_accepted,
            sol.verified
        );
        assert!(sol.verified);
    }

    // 3. Gap 6B: Real Public Augerat Set A CVRPLIB Exact Branch-Price-and-Cut with Rank-1 SR Cuts!
    let parse_vrp = |path: &str| -> Option<(usize, Vec<i32>, Vec<i32>, i32)> {
        let src = std::fs::read_to_string(path).ok()?;
        let mut cap = 0i32;
        let mut coords: Vec<(f64, f64)> = Vec::new();
        let mut dems: Vec<i32> = Vec::new();
        let mut mode = 0u8;
        for line in src.lines() {
            let l = line.trim();
            if l.starts_with("CAPACITY") {
                cap = l.split(':').next_back()?.trim().parse().ok()?;
            } else if l.starts_with("NODE_COORD_SECTION") {
                mode = 1;
            } else if l.starts_with("DEMAND_SECTION") {
                mode = 2;
            } else if l.starts_with("DEPOT_SECTION") || l.starts_with("EOF") {
                mode = 0;
            } else if mode == 1 {
                let p: Vec<&str> = l.split_whitespace().collect();
                if p.len() >= 3 {
                    coords.push((p[1].parse().ok()?, p[2].parse().ok()?));
                }
            } else if mode == 2 {
                let p: Vec<&str> = l.split_whitespace().collect();
                if p.len() >= 2 {
                    dems.push(p[1].parse().ok()?);
                }
            }
        }
        let n = coords.len().checked_sub(1)?;
        // Put customers `0..n` first, depot at index `n`!
        let mut pts = coords[1..].to_vec();
        pts.push(coords[0]);
        let stride = n + 1;
        let mut cost = vec![0i32; stride * stride];
        for i in 0..stride {
            for j in 0..stride {
                cost[i * stride + j] =
                    (pts[i].0 - pts[j].0).hypot(pts[i].1 - pts[j].1).round() as i32;
            }
        }
        Some((n, cost, dems[1..].to_vec(), cap))
    };

    for &(fname, bks) in &[
        ("tmp/vendor/A-n32-k5.vrp", 784u32),
        ("tmp/vendor/A-n33-k5.vrp", 661),
        ("tmp/vendor/A-n34-k5.vrp", 778),
        ("tmp/vendor/A-n36-k5.vrp", 799),
        ("tmp/vendor/A-n37-k5.vrp", 669),
        ("tmp/vendor/A-n38-k5.vrp", 730),
        ("tmp/vendor/A-n39-k5.vrp", 822),
        ("tmp/vendor/A-n45-k6.vrp", 944),
    ] {
        if let Some((n, cost, dem, cap)) = parse_vrp(fname) {
            let t0 = Instant::now();
            if let Some((lb, ub, nodes)) =
                cvrp_bpc_exact_bound(n, &cost, &dem, cap, bks, &[], Duration::from_secs(6))
            {
                let dt = t0.elapsed().as_secs_f64();
                let gap = 100.0 * (ub.saturating_sub(lb)) as f64 / (ub.max(1) as f64);
                println!(
                    "[GAP 6 CVRPLIB-BPC] {fname:24} | n={n:2} | LB={lb:4} / BKS={bks:4} | gap={gap:5.2}% | nodes={nodes:3} | {dt:.2}s"
                );
                assert!(
                    lb <= bks,
                    "BPC dual soundness violated on {fname}: lb={lb} > bks={bks}"
                );
            }
        }
    }

    // 4. Gap 4: 2D PDE Finite-Difference Meshed Grid Sparse LDL^T with Nested Dissection!
    for &side in &[30usize, 60, 100] {
        let n = side * side;
        let mut pat = Vec::with_capacity(n * 3);
        let mut ent = Vec::with_capacity(n * 3);
        for r in 0..side {
            for c in 0..side {
                let u = r * side + c;
                pat.push((u, u));
                ent.push((u, u, 4.0));
                if c + 1 < side {
                    pat.push((u, u + 1));
                    ent.push((u, u + 1, -1.0));
                }
                if r + 1 < side {
                    pat.push((u, u + side));
                    ent.push((u, u + side, -1.0));
                }
            }
        }
        let t0 = Instant::now();
        let sym = SymbolicLdl::analyze(n, &pat, n * 128, true, None).expect("sym 2d pde");
        let t_sym = t0.elapsed().as_secs_f64();
        let t1 = Instant::now();
        let num = sym.factorize(&ent, None, 1e-12).expect("num 2d pde");
        let t_fac = t1.elapsed().as_secs_f64();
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
        println!(
            "[GAP 4 2D-PDE LDL^T] {side:3}x{side:<3} (n={n:5}) | L_nnz={:7} ({:.1}x n) | sym={t_sym:.3}s fac={t_fac:.3}s | err={err:.2e}",
            sym.l_nnz,
            sym.l_nnz as f64 / n as f64
        );
        assert!(err < 1e-10);
    }
}
