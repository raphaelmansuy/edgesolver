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
        assert!(terminal_tree::solve(&lp, None, &mut 1).is_none());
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
                let lb = lots::bound(&lp, None, &mut 32).unwrap().lower;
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
    let r = solve_mip_core(
        &lp,
        &[],
        true,
        1,
        Some(Instant::now()),
        100,
        true,
        INF,
        0,
        None,
    );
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

fn incumbent(lp: &LinearProgram, x: Vec<f64>) -> MipResult {
    let (violation, primal_obj) = eval_primal(lp, &x);
    assert_eq!(violation, 0.);
    MipResult {
        status: Status::Feasible,
        x,
        primal_obj,
        dual_bound: -INF,
        violation,
        nodes: 0,
        lp_iters: 0,
        fj_moves: 0,
    }
}

#[test]
fn bounded_search_improves_without_claiming_a_global_bound() {
    let lp = LinearProgram::from_triplets(
        2,
        1,
        0.,
        vec![1., 2.],
        vec![0.; 2],
        vec![INF; 2],
        vec![3.],
        vec![INF],
        vec![true; 2],
        vec![],
        vec![(0, 0, 2.), (0, 1, 1.)],
    );
    assert!(matches!(
        Refinement::select(&lp, 64),
        Refinement::Neighborhood
    ));
    let mut r = incumbent(&lp, vec![0., 3.]);
    neighborhood::improve(&lp, &mut r, None, 0);
    assert_eq!(r.nodes, 0);
    neighborhood::improve(&lp, &mut r, None, 64);
    assert_eq!(r.primal_obj, 2.);
    assert!(r.nodes <= 64 && r.lp_iters > 0);
    assert_eq!(r.status, Status::Feasible);
    assert_eq!(r.dual_bound, -INF);
}

#[test]
fn signed_capacity_cuts_hold_for_every_feasible_flow() {
    // Two balances share an internal arc. Both signs, mixed capacities,
    // and multiple arcs using the same gate exercise the aggregated cuts.
    let mut checked = 0;
    for a in -3..=3 {
        for b in -3..=3 {
            let lp = LinearProgram::from_triplets(
                5,
                5,
                0.,
                vec![0.; 5],
                vec![0.; 5],
                vec![4., 3., 4., 1., 1.],
                vec![a as f64, b as f64, -INF, -INF, -INF],
                vec![a as f64, b as f64, 0., 0., 0.],
                vec![false, false, false, true, true],
                vec![],
                vec![
                    (0, 0, 1.),
                    (0, 1, -1.),
                    (1, 1, 1.),
                    (1, 2, -1.),
                    (2, 0, 1.),
                    (2, 3, -4.),
                    (3, 1, 1.),
                    (3, 4, -3.),
                    (4, 2, 1.),
                    (4, 3, -4.),
                ],
            );
            let network = flow_mir::Network::detect(&lp).unwrap();
            let mut cuts = Vec::new();
            for k in 0..32 {
                let point: Vec<_> = (0..5)
                    .map(|j| {
                        if k & (1 << j) == 0 {
                            0.
                        } else {
                            lp.ux[j] * 0.75
                        }
                    })
                    .collect();
                network.separate(&point, &mut cuts);
            }
            for mid in 0..=6 {
                let m = mid as f64 / 2.;
                for y in 0..4 {
                    let x = [
                        m + a as f64,
                        m,
                        m - b as f64,
                        (y & 1) as f64,
                        (y >> 1) as f64,
                    ];
                    if eval_primal(&lp, &x).0 > 0. {
                        continue;
                    }
                    for (row, lo, hi) in &cuts {
                        let val: f64 = row.iter().map(|&(j, c)| x[j] * c).sum();
                        assert!(*lo <= val && val <= *hi);
                        checked += 1;
                    }
                }
            }
        }
    }
    assert!(checked > 1000);
}

#[test]
fn activation_price_respects_integer_optima_and_continuous_gates() {
    for c in -5..=5 {
        let mut lp = LinearProgram::from_triplets(
            3,
            3,
            0.,
            vec![c as f64, -4., 1.],
            vec![0.; 3],
            vec![1.; 3],
            vec![0., -INF, -INF],
            vec![INF, 0., 1.],
            vec![true; 3],
            vec![],
            vec![
                (0, 0, -1.),
                (0, 1, 1.),
                (0, 2, 1.),
                (1, 0, -2.),
                (1, 1, 1.),
                (1, 2, 1.),
                (2, 1, 1.),
                (2, 2, 1.),
            ],
        );
        let mut r = incumbent(&lp, vec![0.; 3]);
        let p = activation::Pricing::detect(&lp).unwrap();
        p.improve(&lp, &mut r, None, 100);
        let optimum = 0f64.min(c as f64 - 4.);
        assert!(r.dual_bound <= optimum + 1e-9 && r.dual_bound >= optimum - 1e-7);
        lp.is_int[0] = false;
        assert!(activation::Pricing::detect(&lp).is_none());
    }
}

#[test]
fn parity_checks_integer_reconstruction_and_work_limits() {
    for rhs in -3..=3 {
        let lp = LinearProgram::from_triplets(
            4,
            2,
            7.,
            vec![2., -3., 1., 0.],
            vec![0., 0., 0., -1.],
            vec![1., 1., 1., 2.],
            vec![rhs as f64, 1.],
            vec![rhs as f64, 1.],
            vec![true; 4],
            vec![],
            vec![
                (0, 0, 1.),
                (0, 1, -1.),
                (0, 2, 3.),
                (0, 3, -2.),
                (1, 0, 1.),
                (1, 1, 1.),
            ],
        );
        let mut best = INF;
        for mask in 0..8 {
            for y in -1..=2 {
                let (err, obj) = eval_primal(
                    &lp,
                    &[
                        (mask & 1) as f64,
                        ((mask >> 1) & 1) as f64,
                        (mask >> 2) as f64,
                        y as f64,
                    ],
                );
                if err == 0. {
                    best = best.min(obj);
                }
            }
        }
        let got = parity::solve(&lp, None, 8);
        assert_eq!(got.map_or(INF, |r| r.primal_obj), best);
        assert!(parity::solve(&lp, None, 1).is_none());
        assert!(parity::solve(&lp, Some(Instant::now()), 8).is_none());
    }
}

#[test]
fn projected_equipment_and_route_bounds_respect_all_small_integer_optima() {
    // Two parallel arcs, two commodities, two capacities per arc.
    // Enumerate both split decisions and every binary equipment plan.
    for seed in 0..24 {
        let a = 1 + seed % 3;
        let b = 1 + seed % 4;
        let mut coo = vec![];
        let mut cost = vec![];
        for e in 0..2 {
            for k in 0..2 {
                let j = 2 * e + k;
                coo.extend([(2 * k, j, -1.), (2 * k + 1, j, 1.), (4 + e, j, 1.)]);
                cost.push((1 + (seed + e * 3) % 5) as f64);
            }
            coo.extend([(4 + e, 4 + 2 * e, -2.), (4 + e, 5 + 2 * e, -5.)]);
        }
        cost.extend((0..4).map(|i| (3 + (13 * i + seed) % 9) as f64));
        let mut rhs = vec![-(a as f64), a as f64, -(b as f64), b as f64, -INF, -INF];
        let mut upper = rhs.clone();
        upper[4..].fill(0.);
        let mut lp = LinearProgram::from_triplets(
            8,
            6,
            -7.,
            cost,
            vec![0.; 8],
            vec![INF, INF, INF, INF, 1., 1., 1., 1.],
            rhs.clone(),
            upper,
            vec![true; 8],
            vec![],
            coo,
        );
        let mut optimum = INF;
        for mask in 0..16 {
            for x in 0..=a {
                for y in 0..=b {
                    let mut point = vec![x as f64, y as f64, (a - x) as f64, (b - y) as f64];
                    point.extend((0..4).map(|i| ((mask >> i) & 1) as f64));
                    let (v, z) = eval_primal(&lp, &point);
                    if v == 0. {
                        optimum = optimum.min(z);
                    }
                }
            }
        }
        let mut result = incumbent(&lp, vec![a as f64, 0., 0., b as f64, 1., 1., 1., 1.]);
        let design = capacity::Design::detect(&lp).unwrap();
        assert!(matches!(
            Refinement::select(&lp, 100),
            Refinement::Design(_)
        ));
        design.improve(&lp, &mut result, None);
        assert_eq!(eval_primal(&lp, &result.x), (0., result.primal_obj));
        assert!(result.primal_obj >= optimum);
        assert!(result.dual_bound > lp.c0 && result.dual_bound <= optimum + 1e-9);
        lp.is_int[4] = false;
        assert!(capacity::Design::detect(&lp).is_none());
        lp.is_int[4] = true;
        rhs[1] += 1.;
        lp.lc[1] = rhs[1];
        lp.uc[1] = rhs[1];
        assert!(capacity::Design::detect(&lp).is_none());
    }
}

#[test]
fn opposite_flows_share_capacity_and_require_reversed_endpoints() {
    for d in 1..=10 {
        let v = d as f64;
        let mut lp = LinearProgram::from_triplets(
            4,
            3,
            0.,
            vec![0., 0., 3., 7.],
            vec![0.; 4],
            vec![INF, INF, 1., 2.],
            vec![-v, v, -INF],
            vec![-v, v, 0.],
            vec![true; 4],
            vec![],
            vec![
                (0, 0, -1.),
                (0, 1, 1.),
                (1, 0, 1.),
                (1, 1, -1.),
                (2, 0, 1.),
                (2, 1, 1.),
                (2, 2, -3.),
                (2, 3, -7.),
            ],
        );
        let mut best = INF;
        for a in 0..=1 {
            for b in 0..=2 {
                if a * 3 + b * 7 >= d {
                    best = best.min((3 * a + 7 * b) as f64);
                }
            }
        }
        let mut result = incumbent(&lp, vec![v, 0., 1., 2.]);
        let selected = Refinement::select(&lp, 10);
        assert!(matches!(selected, Refinement::Shared(_)));
        selected.apply(&lp, &mut result, None, 10);
        assert!(result.dual_bound >= v - 1e-7 && result.dual_bound <= best + 1e-9);
        lp.row_val[1] = -1.;
        assert!(capacity::Shared::detect(&lp).is_none());
    }
}

#[test]
fn strict_layer_order_excludes_the_free_two_cycle() {
    // Columns 0,1 enter from outside, 2,3 leave, 4,5 form a zero-cost
    // cycle. The final columns are the potentials of the two layers.
    let mut lp = LinearProgram::from_triplets(
        8,
        6,
        0.,
        vec![3., 3., 2., 2., 0., 0., 0., 0.],
        vec![0.; 8],
        vec![1.; 8],
        vec![1., 1., 0., 0., -1., -1.],
        vec![1., 1., 0., 0., INF, INF],
        vec![true; 8],
        vec![],
        vec![
            (0, 0, 1.),
            (0, 5, 1.),
            (1, 1, 1.),
            (1, 4, 1.),
            (2, 0, -1.),
            (2, 5, -1.),
            (2, 2, 1.),
            (2, 4, 1.),
            (3, 1, -1.),
            (3, 4, -1.),
            (3, 3, 1.),
            (3, 5, 1.),
            (4, 4, -2.),
            (4, 6, -1.),
            (4, 7, 1.),
            (5, 5, -2.),
            (5, 7, -1.),
            (5, 6, 1.),
        ],
    );
    let best = (0..256)
        .map(|m| (0..8).map(|j| ((m >> j) & 1) as f64).collect::<Vec<_>>())
        .map(|x| eval_primal(&lp, &x))
        .filter(|&(v, _)| v == 0.)
        .map(|(_, z)| z)
        .fold(INF, f64::min);
    let mut result = incumbent(&lp, vec![1., 1., 1., 1., 0., 0., 0., 0.]);
    let selected = Refinement::select(&lp, 10);
    assert!(matches!(selected, Refinement::Routes(_)));
    selected.apply(&lp, &mut result, None, 10);
    assert_eq!(best, 5.);
    assert!((result.dual_bound - best).abs() < 1e-7);
    lp.lc[4] = -2.;
    assert!(ordered_routes::Routes::detect(&lp).is_none());
}

#[test]
fn early_neighborhood_releases_time_without_double_counting_nodes() {
    let lp = LinearProgram::from_triplets(
        2,
        1,
        0.,
        vec![1., 2.],
        vec![0.; 2],
        vec![INF; 2],
        vec![3.],
        vec![INF],
        vec![true; 2],
        vec![],
        vec![(0, 0, 2.), (0, 1, 1.)],
    );
    let mut plan = Refinement::Neighborhood;
    let end = Instant::now() + std::time::Duration::from_secs(1);
    assert!(plan.start_neighborhood(&lp, Some(end), 10).is_none());
    let r = plan
        .start_neighborhood(&lp, Some(end), 2 * neighborhood::MAX_NODES)
        .unwrap();
    assert_eq!(r.primal_obj, 2.);
    assert!(r.nodes > 0 && r.nodes <= neighborhood::MAX_NODES);
    assert_eq!(r.dual_bound, -INF);
    assert!(matches!(plan, Refinement::None));
    assert_eq!(plan.search_deadline(end), end);
}

#[test]
fn exhausted_callback_never_returns_a_rejected_incumbent() {
    let lp = LinearProgram::from_triplets(
        1,
        1,
        0.,
        vec![1.],
        vec![0.],
        vec![2.],
        vec![1.],
        vec![INF],
        vec![true],
        vec![],
        vec![(0, 0, 1.)],
    );
    let empty = solve_mip(&lp, true, 0, None, 0);
    assert_eq!((empty.status, empty.nodes), (Status::Unknown, 0));
    for budget in [1, 2] {
        let r = solve_mip_with_callback(&lp, true, 0, None, budget, |z, _| {
            if z < 2. {
                CallbackAction::AddLazyCuts(vec![(vec![(0, 1.)], 2., INF)])
            } else {
                CallbackAction::Accept
            }
        });
        assert!(r.nodes <= budget);
        if budget == 1 {
            assert_eq!(r.status, Status::Unknown);
            assert!(r.primal_obj.is_infinite() && r.violation > 0.);
        } else {
            assert_eq!(r.status, Status::Optimal);
            assert_eq!(r.primal_obj, 2.);
        }
    }
}

#[test]
fn inventory_mir_and_reconstruction_survive_signed_balances() {
    for d in 1..=6 {
        // x,r pairs with weights two and one. The last two columns
        // are surplus supply. Derive those independently in enumeration.
        let mut coo = vec![];
        let mut lo = vec![];
        let mut hi = vec![];
        let mut row = |l, u, terms: &[(usize, f64)]| {
            coo.extend(terms.iter().map(|&(j, a)| (lo.len(), j, a)));
            lo.push(l);
            hi.push(u);
        };
        for j in [0, 2, 4, 6] {
            row(-INF, 2., &[(j, 1.)]);
            row(0., INF, &[(j, 1.), (j + 1, -1.)]);
        }
        for j in [4, 6] {
            row(0., INF, &[(j, 1.), (j - 3, -1.)]);
        }
        row(-3., -3., &[(0, -2.), (2, -1.), (8, 1.)]);
        row(-1., -1., &[(1, 2.), (3, 1.), (4, -2.), (6, -1.), (9, 1.)]);
        for (j, b, s) in [(0, 0., 8), (4, -(d as f64), 9)] {
            let mut q = vec![(j, -2.), (j + 1, 2.), (j + 2, -1.), (j + 3, 1.)];
            row(-INF, b, &q);
            q.push((s, 1.));
            row(b, INF, &q);
        }
        let mut lp = LinearProgram::from_triplets(
            10,
            lo.len(),
            -2.,
            vec![1., -1., 4., -4., 1., 0., 4., 0., 0., 0.],
            vec![0.; 10],
            vec![2., 2., 2., 2., 2., 2., 2., 2., 8., 8.],
            lo,
            hi,
            vec![true; 10],
            vec![],
            coo,
        );
        let plan = inventory::Inventory::detect(&lp).unwrap();
        let mut best = INF;
        for mut code in 0..3usize.pow(8) {
            let mut x = [0.; 10];
            for v in &mut x[..8] {
                *v = (code % 3) as f64;
                code /= 3;
            }
            x[8] = 2. * x[0] + x[2] - 3.;
            x[9] = 2. * (x[4] - x[1]) + x[6] - x[3] - 1.;
            let (err, z) = eval_primal(&lp, &x);
            if err == 0. {
                best = best.min(z);
            }
        }
        let mut r = MipResult::unknown(10);
        plan.improve(&lp, &mut r, None);
        assert!(best.is_finite() && r.dual_bound.is_finite() && r.dual_bound <= best + 1e-9);
        if r.status == Status::Feasible {
            assert_eq!(eval_primal(&lp, &r.x), (0., r.primal_obj));
            assert!(r.primal_obj >= best);
        }
        lp.is_int[1] = false;
        assert!(inventory::Inventory::detect(&lp).is_none());
        lp.is_int[1] = true;
        lp.lc[8] = -1e-12;
        assert!(inventory::Inventory::detect(&lp).is_none());
        lp.lc[8] = 0.;
        *lp.lc.last_mut().unwrap() += 1e-12;
        assert!(inventory::Inventory::detect(&lp).is_none());
    }
}

#[test]
fn lifted_choices_match_full_binary_enumeration() {
    let mut coo = vec![(0, 0, 1.), (0, 1, 1.), (1, 2, 1.), (1, 3, 1.)];
    for j in 0..4 {
        coo.push((j + 2, j, -1.));
    }
    for k in 0..4 {
        coo.push((2 + k / 2, k + 4, 1.));
        coo.push((4 + k % 2, k + 4, 1.));
    }
    let mut lp = LinearProgram::from_triplets(
        8,
        6,
        5.,
        vec![0.; 8],
        vec![0.; 8],
        vec![1.; 8],
        vec![1., 1., 0., 0., 0., 0.],
        vec![1., 1., 0., 0., 0., 0.],
        vec![true; 8],
        vec![],
        coo,
    );
    for seed in 0..30 {
        for (j, c) in lp.c.iter_mut().enumerate() {
            *c = ((seed + 7 * j) * (j + 3) % 17) as f64;
        }
        let mut best = INF;
        for code in 0..256 {
            let x = (0..8).map(|j| ((code >> j) & 1) as f64).collect::<Vec<_>>();
            let (err, z) = eval_primal(&lp, &x);
            if err == 0. {
                best = best.min(z);
            }
        }
        let (r, method) = solve_profiled(&lp, true, 0, None, 32);
        assert_eq!(method, "lifted-assignment");
        assert_eq!((r.primal_obj, r.dual_bound), (best, best));
        assert!(r.nodes <= 32);
    }
    let mut budget = 2;
    assert!(lifted::solve(&lp, None, &mut budget).is_none());
    assert_eq!(budget, 1);
    lp.c[4] = -1.;
    let mut budget = 32;
    assert!(lifted::solve(&lp, None, &mut budget).is_none());
    lp.c[4] = 0.;
    lp.row_val[lp.row_ptr[2]] = 0.5;
    assert!(lifted::solve(&lp, None, &mut budget).is_none());
}

#[test]
fn continuous_fixed_point_roundoff_keeps_an_ordered_interval() {
    let lp = LinearProgram::from_triplets(
        1,
        1,
        0.,
        vec![1.],
        vec![0.],
        vec![29.],
        vec![29f64.next_up()],
        vec![INF],
        vec![false],
        vec![],
        vec![(0, 0, 1.)],
    );
    let mut l = lp.lx.clone();
    let mut u = lp.ux.clone();
    assert!(fbbt(&lp, &mut l, &mut u));
    assert!(l[0] <= u[0] && l[0] <= 29. && u[0] >= 29.);
    let _ = solve_sparse_dual_simplex(&lp, Some(&l), Some(&u), None, 20, false, None);
    let mut bad = lp;
    bad.lc[0] = 30.;
    assert!(!fbbt(&bad, &mut l, &mut u));
}

#[test]
fn shared_link_detour_reprices_bounded_equipment() {
    // Sending five units directly costs 30. Via the third vertex each
    // link needs both the two-unit and three-unit bundle.
    let mut rows = vec![];
    for (i, (a, b)) in [(0, 1), (0, 2), (2, 1)].into_iter().enumerate() {
        let j = 4 * i;
        rows.extend([
            (a, j, -1.),
            (a, j + 1, 1.),
            (b, j, 1.),
            (b, j + 1, -1.),
            (3 + i, j, 1.),
            (3 + i, j + 1, 1.),
            (3 + i, j + 2, -2.),
            (3 + i, j + 3, -3.),
        ]);
    }
    let lp = LinearProgram::from_triplets(
        12,
        6,
        0.,
        vec![0., 0., 15., 15., 0., 0., 2., 5., 0., 0., 2., 5.],
        vec![0.; 12],
        [10., 10., 1., 1.].repeat(3),
        vec![-5., 5., 0., -INF, -INF, -INF],
        vec![-5., 5., 0., 0., 0., 0.],
        vec![true; 12],
        vec![],
        rows,
    );
    let mut r = incumbent(&lp, vec![5., 0., 1., 1., 0., 0., 0., 0., 0., 0., 0., 0.]);
    capacity::Shared::detect(&lp)
        .unwrap()
        .improve(&lp, &mut r, None);
    assert_eq!(eval_primal(&lp, &r.x), (0., 14.));
    assert!(r.dual_bound <= 14.);
}

#[test]
fn common_resource_proves_both_branches_or_declines() {
    for seed in 0..12 {
        let mut lp = LinearProgram::from_triplets(
            7,
            3,
            3.,
            vec![1., 3., -8., -9., 4., 7., -3.],
            vec![0.; 7],
            vec![INF, 2., 1., 1., 3., 3., 1.],
            vec![-INF; 3],
            vec![(seed % 4) as f64, (seed / 4) as f64, 2.],
            vec![false, false, true, true, true, true, true],
            vec![],
            vec![
                (0, 0, -1.),
                (0, 1, -1.),
                (0, 2, 5.),
                (0, 4, -2.),
                (0, 6, 12.),
                (1, 0, -1.),
                (1, 1, -1.),
                (1, 3, 6.),
                (1, 5, -3.),
                (1, 6, 12.),
                (2, 0, 1.),
            ],
        );
        let mut best = INF;
        // Include half-unit purchases, both shared choices, and every
        // private decision, even nonminimal relief.
        for k in 0..3200 {
            let mut q = k;
            let mut x = vec![];
            for count in [5, 5, 2, 2, 4, 4, 2] {
                let scale = if x.len() < 2 { 0.5 } else { 1. };
                x.push((q % count) as f64 * scale);
                q /= count;
            }
            let (v, z) = eval_primal(&lp, &x);
            if v == 0. {
                best = best.min(z);
            }
        }
        let r = common_resource::solve(&lp, None).unwrap();
        assert_eq!((r.primal_obj, r.dual_bound), (best, best));
        assert!(common_resource::solve(&lp, Some(Instant::now())).is_none());
        lp.c[6] = -100.;
        assert!(common_resource::solve(&lp, None).is_none());
        lp.c[6] = -3.;
        lp.uc[1] += 0.1;
        assert!(common_resource::solve(&lp, None).is_none());
    }
}

#[test]
fn support_rounding_can_drop_an_integral_lp_choice_without_claiming_a_bound() {
    let lp = LinearProgram::from_triplets(
        4,
        3,
        0.,
        vec![0., 0., 0., 1.],
        vec![0.; 4],
        vec![1., 1., 1., 20.],
        vec![-INF, 10., 10.],
        vec![2., INF, INF],
        vec![true, true, true, false],
        vec![],
        vec![
            (0, 0, 1.),
            (0, 1, 1.),
            (0, 2, 1.),
            (1, 0, 2.),
            (1, 1, 8.),
            (1, 3, 1.),
            (2, 0, 2.),
            (2, 2, 8.),
            (2, 3, 1.),
        ],
    );
    let r = recourse::round_support(&lp, &[1., 0.5, 0.5, 4.], None).unwrap();
    assert_eq!(r.x, vec![0., 1., 1., 2.]);
    assert_eq!(r.dual_bound, -INF);
}

#[test]
fn modular_path_cuts_are_valid_for_both_wrap_directions() {
    for (l, h) in [(7., 8.), (1., 2.), (5., 5.), (0., 9.)] {
        // Two paid periods in [2,5], with their sum in [l,h] mod 10.
        let lp = LinearProgram::from_triplets(
            6,
            3,
            0.,
            vec![-1., 0., 1., 10., 10., 0.],
            vec![0.; 6],
            vec![9., 9., 9., 1., 1., 1.],
            vec![2., 2., l],
            vec![5., 5., h],
            vec![false, false, false, true, true, true],
            vec![],
            vec![
                (0, 0, -1.),
                (0, 1, 1.),
                (0, 3, 10.),
                (1, 1, -1.),
                (1, 2, 1.),
                (1, 4, 10.),
                (2, 0, -1.),
                (2, 2, 1.),
                (2, 5, 10.),
            ],
        );
        let mut r = MipResult::unknown(6);
        if let Some((lower, _)) = periodic::Clocks::detect(&lp).and_then(|c| c.bound(&lp, None)) {
            r.retain_bound(lower);
        }
        let optimum = (4..=10)
            .map(|i| (i, (i % 10) as f64))
            .find(|&(_, z)| z >= l && z <= h);
        if let Some((z, _)) = optimum {
            assert!(r.dual_bound <= z as f64 + 1e-8);
            if l == 7. {
                assert!(r.dual_bound >= 7. - 1e-8);
            }
        }
    }
}

#[test]
fn fixed_charge_forest_matches_all_bounded_flows() {
    let arcs = [(0, 1), (0, 2), (0, 3), (1, 2), (2, 1), (1, 3), (3, 1)];
    for seed in 0..16 {
        let n = arcs.len();
        let mut terms = vec![];
        let mut c = vec![0.; 2 * n];
        let mut b = vec![-1., -1., 1., 1.];
        b.resize(4 + n, 0.);
        let mut lower = b.clone();
        lower[4..].fill(-INF);
        for (j, &(a, d)) in arcs.iter().enumerate() {
            c[j] = ((seed + 3 * j) % 5 + 1) as f64;
            c[n + j] = ((seed * j + j + 1) % 7) as f64;
            terms.extend([(a, j, -1.), (d, j, 1.), (4 + j, j, 1.), (4 + j, n + j, -2.)]);
        }
        let lp = LinearProgram::from_triplets(
            2 * n,
            4 + n,
            0.,
            c,
            vec![0.; 2 * n],
            [vec![2.; n], vec![1.; n]].concat(),
            lower,
            b,
            [vec![false; n], vec![true; n]].concat(),
            vec![],
            terms,
        );
        let mut best = INF;
        for mut code in 0..3usize.pow(n as u32) {
            let mut x = vec![0.; 2 * n];
            for j in 0..n {
                x[j] = (code % 3) as f64;
                x[j + n] = x[j].min(1.);
                code /= 3;
            }
            let (v, z) = eval_primal(&lp, &x);
            if v == 0. {
                best = best.min(z);
            }
        }
        let r = terminal_tree::solve(&lp, None, &mut 1).unwrap();
        assert_eq!((r.primal_obj, r.dual_bound), (best, best));
    }
}

#[test]
fn repeated_weight_cuts_preserve_all_feasible_class_counts() {
    let mut checked = 0;
    for b in 11..46 {
        let weights = [3.1, 5.25, 8.];
        let mut lp = LinearProgram::from_triplets(
            24,
            1,
            0.,
            vec![0.; 24],
            vec![0.; 24],
            vec![20.; 24],
            vec![-INF],
            vec![b as f64],
            vec![true; 24],
            vec![],
            (0..24).map(|j| (0, j, weights[j % 3])).collect(),
        );
        let mut x = vec![0.; 24];
        x[0] = b as f64 / weights[0];
        let mut cuts = vec![];
        repeated_weights::separate(&lp, &x, &mut cuts);
        for (row, _, rhs) in &cuts {
            checked += 1;
            assert!(row.iter().map(|&(j, a)| x[j] * a).sum::<f64>() > *rhs);
            for a in 0..=15 {
                for b1 in 0..=9 {
                    for c in 0..=6 {
                        let t = [a as f64, b1 as f64, c as f64];
                        if (0..3).map(|j| t[j] * weights[j]).sum::<f64>() <= b as f64 {
                            assert!(
                                row.iter()
                                    .filter(|&&(j, _)| j < 3)
                                    .map(|&(j, w)| w * t[j])
                                    .sum::<f64>()
                                    <= *rhs
                            );
                        }
                    }
                }
            }
        }
        cuts.clear();
        lp.is_int[19] = false;
        repeated_weights::separate(&lp, &x, &mut cuts);
        assert!(cuts.is_empty());
    }
    assert!(checked > 20);
}

#[test]
fn transport_prices_allow_continuous_flows_and_ignore_side_constraints_safely() {
    for seed in 0..12 {
        let mut rows = vec![];
        for j in 0..4 {
            rows.extend([
                (j / 2, j, 1.),
                (2 + j % 2, j, 1.),
                (4 + j, j, 1.),
                (4 + j, j + 4, -4.),
            ]);
        }
        // An extra constraint can force a fractional flow even though
        // the priced relaxation admits an integral optimum.
        rows.push((8, 0, 1.));
        let mut lp = LinearProgram::from_triplets(
            8,
            9,
            0.25,
            (0..8)
                .map(|j| ((j * 7 + seed * (j + 3)) % 19 + 1) as f64)
                .collect(),
            vec![0.; 8],
            vec![4., 4., 4., 4., 1., 1., 1., 1.],
            vec![4., 4., 4., 4., -INF, -INF, -INF, -INF, 0.5],
            vec![4., 4., 4., 4., 0., 0., 0., 0., 4.],
            vec![false, false, false, false, true, true, true, true],
            vec![],
            rows,
        );
        let witness = |v: f64| {
            vec![
                v,
                4. - v,
                4. - v,
                v,
                1.,
                if v == 4. { 0. } else { 1. },
                if v == 4. { 0. } else { 1. },
                1.,
            ]
        };
        let opt = eval_primal(&lp, &witness(0.5))
            .1
            .min(eval_primal(&lp, &witness(4.)).1);
        let mut r = incumbent(&lp, witness(2.));
        let net = flow_mir::Network::detect(&lp).unwrap();
        flow_mir::bound(&lp, &net, &mut r, None);
        assert!(r.dual_bound > 0. && r.dual_bound <= opt);
        assert_eq!(eval_primal(&lp, &r.x), (0., r.primal_obj));
        lp.is_int[4..].fill(false);
        assert!(flow_mir::Network::detect(&lp).is_none());
    }
}

#[test]
fn activation_split_covers_both_children_with_a_node_limit() {
    // The LP opens 3/2 identical groups. At most one can open integrally.
    let mut rows = vec![];
    for j in 0..2 {
        for i in [2 * j, 2 * j + 1] {
            rows.extend([(i, j, -2.), (i, 2 + 2 * j, 1.), (i, 3 + 2 * j, 1.)]);
        }
    }
    rows.extend((2..6).map(|j| (4, j, 1.)));
    let lp = LinearProgram::from_triplets(
        6,
        5,
        0.,
        vec![-1., -1., 0., 0., 0., 0.],
        vec![0.; 6],
        vec![1.; 6],
        vec![0., -INF, 0., -INF, -INF],
        vec![INF, 0., INF, 0., 3.],
        vec![true, true, false, false, false, false],
        vec![],
        rows,
    );
    for budget in [1, 2, 4, 6] {
        let mut r = incumbent(&lp, vec![0.; 6]);
        activation::Pricing::detect(&lp)
            .unwrap()
            .improve(&lp, &mut r, None, budget);
        assert!(r.nodes <= budget && r.dual_bound <= -1. + 1e-8);
        assert_eq!(eval_primal(&lp, &r.x), (0., r.primal_obj));
        if budget >= 4 {
            assert!(r.nodes >= 2);
        }
    }
}

#[test]
fn total_prices_are_invariant_to_equation_scaling() {
    let mut costs = vec![-1.; 20];
    costs[18..].fill(0.);
    let mut integers = vec![true; 20];
    integers[18..].fill(false);
    let mut a: Vec<_> = (0..18)
        .map(|j| (j / 9, j, if j < 9 { 1. } else { 4. }))
        .collect();
    a.extend([(0, 18, -1.), (1, 19, -4.)]);
    let mut lp = LinearProgram::from_triplets(
        20,
        2,
        0.,
        costs,
        vec![0.; 20],
        vec![1.; 20],
        vec![0.; 2],
        vec![0.; 2],
        integers,
        vec![],
        a,
    );
    let p = total_priority(&lp, &[-8., 2.]).unwrap();
    assert!(p[..18].iter().all(|&v| v == 8.));
    lp.uc[1] = 1.;
    assert!(total_priority(&lp, &[-8., 2.]).is_none());
}

#[test]
fn polar_cut_preserves_every_knapsack_pattern() {
    for cap in [5., 7., 9., 11.] {
        let weights = [2., 3., 4., 4., 5., 5., 3., 2.];
        let mut ints = vec![true; 128];
        ints[127] = false;
        let lp = LinearProgram::from_triplets(
            128,
            1,
            0.,
            vec![0.; 128],
            vec![0.; 128],
            vec![1.; 128],
            vec![-INF],
            vec![cap],
            ints,
            vec![],
            weights
                .iter()
                .enumerate()
                .map(|(j, &w)| (0, j, w))
                .collect(),
        );
        let mut hull = polar::Hull::detect(&lp, None).pop().unwrap();
        let mut iters = 0;
        let mut x = vec![1.; 128];
        for t in 0..10 {
            if let Some((terms, _, rhs)) = hull.separate(&x, &mut iters, None) {
                assert!(terms.iter().map(|&(j, c)| c * x[j]).sum::<f64>() > rhs);
                for mask in 0_usize..256 {
                    let active = |j: usize| mask & (1 << j) != 0;
                    if weights
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| active(*j))
                        .map(|(_, w)| w)
                        .sum::<f64>()
                        <= cap
                    {
                        assert!(
                            terms
                                .iter()
                                .filter(|(j, _)| active(*j))
                                .map(|(_, c)| c)
                                .sum::<f64>()
                                <= rhs
                        );
                    }
                }
            } else {
                assert!(t > 0);
            }
            for (j, v) in x.iter_mut().enumerate() {
                *v = ((13 * j + 7 * t) % 11) as f64 / 10.;
            }
        }
    }
}

#[test]
fn incidence_bounds_are_checked_against_the_actual_columns() {
    let rows = (0_usize..16)
        .flat_map(|i| {
            (0_usize..16)
                .filter(move |&j| (i ^ j).count_ones() <= 1)
                .map(move |j| (i, j, 1.))
        })
        .collect();
    let mut lp = LinearProgram::from_triplets(
        16,
        16,
        0.,
        vec![-1.; 16],
        vec![0.; 16],
        vec![1.; 16],
        vec![-INF; 16],
        vec![1.; 16],
        vec![true; 16],
        vec![],
        rows,
    );
    // The four-dimensional radius-one balls admit two antipodal choices.
    let lb = incidence::packing(&lp).unwrap();
    assert_eq!(lb, -2.);
    for bits in 0u32..65536 {
        if -(bits.count_ones() as f64) < lb {
            assert!((0..16).any(|i| {
                lp.col_idx[lp.row_ptr[i]..lp.row_ptr[i + 1]]
                    .iter()
                    .filter(|&&j| bits & (1 << j) != 0)
                    .count()
                    > 1
            }));
        }
    }
    lp.uc[0] = 2.;
    assert!(incidence::packing(&lp).is_none());
    let masks = [3, 5, 6, 7, 1, 2, 4];
    let cuts = incidence::triples(3, &masks, &[0.5, 0.5, 0.5, 0., 0., 0., 0.]);
    assert_eq!(
        cuts,
        vec![(vec![(0, 1.), (1, 1.), (2, 1.), (3, 1.)], -INF, 1.)]
    );
}

#[test]
fn interrupted_disjunction_proof_keeps_the_previous_bound() {
    let mut rows = vec![(0, 0, 1.), (0, 1, 1.), (1, 2, 1.), (1, 3, 1.)];
    for j in 0..4 {
        rows.extend([(2 + j, 4, 1.), (2 + j, j, -2.)]);
    }
    let lp = LinearProgram::from_triplets(
        6,
        6,
        17.,
        vec![0., 0., 0., 0., 1e5, 0.],
        vec![0.; 6],
        vec![1., 1., 1., 1., 4., 1.],
        vec![1., 1., 0., 0., 0., 0.],
        vec![1., 1., INF, INF, INF, INF],
        vec![true, true, true, true, false, false],
        vec![],
        rows,
    );
    let mut result = MipResult::unknown(6);
    result.dual_bound = 100017.;
    disjunction::Test::detect(&lp)
        .unwrap()
        .improve(&lp, &mut result, None, 0);
    assert_eq!(result.dual_bound, 100017.);
    disjunction::Test::detect(&lp)
        .unwrap()
        .improve(&lp, &mut result, None, 64);
    assert!((100018. ..=200017.).contains(&result.dual_bound));
    assert!(result.nodes <= 64);
}

#[test]
fn dense_envelope_requires_a_positive_aggregate() {
    let lp = LinearProgram::from_triplets(
        2,
        2,
        0.,
        vec![-2., 3.],
        vec![0.; 2],
        vec![INF; 2],
        vec![-INF; 2],
        vec![7., 4.],
        vec![true; 2],
        vec![],
        vec![(0, 0, 2.), (0, 1, -1.), (1, 0, -1.), (1, 1, 3.)],
    );
    let bounded = neighborhood::envelope(&lp, &[-1., -1.]).unwrap();
    assert_eq!(bounded.ux, [11., 5.]);
    assert!(neighborhood::envelope(&lp, &[-1., 0.]).is_none());
    for a in 0..20 {
        for b in 0..20 {
            let x = [f64::from(a), f64::from(b)];
            if eval_primal(&lp, &x).0 == 0. {
                assert_eq!(eval_primal(&bounded, &x), eval_primal(&lp, &x));
            }
        }
    }
}

#[test]
fn exchanges_rebuild_totals_and_recheck_unpriced_rows() {
    // Column zero blocks each cheaper assignment, which can coexist.
    let mut rows = vec![
        (0, 0, 1.),
        (0, 1, 1.),
        (1, 0, 1.),
        (1, 2, 1.),
        (2, 0, 1.),
        (2, 1, 1.),
        (2, 18, -1.),
        (3, 2, 1.),
        (3, 19, -1.),
    ];
    for i in 4..8 {
        rows.push((i, 18 + i % 2, 1.));
    }
    rows.extend([(8, 1, 1.), (8, 2, 1.)]);
    let mut ints = vec![true; 20];
    ints[18..].fill(false);
    let mut costs = vec![0.; 20];
    costs[..3].copy_from_slice(&[-4., -3., -2.]);
    let mut lp = LinearProgram::from_triplets(
        20,
        9,
        0.,
        costs,
        vec![0.; 20],
        vec![1.; 20],
        vec![-INF, -INF, 0., 0., -INF, -INF, -INF, -INF, -INF],
        vec![1., 1., 0., 0., 2., 2., 2., 2., 2.],
        ints,
        vec![],
        rows,
    );
    for cap in [1., 2.] {
        lp.uc[8] = cap;
        let mut result = MipResult::unknown(20);
        let mut x = vec![0.; 20];
        x[0] = 1.;
        x[18] = 1.;
        result.offer(&lp, x);
        swaps::Totals::detect(&lp)
            .unwrap()
            .improve(&lp, &mut result, None);
        assert_eq!(result.primal_obj, -3. - cap);
        assert_eq!(eval_primal(&lp, &result.x), (0., result.primal_obj));
    }
}

#[test]
fn restricted_search_cannot_publish_its_local_optimum() {
    // The LP pays 10 for half a unit. The first cheap integer cover
    // costs 20, but the column excluded by the trial cutoff costs only 11.
    let lp = LinearProgram::from_triplets(
        2,
        1,
        0.,
        vec![20., 11.],
        vec![0.; 2],
        vec![1.; 2],
        vec![1.],
        vec![INF],
        vec![true; 2],
        vec![],
        vec![(0, 0, 2.), (0, 1, 1.)],
    );
    let r = neighborhood::kernel(&lp, &[10.], true, 0, None, 90).unwrap();
    assert_eq!(r.primal_obj, 20.);
    assert!(r.dual_bound > 10. && r.dual_bound <= 10.005);
    assert!(r.nodes <= 30);
}

#[test]
fn setup_frontier_covers_both_sides_under_small_budgets() {
    // Two products, two periods. After fixing setups, the only free
    // decisions are the two quantities carried from the first period.
    // The stock box intersected with bounds on their sum is integral.
    let mut split = false;
    for a in 0..=2 {
        for cap in (a + 3)..=(a + 8) {
            let mut rows = vec![];
            for i in 0..2 {
                let j = 6 * i;
                let r = 4 * i;
                rows.extend([
                    (r, j, 1.),
                    (r, j + 2, -1.),
                    (r + 1, j + 2, 1.),
                    (r + 1, j + 1, 1.),
                    (r + 1, j + 3, -1.),
                    (r + 2, j, 1.),
                    (r + 2, j + 4, -9.),
                    (r + 3, j + 1, 1.),
                    (r + 3, j + 5, -9.),
                    (8, j, 1.),
                    (8, j + 4, 1.),
                    (9, j + 1, 1.),
                    (9, j + 5, 2.),
                ]);
            }
            let lp = LinearProgram::from_triplets(
                12,
                10,
                0.,
                vec![0., 1., 1., 0., 4., 9., 1., 0., 2., 0., 3., 11.],
                vec![0.; 12],
                [9., 9., 9., 9., 1., 1.].repeat(2),
                vec![a as f64, 3., -INF, -INF, 1., 4., -INF, -INF, -INF, -INF],
                vec![a as f64, 3., 0., 0., 1., 4., 0., 0., cap as f64, 11.],
                [false, false, false, false, true, true].repeat(2),
                vec![],
                rows,
            );
            let mut best = f64::INFINITY;
            for u in 0..=3 {
                for v in 0..=4 {
                    let x = [
                        (a + u) as f64,
                        (3 - u) as f64,
                        u as f64,
                        0.,
                        f64::from(a + u > 0),
                        f64::from(u < 3),
                        (1 + v) as f64,
                        (4 - v) as f64,
                        v as f64,
                        0.,
                        1.,
                        f64::from(v < 4),
                    ];
                    let (err, z) = eval_primal(&lp, &x);
                    if err == 0. {
                        best = best.min(z);
                    }
                }
            }
            let mut previous = 0.;
            for budget in [1, 2, 3, 4, 5, 8, 40] {
                let mut left = budget;
                let r = lots::bound(&lp, None, &mut left).unwrap();
                assert!(left > 0 && left <= budget);
                split |= budget - left >= 3;
                assert!(previous <= r.lower && r.lower <= best);
                previous = r.lower;
                if let Some((z, x)) = r.incumbent {
                    assert_eq!(eval_primal(&lp, &x), (0., z));
                    assert!(z >= best);
                }
            }
            let mut left = 32;
            lots::bound(&lp, Some(Instant::now()), &mut left);
            assert!(left >= 31);
        }
    }
    assert!(split);
}

#[test]
fn deviation_cover_reconstructs_original_signed_slacks() {
    // Assign one of two tasks to each bin. The cross assignment has
    // equal weights. A side constraint rules it out in the second run.
    let lp = LinearProgram::from_triplets(
        8,
        7,
        0.,
        vec![0., 0., 0., 0., 1., 1., 1., 1.],
        vec![0.; 8],
        vec![1.; 8],
        vec![1., 1., -INF, -INF, 0., 0., 0.],
        vec![1., 1., 1., 1., INF, 0., 0.],
        vec![true, true, true, true, false, false, false, false],
        vec![],
        vec![
            (0, 0, 1.),
            (0, 2, 1.),
            (1, 1, 1.),
            (1, 3, 1.),
            (2, 0, 1.),
            (2, 1, 1.),
            (3, 2, 1.),
            (3, 3, 1.),
            (4, 0, 0.2),
            (4, 1, 0.5),
            (4, 2, 0.5),
            (4, 3, 0.3),
            (5, 0, -0.1),
            (5, 1, -0.25),
            (5, 2, 0.25),
            (5, 3, 0.15),
            (5, 4, 1.),
            (5, 5, -1.),
            (6, 0, 0.1),
            (6, 1, 0.25),
            (6, 2, -0.25),
            (6, 3, -0.15),
            (6, 6, 1.),
            (6, 7, -1.),
        ],
    );
    let plan = deviation::Balance::detect(&lp).unwrap();
    let mut r = MipResult::unknown(8);
    plan.improve(&lp, &mut r, None);
    assert_eq!(r.primal_obj, 0.);
    assert_eq!(&r.x[..4], &[0., 1., 1., 0.]);
    assert_eq!(r.dual_bound, -INF);
    let mut restricted = lp;
    restricted.ux[1] = 0.;
    let mut r = MipResult::unknown(8);
    plan.improve(&restricted, &mut r, None);
    assert_eq!(r.status, Status::Unknown);
}

#[test]
fn priced_chains_restore_stops_and_reject_overloaded_runs() {
    // Each group can start one run covering both periods, or pay
    // a second setup. Capacities admit the two longer runs together.
    let mut rows = vec![];
    for g in 0..2 {
        let j = 7 * g;
        let i = 4 + 4 * g;
        rows.extend([
            (2 * g, j + 2, 1.),
            (2 * g + 1, j + 3, 1.),
            (2 * g + 1, j + 4, 1.),
            (i, j, 1.),
            (i, j + 2, -1.),
            (i + 1, j + 2, 1.),
            (i + 1, j + 3, -1.),
            (i + 1, j + 5, -1.),
            (i + 2, j + 3, 1.),
            (i + 2, j + 4, 1.),
            (i + 2, j + 6, -1.),
            (i + 3, j + 1, 1.),
            (i + 3, j + 4, -1.),
            (12, j, 1.),
            (13, j + 1, 1.),
        ]);
    }
    let mut lp = LinearProgram::from_triplets(
        14,
        14,
        0.,
        [1., 2., 1., 1., 1., 0., 0.].repeat(2),
        vec![0.; 14],
        vec![1.; 14],
        [vec![1.; 4], vec![0.; 8], vec![-INF; 2]].concat(),
        [vec![1.; 4], vec![0.; 8], vec![2.; 2]].concat(),
        [true, true, false, false, false, false, false].repeat(2),
        vec![],
        rows,
    );
    let map: Vec<_> = (0..14).collect();
    let x = runs::priced(&lp, &map, &lp, &[0.; 14], None).unwrap();
    assert_eq!(eval_primal(&lp, &x), (0., 6.));
    assert!(runs::priced(&lp, &map, &lp, &[0.; 14], Some(Instant::now())).is_none());
    lp.uc[12] = 1.;
    assert!(runs::priced(&lp, &map, &lp, &[0.; 14], None).is_none());
}

#[test]
fn calendar_bound_respects_every_small_inventory_optimum() {
    // With setups fixed this is a capacitated network with integral
    // supplies and costs. Enumerate every pair of production schedules
    // with no discarded stock, independent of nominal run choices.
    let mut rng = crate::Rng(471);
    let mut solved = 0;
    let mut tested = 0;
    for _ in 0..72 {
        let mut c = vec![0.; 18];
        let mut hi = vec![9.; 18];
        let mut integer = vec![false; 18];
        let mut rhs = vec![0.; 15];
        let mut lower = vec![-INF; 15];
        let mut rows = vec![];
        let mut schedules = [vec![], vec![]];
        for (i, options) in schedules.iter_mut().enumerate() {
            let hold = 1 + rng.index(4);
            let j = 9 * i;
            for t in 0..3 {
                let d = rng.index(3) + usize::from(t == 2);
                let setup = 1 + rng.index(8);
                let load = rng.index(3);
                c[j + 3 + t] = hold as f64;
                c[j + 6 + t] = setup as f64;
                hi[j + 6 + t] = 1.;
                integer[j + 6 + t] = true;
                let row = 3 * i + t;
                rhs[row] = d as f64;
                lower[row] = d as f64;
                rows.extend([
                    (row, j + t, 1.),
                    (row, j + 3 + t, -1.),
                    (6 + row, j + t, 1.),
                    (6 + row, j + 6 + t, -9.),
                    (12 + t, j + t, 1.),
                    (12 + t, j + 6 + t, load as f64),
                ]);
                if t > 0 {
                    rows.push((row, j + 2 + t, 1.));
                }
            }
            let a = rhs[i * 3] as usize;
            let b = a + rhs[i * 3 + 1] as usize;
            let total = b + rhs[i * 3 + 2] as usize;
            for u in a..=total {
                for v in b.max(u)..=total {
                    let mut x = vec![0.; 18];
                    x[j] = u as f64;
                    x[j + 1] = (v - u) as f64;
                    x[j + 2] = (total - v) as f64;
                    x[j + 3] = (u - a) as f64;
                    x[j + 4] = (v - b) as f64;
                    for k in j..j + 3 {
                        x[k + 6] = f64::from(x[k] > 0.);
                    }
                    options.push(x);
                }
            }
        }
        for v in &mut rhs[12..] {
            *v = (3 + rng.index(7)) as f64;
        }
        let lp = LinearProgram::from_triplets(
            18,
            15,
            0.,
            c,
            vec![0.; 18],
            hi,
            lower,
            rhs,
            integer,
            vec![],
            rows,
        );
        let mut optimum = INF;
        for a in &schedules[0] {
            for b in &schedules[1] {
                let x: Vec<_> = a.iter().zip(b).map(|(x, y)| x + y).collect();
                let (v, z) = eval_primal(&lp, &x);
                if v == 0. {
                    optimum = optimum.min(z);
                }
            }
        }
        let mut budget = 2;
        let plan = lots::bound(&lp, None, &mut budget).unwrap();
        assert!(plan.lower <= optimum && budget == 1);
        tested += usize::from(optimum.is_finite());
        if plan.closed {
            let (z, x) = plan.incumbent.unwrap();
            assert_eq!(z, optimum);
            assert_eq!(eval_primal(&lp, &x), (0., optimum));
            solved += 1;
        }
    }
    assert!(tested >= 30 && solved > 0);
}

#[test]
fn grouped_facilities_redistribute_capacity_and_respect_quotas() {
    // Four groups of four switches each, one open switch per group.
    // Two cheap types can absorb all six demands with a unit of slack
    // per type. Starting from one switch per type forces costly routes.
    let mut terms = vec![];
    let mut cost = vec![0.; 112];
    let mut low = vec![-INF; 26];
    let mut high = vec![0.; 26];
    for j in 0..16 {
        terms.extend([(j, j, -2.), (22 + j / 4, j, 1.)]);
        for k in 0..6 {
            let x = 16 + j * 6 + k;
            terms.extend([(j, x, 1.), (16 + k, x, 1.)]);
            cost[x] = if j % 4 == k / 3 {
                1.
            } else {
                10. + (j % 4) as f64
            };
        }
    }
    low[16..].fill(1.);
    high[16..].fill(1.);
    let mut int = vec![false; 112];
    int[..16].fill(true);
    let lp = LinearProgram::from_triplets(
        112,
        26,
        0.,
        cost,
        vec![0.; 112],
        vec![1.; 112],
        low,
        high,
        int,
        vec![],
        terms,
    );
    let mut r = MipResult::unknown(112);
    dispatch::Dispatch::detect(&lp)
        .unwrap()
        .improve(&lp, &mut r, None);
    assert_eq!(eval_primal(&lp, &r.x), (0., 6.));
    assert_eq!(r.dual_bound, -INF);
}

#[test]
fn dispatch_packs_incompatible_sizes_without_relaxing_capacity() {
    let n = 10;
    let mut rows = vec![];
    for i in 0..n {
        rows.push((i, i, -10.));
        for j in 0..n {
            let x = n + i * n + j;
            rows.push((i, x, if j % 2 == 0 { 7. } else { 3. }));
            rows.push((n + j, x, 1.));
        }
    }
    let lp = LinearProgram::from_triplets(
        110,
        20,
        0.,
        [vec![1.; n], vec![0.; n * n]].concat(),
        vec![0.; 110],
        vec![1.; 110],
        [vec![-INF; n], vec![1.; n]].concat(),
        [vec![0.; n], vec![1.; n]].concat(),
        vec![true; 110],
        vec![],
        rows,
    );
    let mut r = MipResult::unknown(110);
    dispatch::Dispatch::detect(&lp)
        .unwrap()
        .improve(&lp, &mut r, None);
    assert_eq!(eval_primal(&lp, &r.x), (0., 5.));
    assert_eq!(r.dual_bound, -INF);
}

#[test]
fn phase_moves_preserve_wraps_and_recheck_free_intervals() {
    let lp = LinearProgram::from_triplets(
        6,
        3,
        0.,
        vec![-1., 0., 1., 10., 10., 0.],
        vec![0.; 6],
        vec![9., 9., 9., 1., 1., 1.],
        vec![2., 2., 4.],
        vec![5., 5., 8.],
        vec![false, false, false, true, true, true],
        vec![],
        vec![
            (0, 0, -1.),
            (0, 1, 1.),
            (0, 3, 10.),
            (1, 1, -1.),
            (1, 2, 1.),
            (1, 4, 10.),
            (2, 0, -1.),
            (2, 2, 1.),
            (2, 5, 10.),
        ],
    );
    let mut r = MipResult::unknown(6);
    r.offer(&lp, vec![6., 0., 4., 1., 0., 1.]);
    assert_eq!(r.primal_obj, 8.);
    periodic::Clocks::detect(&lp)
        .unwrap()
        .improve(&lp, &mut r, None);
    assert_eq!(eval_primal(&lp, &r.x), (0., 4.));
    assert_eq!(r.dual_bound, -INF);
}

#[test]
fn minimax_reconstructs_signed_residuals_and_declines_fractional_weights() {
    let mut terms = vec![(0, 1, 2.), (0, 2, 2.), (1, 3, 2.), (1, 4, 2.)];
    for i in 0..4 {
        terms.extend([
            (i / 2, 5 + i, if i % 2 == 0 { 1. } else { -1. }),
            (2 + i, 0, 1.),
            (2 + i, 5 + i, -1.),
        ]);
    }
    let mut lp = LinearProgram::from_triplets(
        9,
        6,
        0.,
        vec![1., 0., 0., 0., 0., 0., 0., 0., 0.],
        vec![0.; 9],
        vec![INF, 1., 1., 1., 1., INF, INF, INF, INF],
        vec![2., 2., 0., 0., 0., 0.],
        vec![2., 2., INF, INF, INF, INF],
        vec![false, true, true, true, true, false, false, false, false],
        vec![],
        terms,
    );
    let mut r = MipResult::unknown(9);
    minimax::Residuals::detect(&lp)
        .unwrap()
        .improve(&lp, &mut r, None);
    assert_eq!(eval_primal(&lp, &r.x), (0., 0.));
    assert_eq!(r.dual_bound, -INF);
    lp.row_val[0] = 1.5;
    assert!(minimax::Residuals::detect(&lp).is_none());
}

#[test]
fn priced_groups_respect_every_two_bin_partition() {
    let n = 6;
    let mut terms = vec![];
    let mut lower = vec![-8.; 2 * n];
    let mut upper = vec![INF; 2 * n];
    let weight = |i: usize, j: usize| {
        if i == j {
            8.
        } else {
            ((i * 7 + j * 3) % 4 + 1) as f64
        }
    };
    for i in 0..n {
        for g in 0..2 {
            let r = 2 * i + g;
            terms.push((r, i, 1.));
            terms.push((2 * n + i, n + r, 1.));
            terms.push((3 * n + g, n + r, 1.));
            for j in 0..n {
                terms.push((r, n + 2 * j + g, -weight(i, j)));
            }
        }
    }
    for q in [&mut lower, &mut upper] {
        q.extend(vec![1.; n]);
        q.extend([3., 3.]);
    }
    let mut lp = LinearProgram::from_triplets(
        3 * n,
        3 * n + 2,
        0.,
        [vec![1.; n], vec![0.; 2 * n]].concat(),
        vec![0.; 3 * n],
        [vec![INF; n], vec![1.; 2 * n]].concat(),
        lower,
        upper,
        [vec![false; n], vec![true; 2 * n]].concat(),
        vec![],
        terms,
    );
    let mut opt = INF;
    for mask in 0usize..1 << n {
        if mask.count_ones() != 3 {
            continue;
        }
        let mut x = vec![0.; 3 * n];
        for i in 0..n {
            x[n + 2 * i + ((mask >> i) & 1)] = 1.;
        }
        for r in 0..2 * n {
            let cost = lp.lc[r]
                - (lp.row_ptr[r] + 1..lp.row_ptr[r + 1])
                    .map(|k| lp.row_val[k] * x[lp.col_idx[k]])
                    .sum::<f64>();
            x[r / 2] = x[r / 2].max(cost);
        }
        let (err, z) = eval_primal(&lp, &x);
        assert_eq!(err, 0.);
        opt = opt.min(z);
    }
    let plan = groups::Groups::detect(&lp).unwrap();
    let mut found = MipResult::unknown(lp.num_vars);
    plan.exchange(&lp, &mut found, None);
    assert_eq!(eval_primal(&lp, &found.x), (0., opt));
    let bound = groups::bound(&plan, opt, None).unwrap();
    assert!(bound > 0. && bound <= opt);
    lp.lc[0] += 1.;
    assert!(groups::Groups::detect(&lp).is_none());
}

#[test]
fn one_sided_slacks_keep_fixed_columns_and_reject_excess() {
    let mut terms = vec![];
    for i in 0..2 {
        terms.extend([
            (i, i * 2, 1.),
            (i, i * 2 + 1, 1.),
            (i, 4 + i * 2, 1.),
            (i, 5 + i * 2, 2.),
        ]);
    }
    let mut lp = LinearProgram::from_triplets(
        8,
        2,
        0.,
        vec![1., -1., 1., -1., 0., 0., 0., 0.],
        vec![0.; 8],
        vec![INF, 0., INF, 0., 1., 1., 1., 1.],
        vec![2.; 2],
        vec![2.; 2],
        vec![false, false, false, false, true, true, true, true],
        vec![],
        terms,
    );
    let mut r = MipResult::unknown(8);
    minimax::Residuals::detect(&lp)
        .unwrap()
        .improve(&lp, &mut r, None);
    assert_eq!(eval_primal(&lp, &r.x), (0., 0.));
    lp.ux[1] = 1.;
    assert!(minimax::Residuals::detect(&lp).is_none());
}

#[test]
fn unknown_trial_cost_never_blocks_a_checked_incumbent() {
    let p = crate::lp_fmt::parse("Minimize 10 x\nSubject To x >= 1\nBinary x\nEnd").unwrap();
    let mut result = MipResult::unknown(1);
    result.primal_obj = 0.;
    result.retain_bound(9.);
    assert_eq!(result.dual_bound, 9.);
    result.offer(&p.lp, vec![1.]);
    assert_eq!(result.status, Status::Feasible);
    assert_eq!(result.primal_obj, 10.);
    result.offer(&p.lp, vec![0.]);
    result.retain_bound(11.);
    assert_eq!(result.primal_obj, 10.);
    assert_eq!(result.dual_bound, 9.);
}

#[test]
fn dual_coordinate_prices_are_safe_on_signed_rows() {
    for seed in 1..=48 {
        let mut rng = crate::Rng(seed);
        let n = 8;
        let mut rows = vec![];
        let mut lower = vec![];
        let mut upper = vec![];
        for i in 0..5 {
            let mut b = 0.;
            for j in 0..n {
                let w = rng.index(11) as f64 - 5.;
                rows.push((i, j, w));
                if j % 2 == 0 {
                    b += w;
                }
            }
            lower.push(if i % 3 == 0 { -INF } else { b });
            upper.push(if i % 3 == 1 { INF } else { b });
        }
        let cost = (0..n).map(|_| rng.index(23) as f64 - 11.).collect();
        let lp = LinearProgram::from_triplets(
            n,
            5,
            3.,
            cost,
            vec![0.; n],
            vec![1.; n],
            lower,
            upper,
            vec![true; n],
            vec![],
            rows,
        );
        let y: Vec<_> = (0..5).map(|_| rng.unit() * 10. - 5.).collect();
        let bound = dual_sweep::bound(&lp, &lp.lx, &lp.ux, &y, None);
        assert!(bound.is_finite());
        for pattern in 0..1 << n {
            let x: Vec<_> = (0..n).map(|j| ((pattern >> j) & 1) as f64).collect();
            let (v, z) = eval_primal(&lp, &x);
            if v == 0. {
                assert!(bound <= z, "{seed} {bound} > {z}")
            }
        }
    }
}

#[test]
fn priced_terminal_cuts_match_optional_vertex_enumeration() {
    // Twelve required vertices exceed the subset DP cutoff. Exhaust the
    // remaining vertex subsets, then find their MST by Kruskal's algorithm.
    let mut rng = crate::Rng(977);
    let mut solved = 0;
    for trial in 0..32 {
        let mut edges = vec![];
        for v in 1..16 {
            for u in 0..v {
                if u + 1 == v || rng.index(6) == 0 {
                    edges.push((1 + rng.index(20), u, v));
                }
            }
        }
        edges.sort_unstable();
        let mut best = usize::MAX;
        for mask in 0usize..16 {
            let mut label: [usize; 16] = std::array::from_fn(|i| i);
            let mut price = 0;
            let set = (mask << 12) | 4095;
            for &(w, u, v) in &edges {
                if (set >> u) & (set >> v) & 1 == 0 || label[u] == label[v] {
                    continue;
                }
                price += w;
                let (a, b) = (label[u], label[v]);
                for id in &mut label {
                    if *id == a {
                        *id = b;
                    }
                }
            }
            if (0..16).all(|i| set >> i & 1 == 0 || label[i] == label[0]) {
                best = best.min(price);
            }
        }
        let n = 2 * edges.len();
        let sign = if trial % 2 == 0 { 1. } else { -1. };
        let mut hi = vec![0.; 16 + n];
        hi[..12].fill(sign);
        hi[0] = -11. * sign;
        let mut lo = hi.clone();
        lo[16..].fill(-INF);
        let mut upper = vec![1.; 2 * n];
        upper[..n].fill(11.);
        let mut ints = vec![false; 2 * n];
        ints[n..].fill(true);
        let mut c = vec![0.; 2 * n];
        let mut terms = vec![];
        for (p, &(w, a, b)) in edges.iter().enumerate() {
            for (i, u, v) in [(2 * p, a, b), (2 * p + 1, b, a)] {
                c[n + i] = w as f64;
                terms.extend([
                    (u, i, -1.),
                    (v, i, 1.),
                    (16 + i, i, 1.),
                    (16 + i, n + i, -11.),
                ]);
            }
        }
        let mut lp = LinearProgram::from_triplets(
            2 * n,
            16 + n,
            0.,
            c,
            vec![0.; 2 * n],
            upper,
            lo,
            hi,
            ints,
            vec![],
            terms,
        );
        let mut budget = 4096;
        if let Some(r) = terminal_tree::solve(&lp, None, &mut budget) {
            assert_eq!((r.primal_obj, r.dual_bound), (best as f64, best as f64));
            assert_eq!(r.nodes + budget, 4096);
            solved += 1;
        }
        assert!(terminal_tree::solve(&lp, None, &mut 1).is_none());
        lp.c[n] += 1.;
        assert!(terminal_tree::solve(&lp, None, &mut budget).is_none());
    }
    assert!(solved >= 24, "closed {solved} of 32 networks");
}

#[test]
fn open_column_prices_respect_enumerated_cover_optima() {
    // Positive costs and positive coefficients make demand a sufficient
    // enumeration cap even though every declared upper bound is infinite.
    for seed in 0..64 {
        let demand = 2 + seed % 7;
        let a = 1 + seed % 4;
        let b = 1 + (seed * 7) % 5;
        let c = 2 + seed % 11;
        let d = 1 + (seed * 3) % 7;
        let optimum = (0..=demand)
            .flat_map(|x| (0..=demand).map(move |y| (x, y)))
            .filter(|&(x, y)| a * x + b * y >= demand && x + 2 * y >= 2)
            .map(|(x, y)| c * x + d * y)
            .min()
            .unwrap();
        let p = LinearProgram::from_triplets(
            2,
            2,
            -1.,
            vec![c as f64, d as f64],
            vec![0.; 2],
            vec![INF; 2],
            vec![demand as f64, -INF],
            vec![INF, -2.],
            vec![true; 2],
            vec![],
            vec![(0, 0, a as f64), (0, 1, b as f64), (1, 0, -1.), (1, 1, -2.)],
        );
        let lb = dual_sweep::cone_bound(&p, None).unwrap();
        assert!(lb > -1. && lb <= (optimum - 1) as f64);
    }
}

#[test]
fn prices_flow_through_zero_cost_columns_in_either_order() {
    // min 3x, 2x >= f, f = 4. Reversing the column order requires
    // revisiting the price of f after the capacity price decreases.
    for x in 0..2 {
        let f = 1 - x;
        let mut costs = vec![0.; 2];
        costs[x] = 3.;
        let lp = LinearProgram::from_triplets(
            2,
            2,
            0.,
            costs,
            vec![0.; 2],
            vec![INF; 2],
            vec![-INF, 4.],
            vec![0., 4.],
            vec![x == 0, x == 1],
            vec![],
            vec![(0, x, -2.), (0, f, 1.), (1, f, 1.)],
        );
        let lb = dual_sweep::cone_bound(&lp, None).unwrap();
        assert!((5.999999..=6.).contains(&lb));
        assert!(dual_sweep::cone_bound(&lp, Some(Instant::now())).is_none());
    }
}

#[test]
fn paired_repairs_move_across_multiple_tight_equalities() {
    let p = LinearProgram::from_triplets(
        4,
        2,
        0.,
        vec![7., 2., 6., 3.],
        vec![0.; 4],
        vec![1.; 4],
        vec![1.; 2],
        vec![1.; 2],
        vec![true, true, true, false],
        vec![],
        vec![(0, 0, 1.), (0, 1, 1.), (1, 2, 1.), (1, 3, 1.)],
    );
    let mut r = MipResult::unknown(4);
    r.offer(&p, vec![1., 0., 1., 0.]);
    exchange::sweep(&p, &mut r);
    assert!(exchange::polish(&p, &r.x, r.primal_obj, Some(Instant::now())).is_none());
    assert_eq!(r.primal_obj, 13.);
    let (x, z) = exchange::polish(&p, &r.x, r.primal_obj, None).unwrap();
    assert_eq!(x, vec![0., 1., 0., 1.]);
    assert_eq!(z, 5.);
}

#[test]
fn literal_rounding_restores_continuous_recourse() {
    let p = LinearProgram::from_triplets(
        2,
        1,
        0.,
        vec![0., 1.],
        vec![0.; 2],
        vec![1., INF],
        vec![10000.],
        vec![10000.],
        vec![true, false],
        vec![],
        vec![(0, 0, 10000.), (0, 1, 1.)],
    );
    let mut r = MipResult::unknown(2);
    r.offer(&p, vec![1. - 1e-8, 1e-4]);
    trail::snap(&p, &mut r, None);
    assert_eq!(r.x, vec![1., 0.]);
    assert_eq!(r.primal_obj, 0.);
}

#[test]
fn cancellation_preserves_signed_balances_under_permutation() {
    for b in 0..3 {
        let v = (b + 1) % 3;
        let w = (b + 2) % 3;
        for net in -4i32..=4 {
            let mut integer = vec![false; 3];
            integer[b] = true;
            let mut hi = vec![INF; 3];
            hi[b] = 1.;
            let p = LinearProgram::from_triplets(
                3,
                3,
                0.,
                vec![0.; 3],
                vec![0.; 3],
                hi,
                vec![-INF, -INF, net as f64],
                vec![0., 12., net as f64],
                integer,
                vec![],
                vec![
                    (0, v, 1.),
                    (0, b, -12.),
                    (1, w, 1.),
                    (1, b, 12.),
                    (2, v, 1.),
                    (2, w, -1.),
                ],
            );
            let mut guide = vec![0.5; 3];
            guide[v] = 1. + net.max(0) as f64;
            guide[w] = 1. + (-net).max(0) as f64;
            let x = trail::cancel(&p, &guide).unwrap();
            assert_eq!(eval_primal(&p, &x).0, 0.);
            assert_eq!(x[v] - x[w], net as f64);
            assert_eq!(x[v] * x[w], 0.);
        }
    }
}

#[test]
fn cancellation_rejects_a_broken_row_and_refit_preserves_the_gate() {
    let p = LinearProgram::from_triplets(
        3,
        3,
        0.,
        vec![0., 1., 1.],
        vec![0.; 3],
        vec![1., INF, INF],
        vec![-INF, -INF, 4.],
        vec![0., 10., INF],
        vec![true, false, false],
        vec![],
        vec![
            (0, 1, 1.),
            (0, 0, -10.),
            (1, 2, 1.),
            (1, 0, 10.),
            (2, 1, 1.),
            (2, 2, 1.),
        ],
    );
    // v+w is not invariant under cancelling (v,w).
    assert!(trail::cancel(&p, &[0.5, 3., 2.]).is_none());
    let start = [1., 8., 0.];
    assert!(trail::refit(&p, &start, Some(Instant::now()), &mut 0).is_none());
    let x = trail::refit(&p, &start, None, &mut 0).unwrap();
    assert_eq!(x, vec![1., 4., 0.]);
}

#[test]
fn eager_exchange_cannot_replace_branching_incumbent() {
    let n = 32;
    let p = LinearProgram::from_triplets(
        n,
        0,
        0.,
        vec![1.; n],
        vec![0.; n],
        vec![1.; n],
        vec![],
        vec![],
        vec![true; n],
        vec![],
        vec![],
    );
    let (branch, extra) = exchange::portfolio(&p, &vec![1.; n], n as f64, None);
    assert_eq!(branch.unwrap().1, 20.);
    assert_eq!(extra.unwrap().1, 0.);
}

#[test]
fn cardinality_walk_accepts_only_checked_improvements() {
    let mut p = LinearProgram::from_triplets(
        3,
        2,
        0.,
        vec![-1.; 3],
        vec![0.; 3],
        vec![1.; 3],
        vec![-INF; 2],
        vec![1., 2.],
        vec![true; 3],
        vec![],
        vec![
            (0, 0, 1.),
            (0, 1, 1.),
            (0, 2, -1.),
            (1, 0, 1.),
            (1, 1, 1.),
            (1, 2, 1.),
        ],
    );
    assert!(exchange::walk(&p, Some(Instant::now())).is_none());
    let x = exchange::walk(&p, None).unwrap();
    assert_eq!(eval_primal(&p, &x), (0., -2.));
    p.c[0] = -2.;
    assert!(exchange::walk(&p, None).is_none());
}

#[test]
fn conditional_gate_bounds_cover_every_continuous_vertex() {
    // Disjoint rays v,w. For each binary choice the feasible set is a
    // segment, so testing both endpoints gives the exact optimum.
    for b in 0..3 {
        let v = (b + 1) % 3;
        let w = (b + 2) % 3;
        for cap in 1..=5 {
            for a in [-7., 0., 4.] {
                for d in [-9., 0., 5.] {
                    let mut costs = vec![0.; 4];
                    costs[v] = a;
                    costs[w] = d;
                    costs[3] = -0.25;
                    let mut hi = vec![INF; 4];
                    hi[b] = 1.;
                    hi[3] = 2.;
                    let mut integer = vec![false; 4];
                    integer[b] = true;
                    let r = cap as f64;
                    let p = LinearProgram::from_triplets(
                        4,
                        3,
                        1.5,
                        costs,
                        vec![0.; 4],
                        hi,
                        vec![-INF, -INF, -2. * r],
                        vec![0., 24., r],
                        integer,
                        vec![],
                        vec![
                            (0, v, 2.),
                            (0, b, -16.),
                            (1, w, 3.),
                            (1, b, 24.),
                            (2, v, 1.),
                            (2, w, -1.),
                        ],
                    );
                    let exact = 1. + (a * r).min(d * (2. * r).min(8.)).min(0.);
                    let z = gate_bound::bound(&p, None).unwrap();
                    assert!(z <= exact && exact - z < 1e-10);
                    assert_eq!(gate_bound::bound(&p, Some(Instant::now())), None);
                    let mut relaxed = p.clone();
                    relaxed.is_int[b] = false;
                    assert_eq!(gate_bound::bound(&relaxed, None), None);
                }
            }
        }
    }
}

#[test]
fn implication_packing_rolls_back_conflicts_and_cycles() {
    // The most profitable item requires two incompatible resources.
    // Rejecting it must undo both the closure and its capacity debits.
    for shift in 0..6 {
        let id = |j: usize| (j + shift) % 6;
        let mut c = vec![0.; 6];
        for (j, z) in [-10., -4., 0., 0., 1., -2.].into_iter().enumerate() {
            c[id(j)] = z;
        }
        let mut entries = vec![
            (0, id(2), 2.),
            (0, id(3), 2.),
            (1, id(0), 1.),
            (1, id(1), 1.),
        ];
        for (i, (u, v)) in [(0, 2), (0, 3), (1, 4), (4, 2), (2, 4), (5, 3)]
            .into_iter()
            .enumerate()
        {
            entries.extend([(i + 2, id(u), 1.), (i + 2, id(v), -1.)]);
        }
        let p = LinearProgram::from_triplets(
            6,
            8,
            0.,
            c,
            vec![0.; 6],
            vec![1.; 6],
            vec![-INF; 8],
            vec![2., 1., 0., 0., 0., 0., 0., 0.],
            vec![true; 6],
            vec![],
            entries,
        );
        let x = prerequisites::construct(&p, None).unwrap();
        assert_eq!(eval_primal(&p, &x), (0., -3.));
        assert_eq!(prerequisites::construct(&p, None), Some(x));
        assert_eq!(prerequisites::construct(&p, Some(Instant::now())), None);
    }
}

#[test]
fn closure_fuel_exhaustion_never_returns_a_partial_bundle() {
    // All starts eventually collide with the last implication. Repeated
    // walks of the suffix consume the linear work quota before the end.
    let n = 128;
    let mut entries = vec![(0, n - 1, 1.)];
    for i in 1..n {
        entries.extend([(i, i - 1, 1.), (i, i, -1.)]);
    }
    let p = LinearProgram::from_triplets(
        n,
        n,
        0.,
        vec![-1.; n],
        vec![0.; n],
        vec![1.; n],
        vec![-INF; n],
        vec![0.; n],
        vec![true; n],
        vec![],
        entries,
    );
    let plan = work::Plan::new(&p);
    assert!(plan.closure_edges < n * n / 2);
    assert_eq!(prerequisites::construct(&p, None), Some(vec![0.; n]));
    assert_eq!(plan, work::Plan::new(&p));
}

#[test]
fn dual_checkpoints_survive_deterioration_and_basis_failure() {
    // min 1 + x, x >= 3. A multiplier of one proves four.
    let p = LinearProgram::from_triplets(
        1,
        1,
        1.,
        vec![1.],
        vec![0.],
        vec![10.],
        vec![3.],
        vec![INF],
        vec![false],
        vec![],
        vec![(0, 0, 1.)],
    );
    let mut record = lp::DualRecord::new(&p, &p.lx, &p.ux);
    record.observe(&[2.], Some(&[2.]));
    record.observe(&[0.], None);
    record.observe(&[f64::NAN], None);
    record.observe(&[1., 2.], None);
    record.observe(&[1.], Some(&[0.]));
    let best = record.retain(1.);
    assert!((4. - 1e-12..=4.).contains(&best));
    assert_eq!(record.retain(4.), 4.);
    let stopped = super::super::simplex::interrupted(record, 257).unwrap();
    assert_eq!(stopped.sol.status, LpStatus::IterationLimit);
    assert_eq!(stopped.sol.iterations, 257);
    assert_eq!(stopped.sol.safe_dual_bound, best);
    assert_eq!(p.safe_dual_bound_raw(&stopped.sol.y, &p.lx, &p.ux), best);
    assert!(stopped.basis.is_none() && stopped.farkas_y.is_none() && stopped.gmi_cuts.is_empty());
    assert!(!stopped.sol.primal_res.is_finite());
    let fresh = lp::DualRecord::new(&p, &p.lx, &p.ux);
    assert!(fresh.interrupted(0).is_none());
    // Even a perfect checkpoint cannot transfer across a different box.
    let mut child = lp::DualRecord::new(&p, &[7.], &p.ux);
    child.observe(&[0.], None);
    assert!(child.retain(0.) > 7.99);
    assert!(best <= 4.);
    let w = p.solve_rpdhg(None, None, Some((&[3.], &[1.])), 1e-7, 0, None);
    assert_eq!(w.safe_dual_bound, best);
}

#[test]
fn unbounded_columns_reject_wrong_sign_checkpoints() {
    let p = LinearProgram::from_triplets(
        1,
        1,
        -2.,
        vec![2.],
        vec![0.],
        vec![INF],
        vec![2.],
        vec![INF],
        vec![false],
        vec![],
        vec![(0, 0, 1.)],
    );
    let mut h = lp::DualRecord::new(&p, &p.lx, &p.ux);
    h.observe(&[3.], None);
    assert_eq!(h.retain(-INF), -INF);
    h.observe(&[1.5], None);
    h.observe(&[3.], None);
    assert!((0.99..=1.).contains(&h.retain(-INF)));
}

#[test]
fn conditional_price_never_exceeds_the_unrestricted_optimum() {
    // t >= x >= 3. Deliberately give the probe infeasible estimates
    // both below and above the exact optimum, including a nonzero offset.
    let n = 128;
    let mut c = vec![0.; n];
    c[0] = 2.;
    let mut l = vec![0.; n];
    l[1] = 3.;
    let mut u = vec![1.; n];
    u[0] = INF;
    u[1] = INF;
    let mut discrete = vec![true; n];
    discrete[0] = false;
    discrete[1] = false;
    let p = LinearProgram::from_triplets(
        n,
        1,
        -1.,
        c,
        l,
        u,
        vec![0.],
        vec![INF],
        discrete,
        vec![],
        vec![(0, 0, 1.), (0, 1, -1.)],
    );
    let mut iters = 0;
    for guide in [2., 5., 10., 40.] {
        let b = gate_bound::sublevel(&p, guide, None, &mut iters).unwrap();
        assert!(b <= 5. && b <= guide && b.is_finite());
    }
    assert!(iters > 0);
    assert_eq!(
        gate_bound::sublevel(&p, 8., Some(Instant::now()), &mut iters),
        None
    );
    assert_eq!(&p.ux[..2], &[INF, INF]);
}

#[test]
fn recourse_exchanges_repair_an_equality_without_changing_the_bound() {
    let p = LinearProgram::from_triplets(
        3,
        2,
        0.,
        vec![10., 1., 0.],
        vec![0.; 3],
        vec![INF, 4., 1.],
        vec![6., -INF],
        vec![6., 0.],
        vec![false, false, true],
        vec![],
        vec![(0, 0, 1.), (0, 1, 1.), (1, 1, 1.), (1, 2, -4.)],
    );
    let x = [6., 0., 1.];
    assert!(exchange::has_recourse(&p));
    let (plan, z) = exchange::continuous(&p, &x, 60., None).unwrap();
    assert!((24. ..60.).contains(&z));
    assert_eq!(eval_primal(&p, &plan), (0., z));
    assert!(exchange::continuous(&p, &x, 60., Some(Instant::now())).is_none());
}

#[test]
fn interrupted_simplex_never_publishes_a_phase_one_basis() {
    let p = LinearProgram::from_triplets(
        1,
        1,
        0.,
        vec![2.],
        vec![0.],
        vec![10.],
        vec![3.],
        vec![INF],
        vec![false],
        vec![],
        vec![(0, 0, 1.)],
    );
    for r in [
        solve_dual_simplex(&p, None, None, None, 0, true, None),
        solve_sparse_dual_simplex(&p, None, None, None, 0, true, None),
        solve_sparse_primal_simplex(&p, None, None, None, 0, true, None),
        solve_sparse_primal_simplex(&p, None, None, None, 100, true, Some(Instant::now())),
    ] {
        let r = r.unwrap();
        assert!(matches!(
            r.sol.status,
            LpStatus::IterationLimit | LpStatus::TimeLimit
        ));
        assert!(r.basis.is_none() && r.farkas_y.is_none() && r.gmi_cuts.is_empty());
        assert!(!r.sol.primal_res.is_finite());
        assert!(r.sol.safe_dual_bound <= 6.);
    }
}

#[test]
fn open_endpoint_checkpoint_keeps_the_repriced_witness() {
    let p = LinearProgram::from_triplets(
        1,
        1,
        0.,
        vec![2.],
        vec![0.],
        vec![INF],
        vec![3.],
        vec![INF],
        vec![false],
        vec![],
        vec![(0, 0, 1.)],
    );
    let mut h = lp::DualRecord::new(&p, &p.lx, &p.ux);
    h.observe(&[2.], None);
    h.observe(&[0.], None);
    let stopped = h.interrupted(64).unwrap();
    assert!((5.999999..=6.).contains(&stopped.safe_dual_bound));
    assert_eq!(
        stopped.safe_dual_bound,
        p.safe_dual_bound_raw(&stopped.y, &p.lx, &p.ux)
    );
}

#[test]
fn projected_fees_bound_every_interrupted_frontier() {
    // Two private integer recipes, an activation charge, and a shared lower
    // demand. Exhaust the ORIGINAL variables independently of the projection.
    for seed in 0..24 {
        let (a, b) = ((seed % 4 + 1) as f64, (seed % 5 + 1) as f64);
        let (f, g) = ((seed % 7 + 1) as f64, (seed % 3 + 1) as f64);
        let demand = 1. + f64::from(seed) % (2. * a + 2. * b);
        let build = |second_gate| {
            LinearProgram::from_triplets(
                6,
                5,
                0.5,
                vec![0., 0., f, g, 0., 0.],
                vec![0.; 6],
                vec![2., 2., 1., 1., INF, INF],
                vec![0., 0., -INF, -INF, demand],
                vec![0., 0., 0., 0., INF],
                vec![true, true, true, true, false, false],
                vec![],
                vec![
                    (0, 0, -a),
                    (0, 4, 1.),
                    (1, 1, -b),
                    (1, 5, 1.),
                    (2, 4, 1.),
                    (2, 2, -2. * a),
                    (3, 5, 1.),
                    (3, second_gate, -2. * b),
                    (4, 4, 1.),
                    (4, 5, 1.),
                ],
            )
        };
        let lp = build(3);
        let mut opt = INF;
        for i in 0..=2 {
            for j in 0..=2 {
                for mask in 0..4 {
                    let x = [
                        i as f64,
                        j as f64,
                        (mask & 1) as f64,
                        (mask >> 1) as f64,
                        a * i as f64,
                        b * j as f64,
                    ];
                    let (v, z) = eval_primal(&lp, &x);
                    if v == 0. {
                        opt = opt.min(z);
                    }
                }
            }
        }
        let mut floor = f64::NEG_INFINITY;
        for cap in [0, 1, 2, 3, 5, 7, 50] {
            let r = batches::solve(&lp, None, cap).unwrap();
            assert!(r.nodes <= cap && r.dual_bound >= floor && r.dual_bound <= opt);
            floor = r.dual_bound;
            if r.status != Status::Unknown {
                assert_eq!(eval_primal(&lp, &r.x), (0., r.primal_obj));
                assert!(r.primal_obj >= opt);
            }
            if cap == 50 {
                assert_eq!(r.status, Status::Optimal);
                assert_eq!(r.primal_obj, opt);
            }
        }
        // A second gate cannot reuse an already charged bit.
        let invalid = build(2);
        assert!(batches::solve(&invalid, None, 50).is_none());
    }
}

#[test]
fn site_prices_survive_permuted_clients_and_extra_rows() {
    // Four sites, three clients, shared radius. Compare with every
    // selection and assignment, including a non-nearest assignment.
    for seed in 0..16 {
        let mut rows: Vec<_> = (0..4).map(|j| (0, j, 1.)).collect();
        let mut c = vec![0.; 17];
        c[16] = 0.5;
        let mut lo = vec![-INF; 28];
        lo[..4].copy_from_slice(&[2., 1., 1., 1.]);
        let mut hi = vec![0.; 28];
        hi[..4].copy_from_slice(&lo[..4]);
        for k in 0..12 {
            let j = k + 4;
            let site = (k + seed + k / 4) % 4;
            let cost = ((j * 7 + seed * 3 + j * seed) % 13 + 1) as f64 / 3.;
            c[j] = cost;
            rows.extend([
                (1 + k / 4, j, 1.),
                (4 + k, j, 1.),
                (4 + k, site, -1.),
                (16 + k, j, cost),
                (16 + k, 16, -1.),
            ]);
        }
        let mut upper = vec![1.; 17];
        upper[16] = INF;
        let mut int = vec![true; 17];
        int[16] = false;
        let lp = LinearProgram::from_triplets(
            17,
            28,
            0.,
            c,
            vec![0.; 17],
            upper,
            lo,
            hi,
            int,
            vec![],
            rows,
        );
        let r = service::location::propose(&lp, None).unwrap();
        let (v, z) = eval_primal(&lp, &r.point.unwrap());
        assert_eq!(v, 0.);
        let mut opt = INF;
        for sites in [3, 5, 6, 9, 10, 12] {
            for choices in 0..64 {
                let mut x = [0f64; 17];
                for (j, val) in x[..4].iter_mut().enumerate() {
                    *val = ((sites >> j) & 1) as f64;
                }
                for i in 0..3 {
                    let j = 4 + 4 * i + ((choices >> (2 * i)) & 3);
                    x[j] = 1.;
                    x[16] = x[16].max(lp.c[j]);
                }
                let (viol, obj) = eval_primal(&lp, &x);
                if viol == 0. {
                    opt = opt.min(obj);
                }
            }
        }
        assert!(r.bound > 0. && r.bound <= opt && opt <= z);
        let mut invalid = lp;
        invalid.uc[4] = 1.;
        assert!(service::location::propose(&invalid, None).is_none());
    }
}
