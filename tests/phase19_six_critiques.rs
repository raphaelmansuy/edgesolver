use edgesolver::{BoundBus, Options, Status, hxm, lp::LinearProgram, mip, solve};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[test]
fn critique1_real_multi_node_vipr_tree_certificate_emitted_and_verified() {
    // Fractional MILP whose root LP = 0.0, true integer OPT = 2.0 (requires real multi-node B&B tree!):
    //   min  2*x0 + 3*x1 + 2*x2
    //   s.t. 2*x0 + 2*x1 + 2*x2 >= 1.5, x0, x1, x2 in {0, 1}
    let lp = LinearProgram::from_triplets(
        3,
        1,
        0.0,
        vec![2.0, 3.0, 2.0],
        vec![0.0; 3],
        vec![1.0; 3],
        vec![1.5],
        vec![f64::INFINITY],
        vec![true; 3],
        vec![],
        vec![(0, 0, 2.0), (0, 1, 2.0), (0, 2, 2.0)],
    );
    let (res, cert_opt) = mip::solve_mip_with_vipr(
        &lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(3)),
        500,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(
        (res.primal_obj - 2.0).abs() < 1e-6,
        "got obj={} dual={} x={:?}",
        res.primal_obj,
        res.dual_bound,
        res.x
    );
    let cert = cert_opt.expect("Real multi-node VIPR certificate MUST be emitted!");
    assert!(
        cert.leaves.len() >= 2,
        "Expected genuine multi-node VIPR tree (>= 2 leaves), got {}",
        cert.leaves.len()
    );
    assert!((cert.claimed_lb - 2.0).abs() < 1e-5);
    cert.verify_with_tree_coverage(&lp, 1e-4)
        .expect("Independent multi-node VIPR tree partition + dual verifier MUST pass!");
}

#[test]
fn critique1_production_nlp_active_set_sqp_polishes_constrained_nlp() {
    // Exercises our live production `solve_active_set_sqp` wired inside `nlp::search` via standard `solve()`!
    let src = r#"
        function model() {
            x0 <- float(-5, 5);
            x1 <- float(-5, 5);
            constraint x0 * x0 + x1 * x1 <= 2.5;
            constraint x0 + x1 >= 1.5;
            minimize (x0 - 2.0) * (x0 - 2.0) + (x1 - 2.0) * (x1 - 2.0);
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile sqp prod");
    let sol = solve(
        &m,
        &Options {
            time_limit: Some(Duration::from_secs(2)),
            ..Options::default()
        },
    )
    .expect("solve nlp");
    assert!(sol.violation < 1e-6, "viol={}", sol.violation);
    // Exact unconstrained optimum (2,2) projects radially onto circle r=sqrt(2.5) at x0=x1=sqrt(1.25)=1.118034:
    // dist^2 = 2 * (2 - sqrt(1.25))^2 = 1.555728!
    let expected = 2.0 * (2.0 - 1.25f64.sqrt()).powi(2);
    assert!(
        (sol.objectives[0] - expected).abs() < 1e-4,
        "got {} vs exact {expected}",
        sol.objectives[0]
    );
}

#[test]
fn critique2_general_integer_modular_capacity_mir_and_deterministic_replay() {
    // Mini `n5-3` Telecom Modular Capacity Expansion MILP:
    //   x0 + x1 == 25,  x0 + x1 <= 7*z1 + 31*z2 + 255*z3,  z1, z2, z3 in [0..100] general integer!
    //   min 10*z1 + 35*z2 + 200*z3
    //   Pure LP: z3 = 25/255 = 0.098 => cost 19.61;
    //   True Integer OPT: z2 = 1 (cap 31 >= 25, cost 35.0) vs 4*z1 (cap 28, cost 40.0)!
    let lp = LinearProgram::from_triplets(
        5,
        2,
        0.0,
        vec![0.0, 0.0, 10.0, 35.0, 200.0],
        vec![0.0; 5],
        vec![1000.0, 1000.0, 100.0, 100.0, 100.0],
        vec![25.0, f64::NEG_INFINITY],
        vec![25.0, 0.0],
        vec![false, false, true, true, true],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (1, 0, 1.0),
            (1, 1, 1.0),
            (1, 2, -7.0),
            (1, 3, -31.0),
            (1, 4, -255.0),
        ],
    );
    let r1 = mip::solve_mip(
        &lp,
        true,
        42,
        Some(Instant::now() + Duration::from_secs(2)),
        500,
    );
    let r2 = mip::solve_mip(
        &lp,
        true,
        42,
        Some(Instant::now() + Duration::from_secs(2)),
        500,
    );
    assert_eq!(r1.status, Status::Optimal);
    assert_eq!(r2.status, Status::Optimal);
    assert!((r1.primal_obj - 35.0).abs() < 1e-6);
    assert_eq!(r1.primal_obj, r2.primal_obj);
    assert_eq!(r1.dual_bound, r2.dual_bound);
}

#[test]
fn critique4_bound_bus_3_shared_bounds_clauses_and_unified_routing_facade() {
    let bus = BoundBus::new(1e-6);
    bus.publish_var_bound(3, true, 5);
    bus.publish_var_bound(3, false, 12);
    bus.publish_binary_clause(1, -2);
    let (bnds, c1) = bus.read_var_bounds(0);
    assert_eq!(bnds, vec![(3, true, 5), (3, false, 12)]);
    assert_eq!(c1, 2);
    let (cls, c2) = bus.read_binary_clauses(0);
    assert_eq!(cls, vec![(1, -2)]);
    assert_eq!(c2, 1);

    // Verify consolidated `vrp::dispatch_routing` facade solves standard HXM CVRP cleanly!
    let src = r#"
        function model() {
            n = 4; K = 2; cap = 10;
            dem = {4, 4, 4, 4};
            depot = {5, 5, 6, 6};
            d = {{0, 2, 10, 12}, {2, 0, 10, 12}, {10, 10, 0, 2}, {12, 12, 2, 0}};
            routes[k in 0...K] <- list(n);
            constraint partition[k in 0...K](routes[k]);
            for [k in 0...K] {
                constraint sum(routes[k], i => dem[i]) <= cap;
                c <- count(routes[k]);
                dist[k] <- c == 0 ? 0 : depot[routes[k][0]] + depot[routes[k][c - 1]] + sum(1...c, i => d[routes[k][i - 1]][routes[k][i]]);
            }
            minimize sum[k in 0...K](dist[k]);
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile cvrp");
    let sol = solve(
        &m,
        &Options {
            threads: 2,
            time_limit: Some(Duration::from_secs(2)),
            ..Options::default()
        },
    )
    .expect("solve cvrp");
    assert_eq!(sol.status, Status::Optimal);
    assert_eq!(sol.objectives, vec![26.0]);
}
