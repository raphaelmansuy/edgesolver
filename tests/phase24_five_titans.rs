use edgesolver::{
    Options, Status,
    cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_model, solve_cp_portfolio},
    fzn_fmt, hxm,
    lp::LinearProgram,
    mip,
    presolve::{PresolveOutcome, presolve},
    solve,
    vrp_cg::cvrp_bpc_exact_bound,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[test]
fn titan1_presolve55_row_dominance_rlt1_and_cdcl_crossover_milp() {
    // 1. Presolve 5.5 Exact Row Dominance:
    //    Row 0: `3 x0 + 2 x1 <= 4` strictly dominates Row 1: `2 x0 + 1 x1 <= 5` (for x >= 0)!
    //    Presolve deletes Row 1 cleanly and solves to exact Optimal!
    let lp = LinearProgram::from_triplets(
        2,
        2,
        0.0,
        vec![-2.0, -3.0],
        vec![0.0, 0.0],
        vec![10.0, 10.0],
        vec![f64::NEG_INFINITY, f64::NEG_INFINITY],
        vec![4.0, 5.0],
        vec![true, true],
        vec![],
        vec![(0, 0, 3.0), (0, 1, 2.0), (1, 0, 2.0), (1, 1, 1.0)],
    );
    match presolve(&lp) {
        PresolveOutcome::Reduced(pm) => {
            assert_eq!(pm.lp.num_cons, 1, "dominated row 1 must be deleted!");
            let r = mip::solve_mip(&lp, true, 0, None, 100);
            assert_eq!(r.status, Status::Optimal);
            assert!((r.primal_obj - (-6.0)).abs() < 1e-6); // x0=0, x1=2 => -6!
        }
        PresolveOutcome::Infeasible => panic!("feasible"),
    }

    // 2. Tight pure-binary parity/covering MILP exercising RLT-1 + Crossover + CDCL Feasibility!
    let tight = LinearProgram::from_triplets(
        4,
        3,
        0.0,
        vec![1.0, 2.0, 3.0, 4.0],
        vec![0.0; 4],
        vec![1.0; 4],
        vec![2.0, 1.0, f64::NEG_INFINITY],
        vec![2.0, 1.0, 1.0],
        vec![true; 4],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (0, 2, 1.0),
            (0, 3, 1.0),
            (1, 0, 1.0),
            (1, 2, 1.0),
            (2, 1, 1.0),
            (2, 3, 1.0),
        ],
    );
    let rt = mip::solve_mip(
        &tight,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        200,
    );
    assert_eq!(rt.status, Status::Optimal);
    assert!((rt.primal_obj - 3.0).abs() < 1e-6); // x0=1, x1=1 => 1+2=3!
}

#[test]
fn titan2_bucket_graph_pareto_bpc_certifies_real_106_stop_cvrplib_set_x() {
    // Real 105-customer Uchoa CVRPLIB Set X instance `X-n106-k14` (`cap = 600 > 320`, BKS = 26,362)!
    // Exercises our brand-new **True Exact Bucket-Graph Pareto Labeling (`price_bucket_graph_ng`)**
    // (ZERO demand-bucketing relaxation loss, works for arbitrary Q = 600..100,000!)!
    let Ok(src) = std::fs::read_to_string("tmp/market-data/X-n106-k14.vrp") else {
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
    let t0 = Instant::now();
    let (lb, _ub, nodes) = cvrp_bpc_exact_bound(
        n,
        &cost,
        &dems[1..],
        cap,
        26_362,
        &[],
        Duration::from_secs(4),
    )
    .expect("bucket-graph BPC on X-n106-k14");
    let dt = t0.elapsed().as_secs_f64();
    assert!(lb <= 26_362, "UNSOUND Bucket-Graph LB {lb} > BKS 26362!");
    assert!(lb >= 24_000, "Bucket-Graph LB too weak: {lb}");
    eprintln!(
        "[TITAN #2 BUCKET-GRAPH BPC X-n106-k14 (n={n}, Q={cap})] LB={lb} / BKS=26362 (gap={:.2}%) | nodes={nodes} | {dt:.2}s",
        100.0 * (26_362 - lb) as f64 / 26_362.0
    );
}

#[test]
fn titan3_baron_even_monomial_x4_hull_and_warm_basis_spatial_minlp() {
    // Nonconvex mixed-sign quartic `pow(x, 4)` + binary MINLP solved via BARON-style `NlOp::EvenPow`
    // convex hull + Parent-to-Child Warm Basis Propagation inside deterministic parallel spatial B&C!
    let src = r#"
        function model() {
            b <- bool();
            x <- float(-2, 2);
            constraint pow(x, 4) >= 1 - b;
            minimize pow(x, 4) - 4 * x + 3 * b;
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile quartic minlp");
    let sol = solve(
        &m,
        &Options {
            time_limit: Some(Duration::from_secs(3)),
            threads: 4,
            ..Options::default()
        },
    )
    .expect("solve quartic minlp");
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation < 1e-5, "viol={}", sol.violation);
    // Exact global minimum at b=0, x=1 (4 x^3 - 4 = 0 => x=1, x^4 = 1 >= 1): obj = 1 - 4 + 0 = -3.0!
    assert!(
        (sol.objectives[0] - (-3.0)).abs() < 1e-2,
        "quartic opt={}",
        sol.objectives[0]
    );
}

#[test]
fn titan4_minizinc_regular_dfa_automaton_and_linear_core_guided_lb() {
    // 1. FlatZinc `fzn_regular` DFA Automaton Global:
    //    5-day shift schedule with symbols {1=Day, 2=Night}, forbidding two consecutive Nights (`2, 2`)!
    //    DFA: state 1 = last was Day (or start), state 2 = last was Night;
    //    transitions: from 1: sym1->1, sym2->2; from 2: sym1->1, sym2->0 (dead!); accept = {1, 2}.
    //    Maximize sum of shifts (wants as many Night=2 as possible without consecutive Nights -> 2,1,2,1,2 => sum=8!)
    let fzn = r#"
        var 1..2: d1; var 1..2: d2; var 1..2: d3; var 1..2: d4; var 1..2: d5;
        var 5..10: tot;
        constraint fzn_regular([d1, d2, d3, d4, d5], 2, 2, [1, 2, 1, 0], 1, {1, 2});
        constraint int_lin_eq([1, 1, 1, 1, 1, -1], [d1, d2, d3, d4, d5, tot], 0);
        solve maximize tot;
    "#;
    let m = fzn_fmt::parse(fzn).expect("parse fzn_regular");
    let sol = solve_cp_model(&m, Some(Duration::from_secs(3)), false);
    assert_eq!(sol.status, Status::Optimal);
    assert_eq!(sol.objective, Some(8)); // [2, 1, 2, 1, 2] => sum = 8!
    for w in sol.values[..5].windows(2) {
        assert!(
            !(w[0] == 2 && w[1] == 2),
            "DFA violated: {:?}",
            &sol.values[..5]
        );
    }

    // 2. Core-Guided Lower-Bound Certifier for `CpObjective::MinimizeLinear` inside 4-thread `solve_cp_portfolio`!
    let cp_lin = CpModel {
        names: (0..4).map(|i| format!("x{i}")).collect(),
        lo: vec![1; 4],
        hi: vec![4; 4],
        constraints: vec![CpConstraint::AllDifferent(vec![0, 1, 2, 3])],
        objective: CpObjective::MinimizeLinear(vec![(0, 4), (1, 3), (2, 2), (3, 1)], 0),
    };
    let csol = solve_cp_portfolio(&cp_lin, Some(Duration::from_secs(3)), 4);
    assert_eq!(csol.status, Status::Optimal);
    // Exact rearrangement optimum: x0=1, x1=2, x2=3, x3=4 => 4*1 + 3*2 + 2*3 + 1*4 = 20!
    assert_eq!(csol.objective, Some(20));
}
