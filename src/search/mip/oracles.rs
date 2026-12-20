//! Independent exhaustive oracles for the structure-specific solvers.
use super::*;
const INF: f64 = f64::INFINITY;

#[test]
fn packing_matches_enumerated_binary_assignments() {
    for seed in 0..20 {
        let w = |i: usize, j: usize| ((j * 7 + i * 11 + seed * (j + 3) + i * j) % 13 + 1) as f64;
        let caps = [35., 28., 40.];
        let mut costs: Vec<_> = (0..12)
            .map(|j| ((j * 9 + seed) % 17) as f64 - 11.)
            .collect();
        costs.push(3.);
        let mut rows = vec![(0, 12, 1.)];
        for i in 0..3 {
            for j in 0..12 {
                rows.push((i, j, w(i, j)));
            }
        }
        let mut lp = LinearProgram::from_triplets(
            13,
            3,
            0.,
            costs,
            vec![0.; 13],
            vec![1.; 13],
            vec![caps[0], -INF, -INF],
            caps.to_vec(),
            vec![true; 13],
            vec![],
            rows,
        );
        lp.is_int[12] = false;
        lp.ux[12] = INF;
        let mut opt = INF;
        for mask in 0..4096 {
            let sum = |i| {
                (0..12)
                    .filter(|j| mask & (1 << j) != 0)
                    .map(|j| w(i, j))
                    .sum::<f64>()
            };
            if (0..3).all(|i| sum(i) <= caps[i]) {
                opt = opt.min(
                    3. * (caps[0] - sum(0))
                        + (0..12)
                            .filter(|j| mask & (1 << j) != 0)
                            .map(|j| lp.c[j])
                            .sum::<f64>(),
                );
            }
        }
        let (r, method) = solve_profiled(&lp, true, 0, None, 1);
        assert_eq!(method, "binary-packing-mitm");
        assert_eq!((r.primal_obj, r.dual_bound), (opt, opt));
        lp.lc[1] = 1.;
        assert!(packing::solve(&lp, None).is_none());
    }
}

#[test]
fn both_flow_orientations_match_edge_subset_reachability() {
    let edges = [
        (0, 1),
        (0, 2),
        (0, 3),
        (1, 2),
        (2, 1),
        (1, 3),
        (2, 4),
        (3, 4),
        (4, 3),
    ];
    let n = edges.len();
    for seed in 0..24 {
        let cost = |i: usize| ((i * 13 + seed * (i + 1)) % 17) as f64;
        let mut opt = INF;
        for mask in 0..1 << n {
            let mut seen = [true, false, false, false, false];
            let mut sum = 0.;
            for pass in 0..5 {
                for (i, &(u, v)) in edges.iter().enumerate() {
                    if mask & (1 << i) != 0 {
                        seen[v] |= seen[u];
                        if pass == 0 {
                            sum += cost(i);
                        }
                    }
                }
            }
            if seen[3] && seen[4] {
                opt = opt.min(sum);
            }
        }
        let mut coo = vec![];
        let mut rhs = vec![0.; 5 + n];
        let sign = if seed % 2 == 0 { 1. } else { -1. };
        rhs[0] = -3. * sign;
        rhs[3] = sign;
        rhs[4] = 2. * sign;
        let mut lc = rhs.clone();
        lc[5..].fill(-INF);
        let mut c = vec![0.; n * 2];
        let mut ints = vec![false; n * 2];
        ints[n..].fill(true);
        let mut upper = vec![1.; n * 2];
        upper[..n].fill(3.);
        for (i, &(u, v)) in edges.iter().enumerate() {
            c[n + i] = cost(i);
            coo.extend([
                (u, i, -sign),
                (v, i, sign),
                (5 + i, i, 1.),
                (5 + i, n + i, -3.),
            ]);
        }
        let mut lp = LinearProgram::from_triplets(
            n * 2,
            n + 5,
            0.,
            c,
            vec![0.; n * 2],
            upper,
            lc,
            rhs,
            ints,
            vec![],
            coo,
        );
        let (r, method) = solve_profiled(&lp, true, 0, None, 1);
        assert_eq!(method, "directed-terminal-tree");
        assert_eq!((r.primal_obj, r.dual_bound), (opt, opt));
        lp.ux[0] = 2.;
        assert!(terminal_tree::solve(&lp, None).is_none());
    }
}

#[test]
fn lot_duals_never_exclude_a_feasible_optimum() {
    // x0 - stock0 = a, stock0 + x1 - stock1 = b. For fixed
    // switches and integer capacities all extreme stocks are integral.
    for a in 0..4 {
        for b in 1..6 {
            for cap in a..=a + b {
                let cost = vec![2., 4., 1., 1., 6., 7.];
                let lp = LinearProgram::from_triplets(
                    6,
                    5,
                    0.,
                    cost,
                    vec![0.; 6],
                    vec![10., 10., 10., 10., 1., 1.],
                    vec![a as f64, b as f64, -INF, -INF, -INF],
                    vec![a as f64, b as f64, 0., 0., cap as f64],
                    vec![false, false, false, false, true, true],
                    vec![],
                    vec![
                        (0, 0, 1.),
                        (0, 2, -1.),
                        (1, 2, 1.),
                        (1, 1, 1.),
                        (1, 3, -1.),
                        (2, 0, 1.),
                        (2, 4, -10.),
                        (3, 1, 1.),
                        (3, 5, -10.),
                        (4, 0, 1.),
                    ],
                );
                let optimum = (0..=cap - a)
                    .map(|stock| {
                        let x = a + stock;
                        let y = b - stock;
                        2 * x + 4 * y + stock + 6 * i32::from(x > 0) + 7 * i32::from(y > 0)
                    })
                    .min()
                    .unwrap();
                let lb = lots::bound(&lp, None).unwrap().lower;
                assert!(lb > 0. && lb <= optimum as f64);
            }
        }
    }
}

#[test]
fn fixing_requires_the_bound_and_costs_of_the_same_multiplier() {
    // The raw multiplier -100 gives LB=-200, r=101. Pairing r with
    // the stronger zero-multiplier bound would eliminate x=1.
    let lp = LinearProgram::from_triplets(
        1,
        1,
        0.,
        vec![1.],
        vec![0.],
        vec![2.],
        vec![1.],
        vec![2.],
        vec![true],
        vec![],
        vec![(0, 0, 1.)],
    );
    let mut lo = lp.lx.clone();
    let mut hi = lp.ux.clone();
    assert!(reduced_cost_fix(&lp, &[-100.], 2., &mut lo, &mut hi));
    assert!(lo[0] <= 1. && hi[0] >= 1.);
    assert!(reduced_cost_fix(&lp, &[], 2., &mut lo, &mut hi));
}

#[test]
fn four_variable_exchange_preserves_matching_equalities() {
    let lp = LinearProgram::from_triplets(
        4,
        4,
        0.,
        vec![5., 1., 2., 3.],
        vec![0.; 4],
        vec![1.; 4],
        vec![1.; 4],
        vec![1.; 4],
        vec![true; 4],
        vec![],
        vec![
            (0, 0, 1.),
            (0, 1, 1.),
            (1, 2, 1.),
            (1, 3, 1.),
            (2, 0, 1.),
            (2, 2, 1.),
            (3, 1, 1.),
            (3, 3, 1.),
        ],
    );
    let (x, z) = exchange::polish(&lp, &[1., 0., 0., 1.], 8., None).unwrap();
    assert_eq!(x, [0., 1., 1., 0.]);
    assert_eq!(z, 3.);
}

#[test]
fn interrupted_integral_iterate_cannot_close_unresolved_search() {
    let lp = LinearProgram::from_triplets(
        3,
        1,
        0.,
        vec![1.; 3],
        vec![0.; 3],
        vec![1.; 3],
        vec![1.5],
        vec![INF],
        vec![true; 3],
        vec![],
        vec![(0, 0, 1.), (0, 1, 1.), (0, 2, 1.)],
    );
    let r = solve_mip_core(&lp, &[], true, 1, Some(Instant::now()), 100, true, INF, 0);
    assert!(r.dual_bound <= 2.);
    assert_ne!(r.status, Status::Infeasible);
    if r.status == Status::Optimal {
        assert_eq!(r.primal_obj, 2.);
    }
}

#[test]
fn original_box_recovers_a_continuous_endpoint() {
    let lp = LinearProgram::from_triplets(
        2,
        1,
        0.,
        vec![-2., 3.],
        vec![0.; 2],
        vec![1., 4.],
        vec![3.],
        vec![INF],
        vec![true, false],
        vec![],
        vec![(0, 0, 1.), (0, 1, 3.)],
    );
    let mut r = MipResult {
        status: Status::Feasible,
        x: vec![1., 0.666668],
        primal_obj: 0.000004,
        dual_bound: -2e-6,
        violation: 0.,
        nodes: 1,
        lp_iters: 0,
        fj_moves: 0,
    };
    exchange::sweep(&lp, &mut r);
    assert!(r.primal_obj.abs() < 1e-12);
    super::super::lattice::tighten_optimum(&lp, &mut r);
    assert_eq!(r.status, Status::Optimal);
}

#[test]
fn swap_reprices_the_continuous_variable_and_respects_deadline() {
    // Exactly one binary is active. For b=0 the minimum y is 4, for b=1 it is 0.
    let lp = LinearProgram::from_triplets(
        3,
        2,
        0.,
        vec![0., 0., 1.],
        vec![0.; 3],
        vec![1., 1., 5.],
        vec![1., 4.],
        vec![1., INF],
        vec![true, true, false],
        vec![],
        vec![(0, 0, 1.), (0, 1, 1.), (1, 1, 4.), (1, 2, 1.)],
    );
    let mut r = MipResult {
        status: Status::Feasible,
        x: vec![1., 0., 4.],
        primal_obj: 4.,
        dual_bound: -1.,
        violation: 0.,
        nodes: 1,
        lp_iters: 0,
        fj_moves: 0,
    };
    let y = recourse::column(&lp).unwrap();
    recourse::polish(&lp, y, &mut r, Some(Instant::now()));
    assert_eq!(r.primal_obj, 4.);
    recourse::polish(&lp, y, &mut r, None);
    assert_eq!(r.x, [0., 1., 0.]);
    assert_eq!(r.primal_obj, 0.);
    assert_eq!(r.dual_bound, -1.);
}
