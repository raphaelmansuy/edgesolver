use edgesolver::{
    Status,
    cdcl::{CpConstraint as C, CpModel, CpObjective as O, solve_cp_portfolio},
    vrp_cg::cvrp_bpc_exact_bound,
};
use std::time::Duration;

#[test]
fn directed_subset_routing_ignores_invalid_cutoff() {
    // 3->0->1->2->3 costs 4. Capacity 2 requires paying for one
    // extra departure and one extra return, each costing 10.
    let c = [0, 1, 10, 10, 10, 0, 1, 10, 10, 10, 0, 1, 1, 10, 10, 0];
    let solve = |cost: &[i32], dem: &[i32], cap| {
        cvrp_bpc_exact_bound(3, cost, dem, cap, 1, &[], Duration::from_secs(1))
    };
    assert_eq!(solve(&c, &[1; 3], 3), Some((4, 4, 1)));
    assert_eq!(solve(&c, &[1; 3], 2), Some((23, 23, 1)));
    assert!(solve(&c[..15], &[1; 3], 2).is_none());
    assert!(solve(&c, &[1; 2], 2).is_none());
    assert!(solve(&c, &[1, 0, 1], 2).is_none());
}

#[test]
fn extreme_difference_projection_does_not_wrap() {
    let mut model = CpModel {
        names: vec!["x".into(), "y".into()],
        lo: vec![i64::MIN; 2],
        hi: vec![i64::MAX; 2],
        constraints: vec![C::DiffLe(0, 1, -2)],
        objective: O::MaximizeVar(0),
    };
    let max = solve_cp_portfolio(&model, None, 1);
    assert_eq!(max.status, Status::Optimal);
    assert_eq!(max.objective, Some(i64::MAX - 2));
    model.objective = O::MinimizeVar(1);
    assert_eq!(
        solve_cp_portfolio(&model, None, 1).objective,
        Some(i64::MIN + 2)
    );
    model.hi[1] = i64::MIN;
    assert_eq!(
        solve_cp_portfolio(&model, None, 1).status,
        Status::Infeasible
    );
}

#[test]
fn reversed_chain_uses_difference_solver_past_the_sweep_limit() {
    let n = 128;
    let model = CpModel {
        names: (0..n).map(|i| i.to_string()).collect(),
        lo: vec![0; n],
        hi: vec![1000; n],
        constraints: (1..n).rev().map(|i| C::DiffLe(i - 1, i, -1)).collect(),
        objective: O::MinimizeVar(n - 1),
    };
    let sol = solve_cp_portfolio(&model, None, 1);
    assert_eq!(sol.objective, Some(127));
    assert_eq!(sol.sat_vars_allocated, 0);
    assert!(model.accepts(&sol.values));
}
