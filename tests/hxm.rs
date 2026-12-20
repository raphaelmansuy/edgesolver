use edgesolver::{Model, Options, Solution, Status, hxm::compile, solve};
use std::{collections::BTreeMap, time::Duration};

fn parse(src: &str) -> (Model, Options) {
    compile(src, &BTreeMap::new(), None).unwrap()
}
fn result(src: &str) -> Solution {
    let (m, o) = parse(src);
    solve(&m, &o).unwrap()
}
fn body(src: &str) -> String {
    format!("function model(){{{src}}}")
}

#[test]
fn packing_file_and_lexicographic_tie() {
    let (m, o) = compile(
        include_str!("../examples/packing.hxm"),
        &BTreeMap::new(),
        Some(include_str!("../data/packing.txt")),
    )
    .unwrap();
    assert_eq!(o.iterations, 50000);
    let s = solve(&m, &o).unwrap();
    assert_eq!(s.status, Status::Optimal);
    assert_eq!(s.objectives, [16., 9.]);
    assert_eq!(s.probes, 64);
    assert_eq!(s.decisions["take[2]"], 1.);
    assert_eq!(s.decisions["take[3]"], 1.);
}

#[test]
fn phases_globals_defaults_and_data_errors() {
    let src = include_str!("../examples/packing.hxm");
    let globals = BTreeMap::from([("hxSeed".into(), 91.), ("hxIterationLimit".into(), 3.)]);
    let (m, o) = compile(src, &globals, Some("2 3 2 7 4 2")).unwrap();
    let s = solve(&m, &o).unwrap();
    assert_eq!((s.seed, s.probes, s.status), (91, 3, Status::Feasible));
    for data in [None, Some("2 1 2"), Some("1 bad 2 3"), Some("1 1.5 2 3")] {
        assert!(compile(src, &globals, data).is_err());
    }
    let s = result("function model(){maximize price;} function input(){price=9;}");
    assert_eq!(s.objectives, [9.]);
}

#[test]
fn ranges_precedence_shadow_and_empty_fold() {
    let src = body(
        "i=20; x[i in 1..3] <- int(-1,2); /* alias */
        for [i in 1...4] constraint x[i] >= i-2;
        maximize sum[i in 1..3](x[i]); minimize sum(1...4, j => x[j]);
        minimize i+2*3; minimize sum[i in 4..2](i)+prod[j in 3...3](j);
        maximize 0 ? 2 : 1 ? 3 : 4; minimize 3/2; minimize 7%4;",
    );
    let s = result(&src);
    assert_eq!(s.objectives, [6., 6., 26., 1., 3., 1.5, 3.]);
    assert_eq!(s.decisions.len(), 3);
}
#[test]
fn booleans_and_signed_domains() {
    let s = result(&body(
        "x <- int(-5,5); y <- bool(); constraint (x < -2 && !y) || x == 4; constraint x != -4; minimize abs(x); maximize y;",
    ));
    assert_eq!(s.objectives, [3., 0.]);
    assert_eq!(s.decisions["x"], -3.);
}
#[test]
fn exact_and_heuristic_claims() {
    let (m, mut o) = parse(&body("x <- bool(); constraint x==0; constraint x==1;"));
    assert_eq!(solve(&m, &o).unwrap().status, Status::Infeasible);
    o.iterations = 1;
    assert_eq!(solve(&m, &o).unwrap().status, Status::Unknown);
    o.iterations = 10;
    o.exact_limit = 0;
    assert_eq!(solve(&m, &o).unwrap().status, Status::Unknown);
    o.exact_limit = 10;
    o.time_limit = Some(Duration::ZERO);
    assert_eq!(solve(&m, &o).unwrap().probes, 1);
    assert_eq!(result(&body("constraint 1==1;")).status, Status::Optimal);
}

#[test]
fn card_exchange_preserves_feasibility_and_replays() {
    let (m, mut o) = parse(include_str!("../examples/median.hxm"));
    let exact = solve(&m, &o).unwrap();
    assert_eq!(exact.objectives, [5.]);
    o.exact_limit = 0;
    let s = solve(&m, &o).unwrap();
    assert_eq!(s, solve(&m, &o).unwrap());
    assert_eq!(s.objectives, exact.objectives);
    assert!(s.incremental_nodes > 0);
    for budget in 1..20 {
        o.iterations = budget;
        let s = solve(&m, &o).unwrap();
        assert_eq!(s.status, Status::Feasible);
        assert_eq!(s.decisions.values().sum::<f64>(), 2.);
    }
}

#[test]
fn repeated_leaf_is_not_a_cardinality_group() {
    let (m, mut o) = parse(&body(
        "a <- bool(); b <- bool(); constraint sum(a,a,b)==2; minimize b;",
    ));
    o.exact_limit = 0;
    let s = solve(&m, &o).unwrap();
    assert_eq!(s.status, Status::Feasible);
    assert_eq!((s.decisions["a"], s.decisions["b"]), (1., 0.));
}

#[test]
fn full_list_lambda_matrix_and_return_edge() {
    let s = result(include_str!("../examples/tour.hxm"));
    let mut values: Vec<_> = s.decisions.values().map(|x| *x as usize).collect();
    values.sort_unstable();
    assert_eq!(values, [0, 1, 2, 3, 4]);
    assert_eq!(s.objectives, [12.]);
    assert_eq!(s.status, Status::Feasible);
}

#[test]
fn set_partition_exact_and_incremental() {
    let (m, mut o) = parse(include_str!("../examples/balance.hxm"));
    for limit in [65536, 0] {
        o.exact_limit = limit;
        let s = solve(&m, &o).unwrap();
        assert_eq!(s.objectives, [15.]);
        assert_eq!(s.violation, 0.);
        for j in 0..6 {
            assert_eq!(
                s.decisions[&format!("contains(jobs[0],{j})")]
                    + s.decisions[&format!("contains(jobs[1],{j})")],
                1.
            )
        }
    }
    let s = result(&body(
        "s <- set(4); constraint count(s)==2; maximize sum(s, j => j);",
    ));
    assert_eq!(s.objectives, [5.]);
}

#[test]
fn continuous_minimax_and_sse() {
    for (source, want) in [
        (include_str!("../examples/circle.hxm"), 3.),
        (include_str!("../examples/centers.hxm"), 4.),
    ] {
        let s = result(source);
        assert_eq!(s.status, Status::Feasible);
        assert!((s.objectives[0] - want).abs() < 1e-7)
    }
}
#[test]
fn iris_compiled_from_hxm() {
    let data = include_str!("../data/iris.csv").replace(',', " ");
    let globals = BTreeMap::from([("n".into(), 150.), ("k".into(), 3.)]);
    let (m, mut o) = compile(include_str!("../examples/iris.hxm"), &globals, Some(&data)).unwrap();
    assert_eq!(m.decision_count(), 12);
    o.starts = 1;
    let s = solve(&m, &o).unwrap();
    assert!(s.objectives[0] < 79. && s.objectives[0] > 78.85);
}

#[test]
fn unsupported_and_malformed_sources_have_positions() {
    for src in [
        "function model(){x <- bool()}",
        "function model(){} function display(){}",
        "function model(){/*x",
        "function model(){constraint a;}",
        "function model(){x <- list(0);}",
        "function model(){x <- int(1,0);}",
        "function model(){minimize missing(2);}",
        "function model(){a={1,2};minimize a[2];}",
        "function model(){x <- bool(); constraint x >= 1; constraint bad;}",
        "function model(){x <- bool(); x <- bool();}",
        "function model(){x <- float(0,1); minimize sum[i in 0...x](i);}",
        "function model(){minimize 1e+;}",
        "function model(){minimize 1/0;}",
        "function model(){minimize min[i in 1...1](i);}",
    ] {
        let e = compile(src, &BTreeMap::new(), None).unwrap_err();
        assert!(e.starts_with("1:"), "{src}: {e}");
    }
}
#[test]
fn out_of_range_assignments_are_infeasible() {
    let (m, o) = parse(&body("x <- int(0,2); a={1,2}; minimize a[x];"));
    let sol = solve(&m, &o).unwrap();
    assert_eq!(sol.objectives, [1.]);
    assert_eq!(sol.decisions["x"], 0.);
    assert_eq!(
        result(&body("x <- int(2,3); a={1,2}; minimize a[x];")).status,
        Status::Infeasible
    );
}

#[test]
fn one_based_masked_median_including_empty_assignment() {
    let source = body(
        "x[j in 1..3] <- bool();
        constraint sum[j in 1..3](x[j]) == 1;
        d[i in 1..3] <- min[j in 1..3](x[j] ? abs(i-j) : +inf);
        minimize sum[i in 1..3](d[i]);",
    );
    let (m, mut o) = parse(&source);
    let exact = solve(&m, &o).unwrap();
    assert_eq!(exact.status, Status::Optimal);
    assert_eq!(exact.objectives, [2.]);
    o.exact_limit = 0;
    assert_eq!(solve(&m, &o).unwrap().objectives, exact.objectives);
    o.exact_limit = 8;
    o.iterations = 1;
    let incomplete = solve(&m, &o).unwrap();
    assert_eq!(incomplete.status, Status::Unknown);
    assert!(incomplete.objectives.is_empty());
}
#[test]
fn large_permutation_can_stop_after_one_edit() {
    let (m, mut o) = parse(&body(
        "r <- list(10000); constraint count(r)==10000; minimize r[0];",
    ));
    o.iterations = 2;
    let s = solve(&m, &o).unwrap();
    assert_eq!(s.probes, 2);
    assert_eq!(s.decisions.len(), 10000);
}

#[test]
fn filtered_expansion_and_function_forms() {
    let s = result(&body(
        "x[i in 0...6 : i%2 == 1] <- bool();
        constraint geq(sum[i in 0...6 : i%2==1](x[i]), 1);
        constraint leq(sum(x[1],x[3],x[5]),2);
        constraint xor(x[1],x[3],x[5]);
        for [j in 1..5 : j%2==1] constraint or(not(x[j]), j!=5);
        maximize sum[i in 0...6 : i%2 == 1](iif(x[i], i, 0));
        minimize floor(log(exp(1))) + ceil(sin(0)) + cos(0);",
    ));
    assert_eq!(s.decisions.len(), 3);
    assert_eq!(s.objectives, [3., 2.]);
}

#[test]
fn reject_parameter_arrays_and_dynamic_filters() {
    for src in [
        "function model(){} function param(){hxTimeLimit={1,2};}",
        "function model(){a <- bool(); minimize sum[i in 0...3 : a](i);}",
        "function model(){} function param(){hxThreads=4;}",
    ] {
        assert!(compile(src, &Default::default(), None).is_err())
    }
}

#[test]
fn compiled_dense_median_matches_graph_kernel() {
    let (m, mut o) = compile(
        include_str!("../examples/facilities.hxm"),
        &Default::default(),
        Some(include_str!("../data/line.matrix")),
    )
    .unwrap();
    let g = edgesolver::median::Graph::parse(include_str!("../data/graph.txt")).unwrap();
    let target = g.solve(0, 12).unwrap().cost as f64;
    for threshold in [0, 65536] {
        o.exact_limit = threshold;
        assert_eq!(solve(&m, &o).unwrap().objectives, [target]);
    }
}
