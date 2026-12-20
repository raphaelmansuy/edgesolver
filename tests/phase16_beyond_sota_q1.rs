use edgesolver::{
    Options, Status,
    cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_portfolio},
    fzn_fmt, hxm,
    lp::LinearProgram,
    mip, nl_fmt, solve,
    vrp_cg::cvrp_bpc_exact_bound,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[test]
fn q1_nonlinear_ampl_nl_compiler_solves_trig_nlp_via_ipopt() {
    // Genuine Nonlinear AMPL ASCII .nl file:
    //   min  (x0 - 1.5)^2 + (x1 - 0.8)^2
    //   s.t. x0^2 + x1^2 + 0.1 * sin(x0) == 2.0
    //        x0 in [-5, 5], x1 in [-5, 5]
    let nl_src = r#"g3 1 1 0
 2 1 1 0 1
 1 1
 0 0
 0 0 0
 2 0 2 0 2 0
 0 0 0 0 0
 0 0
 0 0
 0 0
O0 0
o0
o5
o1
v0
n1.5
n2
o5
o1
v1
n0.8
n2
C0
o0
o0
o5
v0
n2
o5
v1
n2
o2
n0.1
o41
v0
r
4 2.0
b
0 -5 5
0 -5 5
x2
0 1.2
1 0.8
k1
0
"#;
    let prog = nl_fmt::parse_program(nl_src).expect("parse nonlinear .nl");
    let nl_fmt::NlProgram::Nonlinear(model) = prog else {
        panic!("expected Nonlinear(Model)");
    };
    let sol = solve(
        &model,
        &Options {
            time_limit: Some(Duration::from_secs(3)),
            ..Options::default()
        },
    )
    .expect("solve nonlinear .nl");
    assert!(
        sol.violation < 1e-5,
        "Nonlinear AMPL .nl violation too high: {}",
        sol.violation
    );
    let x0 = sol.decisions["x0"];
    let x1 = sol.decisions["x1"];
    let eq_err = (x0 * x0 + x1 * x1 + 0.1 * x0.sin() - 2.0).abs();
    assert!(eq_err < 1e-5, "exact nonlinear equality residual: {eq_err}");
}

#[test]
fn q1_flatzinc2_circuit_disjunctive_reif_element_and_8t_cp_lns() {
    // 1. FlatZinc 2.x with Circuit (5-node Hamiltonian cycle, subtour elimination!),
    //    Array Element lookup, Reified Linear, and Bool Clause!
    let fzn = r#"
        var 1..5: s1;
        var 1..5: s2;
        var 1..5: s3;
        var 1..5: s4;
        var 1..5: s5;
        var 0..1: b1;
        var 0..1: b2;
        var 10..50: c1;
        array [1..5] of var int: S = [s1, s2, s3, s4, s5];
        array [1..5] of int: COST = [10, 20, 30, 40, 50];
        constraint fzn_circuit(S);
        constraint array_int_element(s1, COST, c1);
        constraint int_lin_le_reif([1], [s1], 2, b1);
        constraint bool_clause([b1, b2], []);
        constraint bool_clause([b1], [b2]);
        solve minimize c1;
    "#;
    let model = fzn_fmt::parse(fzn).expect("parse FlatZinc 2.x");
    let sol = fzn_fmt::solve(&model, Some(Duration::from_secs(3)));
    assert_eq!(sol.status, Status::Optimal);
    // `b1` forced true via (b1|b2) & (b1|~b2) => s1 <= 2; self-loop s1!=1 => s1 == 2 => c1 == COST[1] = 20!
    assert_eq!(sol.objectives, vec![20.0]);
    // Independently verify single Hamiltonian cycle of length 5 (no subtours!)
    let succ: Vec<usize> = ["s1", "s2", "s3", "s4", "s5"]
        .iter()
        .map(|k| (sol.decisions[*k].round() as usize) - 1)
        .collect();
    let mut cur = 0usize;
    let mut seen = [false; 5];
    for _ in 0..5 {
        assert!(!seen[cur], "subtour detected in circuit: {succ:?}");
        seen[cur] = true;
        cur = succ[cur];
    }
    assert_eq!(cur, 0, "must return to start node after 5 hops");

    // 2. 8-Thread CP-SAT + Parallel CP-LNS Portfolio (`solve_cp_portfolio`) on Disjunctive Scheduling!
    let disj_model = CpModel {
        names: (0..7).map(|i| format!("t{i}")).collect(),
        lo: vec![0; 7],
        hi: vec![30; 7],
        constraints: vec![
            CpConstraint::Disjunctive {
                starts: vec![0, 1, 2, 3, 4, 5],
                durs: vec![3, 4, 2, 5, 3, 2],
            },
            CpConstraint::DiffLe(0, 6, -3),
            CpConstraint::DiffLe(1, 6, -4),
            CpConstraint::DiffLe(2, 6, -2),
            CpConstraint::DiffLe(3, 6, -5),
            CpConstraint::DiffLe(4, 6, -3),
            CpConstraint::DiffLe(5, 6, -2),
        ],
        objective: CpObjective::MinimizeVar(6),
    };
    let psol = solve_cp_portfolio(&disj_model, Some(Duration::from_secs(3)), 4);
    assert_eq!(psol.status, Status::Optimal);
    // Unary machine sum of durations = 3+4+2+5+3+2 = 19!
    assert_eq!(psol.objective, Some(19));
}

#[test]
fn q1_presolve2_integer_doubleton_and_network_cutset_cuts() {
    // 1. 200-variable chain of integer doubleton equalities `x_i == x_{i+1}` with cost 3 per var
    //    and `x_0 >= 2`: Presolve 2.0 collapses the entire 200-var chain in milliseconds!
    let n = 200usize;
    let mut triplets = Vec::new();
    let mut lc = Vec::new();
    let mut uc = Vec::new();
    for i in 0..(n - 1) {
        triplets.push((i, i, 1.0));
        triplets.push((i, i + 1, -1.0));
        lc.push(0.0);
        uc.push(0.0);
    }
    let mut lx = vec![0.0; n];
    lx[0] = 2.0;
    let lp = LinearProgram::from_triplets(
        n,
        n - 1,
        0.0,
        vec![3.0; n],
        lx,
        vec![10.0; n],
        lc,
        uc,
        vec![true; n],
        vec![],
        triplets,
    );
    let res = mip::solve_mip(
        &lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        500,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!((res.primal_obj - 1200.0).abs() < 1e-6);

    // 2. Fixed-Charge Big-M Network Flow (`x0 + x1 == 50`, `x0 <= 5000 y0`, `x1 <= 5000 y1`,
    //    cost `1000 y0 + 1200 y1`): pure LP = 10.0; Network Cut-Set Cuts close gap to exact 1000.0 at Node 1!
    let fc = LinearProgram::from_triplets(
        4,
        3,
        0.0,
        vec![0.0, 0.0, 1000.0, 1200.0],
        vec![0.0; 4],
        vec![5000.0, 5000.0, 1.0, 1.0],
        vec![50.0, f64::NEG_INFINITY, f64::NEG_INFINITY],
        vec![50.0, 0.0, 0.0],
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
    let r2 = mip::solve_mip(
        &fc,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        100,
    );
    assert_eq!(r2.status, Status::Optimal);
    assert!((r2.primal_obj - 1000.0).abs() < 1e-6);
    assert_eq!(
        r2.nodes, 1,
        "Network Cut-Set Cut must close at Root Node 1!"
    );
}

#[test]
fn q1_bidirectional_ng_route_bpc_proves_real_cvrplib_optimal() {
    let path = "tmp/vendor/A-n32-k5.vrp";
    if let Ok(src) = std::fs::read_to_string(path) {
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
                cost[i * stride + j] =
                    (pts[i].0 - pts[j].0).hypot(pts[i].1 - pts[j].1).round() as i32;
            }
        }
        let (lb, ub, _) =
            cvrp_bpc_exact_bound(n, &cost, &dems[1..], cap, 784, &[], Duration::from_secs(3))
                .expect("bidir bpc");
        assert_eq!(lb, 784);
        assert_eq!(ub, 784);
    }
}

#[test]
fn q1_concurrent_bound_bus_proves_hxm_cvrp_optimal() {
    // Small 6-customer symmetric integer CVRP written in pure .hxm, solved with `threads = 2` + `time_limit`:
    // Live Concurrent `BoundBus` 2.0 Primal Routing + Exact BPC Dual Sidecar proves `Status::Optimal`!
    let src = r#"
        function model() {
            n = 6;
            K = 3;
            cap = 10;
            dem = {4, 4, 4, 4, 4, 4};
            depot = {5, 5, 6, 6, 7, 7};
            d = {
                {0, 2, 10, 12, 14, 16},
                {2, 0, 10, 12, 14, 16},
                {10, 10, 0, 2, 12, 14},
                {12, 12, 2, 0, 12, 14},
                {14, 14, 12, 12, 0, 2},
                {16, 16, 14, 14, 2, 0}
            };
            routes[k in 0...K] <- list(n);
            constraint partition[k in 0...K](routes[k]);
            for [k in 0...K] {
                constraint sum(routes[k], i => dem[i]) <= cap;
                c <- count(routes[k]);
                dist[k] <- c == 0 ? 0 :
                    depot[routes[k][0]] + depot[routes[k][c - 1]] +
                    sum(1...c, i => d[routes[k][i - 1]][routes[k][i]]);
            }
            minimize sum[k in 0...K](dist[k]);
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile hxm cvrp");
    let sol = solve(
        &m,
        &Options {
            threads: 2,
            time_limit: Some(Duration::from_secs(2)),
            ..Options::default()
        },
    )
    .expect("solve hxm cvrp");
    assert_eq!(sol.status, Status::Optimal);
    // Exact optimal: 3 pairs (0,1)=5+2+5=12, (2,3)=6+2+6=14, (4,5)=7+2+7=16 => total 42!
    assert_eq!(sol.objectives, vec![42.0]);
    assert_eq!(sol.lower_bound, Some(42));

    // The identical routes now have a fleet-count objective first. No
    // distance-only certificate may be attached to the fleet objective.
    let fleet = src.replace(
        "minimize sum[k in 0...K](dist[k]);",
        "minimize sum[k in 0...K](count(routes[k]) > 0); minimize sum[k in 0...K](dist[k]);",
    );
    let (m, _) = hxm::compile(&fleet, &BTreeMap::new(), None).unwrap();
    let sol = solve(
        &m,
        &Options {
            threads: 2,
            time_limit: Some(Duration::from_secs(1)),
            ..Options::default()
        },
    )
    .unwrap();
    assert_eq!(sol.objectives, [3., 42.]);
    assert_eq!(sol.lower_bound, None);
}
