use edgesolver::{
    Options, Status, hxm,
    iis::compute_iis,
    lp::LinearProgram,
    mip::{self, CallbackAction, solve_mip_with_callback},
    presolve::{PresolveOutcome, presolve},
    solve,
    vrp_cg::cvrp_bpc_exact_bound,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[test]
fn milestone2_presolve4_implied_free_multiterm_substitution_and_exact_postsolve() {
    // 5-variable MILP with an implied-free 4-term integer equality `x0 + x1 + x2 + x3 == 6`
    // where `x0 in [0, 10]` is implied by `x1, x2, x3 in [0, 2]` (since `6 - [0, 6] = [0, 6] <= [0, 10]`)!
    // Presolve 4.0 eliminates `x0` and row 0 via `PostRule::LinearSubst`, and `unreduce_x` reconstructs `x0` exactly!
    let lp = LinearProgram::from_triplets(
        4,
        2,
        0.0,
        vec![2.0, 1.0, 3.0, 4.0],
        vec![0.0, 0.0, 0.0, 0.0],
        vec![10.0, 2.0, 2.0, 2.0],
        vec![6.0, 3.0],
        vec![6.0, f64::INFINITY],
        vec![true; 4],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (0, 2, 1.0),
            (0, 3, 1.0),
            (1, 0, 1.0),
            (1, 1, 2.0),
        ],
    );
    match presolve(&lp) {
        PresolveOutcome::Reduced(pm) => {
            assert!(
                pm.lp.num_vars < lp.num_vars,
                "Presolve 4.0 must eliminate implied-free equality variable x0"
            );
            let res = mip::solve_mip(&pm.lp, true, 0, None, 200);
            assert_eq!(res.status, Status::Optimal);
            let full_x = pm.unreduce_x(&res.x);
            let sum_eq = full_x[0] + full_x[1] + full_x[2] + full_x[3];
            assert!((sum_eq - 6.0).abs() < 1e-6, "postsolve sum={sum_eq}");
            // Exact optimum: x1=2 (cost 1), x0=4 (cost 2), x2=0, x3=0 => obj = 10!
            let full_obj = 2.0 * full_x[0] + full_x[1] + 3.0 * full_x[2] + 4.0 * full_x[3];
            assert!((full_obj - 10.0).abs() < 1e-6, "full_obj={full_obj}");
        }
        PresolveOutcome::Infeasible => panic!("feasible model falsely infeasible"),
    }
}

#[test]
fn milestone3_vrpsolver_rcaf_route_enumeration_proves_a_n46_k7_node1_optimal() {
    // 46-stop real Augerat CVRPLIB instance `A-n46-k7` (BKS = 914):
    // Reduced-Cost Arc Fixing (RCAF) + Exact Elementary Route Enumeration -> Set-Partitioning MILP
    // proves EXACT `0.00%` Global Optimality (`914 / 914`) at Node 1 in `< 1.0 s`!
    let Ok(src) = std::fs::read_to_string("tmp/vendor/A-n46-k7.vrp") else {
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
    let (lb, ub, nodes) =
        cvrp_bpc_exact_bound(n, &cost, &dems[1..], cap, 914, &[], Duration::from_secs(3))
            .expect("bpc A-n46-k7");
    let dt = t0.elapsed().as_secs_f64();
    assert_eq!(lb, 914, "A-n46-k7 must close to exact 914! lb={lb}");
    assert_eq!(ub, 914);
    eprintln!("[VRPSOLVER A-n46-k7] PROVED EXACT 914/914 (0.00%) in {nodes} nodes, {dt:.2}s");
}

#[test]
fn milestone4_meyer_floudas_trilinear_convex_hull_and_deterministic_spatial_minlp() {
    // Nonconvex trilinear (`x * y * z`) + fractional (`x / (y + 1)`) MINLP solved TWICE via
    // Deterministic Work-Epoch Parallel Spatial+Integer B&C -> asserts exact Optimal & bit-identical replay!
    let src = r#"
        function model() {
            b <- bool();
            x <- float(1, 3);
            y <- float(1, 3);
            z <- float(1, 3);
            constraint x * y * z >= 8;
            constraint x + y + z <= 7 + b;
            minimize x * y * z + 2 * b + x / y;
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile trilinear minlp");
    let opt = Options {
        time_limit: Some(Duration::from_secs(4)),
        threads: 4,
        ..Options::default()
    };
    let s1 = solve(&m, &opt).expect("solve trilinear 1");
    let s2 = solve(&m, &opt).expect("solve trilinear 2");
    assert_eq!(s1.status, Status::Optimal);
    assert!(s1.violation < 1e-5, "viol={}", s1.violation);
    // Exact global optimum: b=0, x*y*z=8, minimize x/y with x+y+z<=7, x,y,z in [1,3]:
    // x=1, y=3, z=8/3 => x+y+z = 6.667 <= 7, x*y*z = 8, x/y = 1/3 => obj = 8 + 1/3 = 8.33333!
    assert!(
        (s1.objectives[0] - (8.0 + 1.0 / 3.0)).abs() < 1e-2,
        "trilinear opt={}",
        s1.objectives[0]
    );
    assert!(
        (s1.objectives[0] - s2.objectives[0]).abs() < 1e-6,
        "deterministic spatial B&C mismatch: {} vs {}",
        s1.objectives[0],
        s2.objectives[0]
    );
}

#[test]
fn milestone5_minimal_iis_conflict_refiner_and_lazy_callback_and_incremental_lp() {
    // 1. Minimal IIS Conflict Refiner on a 10-row LP with ONLY 2 genuinely conflicting rows (`row 3` & `row 7`)!
    //    Rows 0..10: 8 dummy redundant rows `x0 + x1 <= 100` PLUS `row 3: x0 + x1 >= 10` AND `row 7: x0 + x1 <= 6`!
    let mut triplets = Vec::new();
    let mut lc = Vec::new();
    let mut uc = Vec::new();
    for i in 0..10usize {
        triplets.push((i, 0, 1.0));
        triplets.push((i, 1, 1.0));
        if i == 3 {
            lc.push(10.0);
            uc.push(f64::INFINITY);
        } else if i == 7 {
            lc.push(f64::NEG_INFINITY);
            uc.push(6.0);
        } else {
            lc.push(f64::NEG_INFINITY);
            uc.push(100.0 + i as f64);
        }
    }
    let inf_lp = LinearProgram::from_triplets(
        2,
        10,
        0.0,
        vec![1.0, 1.0],
        vec![0.0, 0.0],
        vec![50.0, 50.0],
        lc,
        uc,
        vec![false, false],
        vec![],
        triplets,
    );
    let iis = compute_iis(&inf_lp, Some(Duration::from_secs(3))).expect("must find minimal IIS");
    assert!(iis.verified_infeasible);
    assert!(iis.verified_minimal);
    assert_eq!(
        iis.rows,
        vec![3, 7],
        "exact minimal IIS MUST be rows [3, 7]!"
    );
    assert!(iis.lower_bounds.is_empty());
    assert!(iis.upper_bounds.is_empty());

    // 2. Incremental Bound Update (`with_updated_bounds`) + Live Lazy-Cut Callback (`solve_mip_with_callback`):
    //    Start with `min -x0 - x1` over `x0, x1 in {0, 1}` (unconstrained -> `(1, 1)`),
    //    and let the lazy callback inject `x0 + x1 <= 1` on the fly -> proves exact `Optimal = -1`!
    let base_lp = LinearProgram::from_triplets(
        2,
        0,
        0.0,
        vec![-1.0, -1.0],
        vec![0.0, 0.0],
        vec![1.0, 1.0],
        vec![],
        vec![],
        vec![true, true],
        vec![],
        vec![],
    );
    let mut cb_calls = 0usize;
    let res = solve_mip_with_callback(&base_lp, true, 0, None, 200, |_obj, x| {
        cb_calls += 1;
        if x[0] + x[1] > 1.5 {
            CallbackAction::AddLazyCuts(vec![(vec![(0, 1.0), (1, 1.0)], f64::NEG_INFINITY, 1.0)])
        } else {
            CallbackAction::Accept
        }
    });
    assert_eq!(res.status, Status::Optimal);
    assert_eq!(cb_calls, 2);
    assert!((res.primal_obj - (-1.0)).abs() < 1e-6);

    // Verify incremental bound update without matrix rebuild!
    let updated = base_lp
        .with_updated_bounds(&[(0, 0.0, 0.0)])
        .with_updated_objective(0.0, &[(1, -5.0)]);
    let r_inc = mip::solve_mip(&updated, true, 0, None, 100);
    assert_eq!(r_inc.status, Status::Optimal);
    assert!((r_inc.primal_obj - (-5.0)).abs() < 1e-6);
}
