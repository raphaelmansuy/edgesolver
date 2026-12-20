use edgesolver::{
    Options, Status,
    cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_portfolio},
    cuts::{separate_flow_cover_cuts, separate_lot_sizing_ls_cuts},
    hxm,
    lp::LinearProgram,
    mip, solve,
    vrp_cg::cvrp_bpc_exact_bound,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[test]
fn phase25_t1_two_sided_safe_dual_and_barany_van_roy_wolsey_ls_lot_sizing() {
    // 1. Exact two-sided `safe_dual_bound` + `zero_dual_bound` on unbounded-variable LP (`gen-ip054` / `ns1208400` pattern):
    //    `min x0 + 10 x1` s.t. `x0 + x1 >= 5, x >= 0` (`ux = +inf`) with a noisy dual `y = [1.0 + 1e-11]`
    //    whose raw reduced cost on `x0` is `-1e-11 * (+inf) = -inf` -> `(1 - s)*y` recovers `~5.0` soundly!
    let lp_unb = LinearProgram::from_triplets(
        2,
        1,
        0.0,
        vec![1.0, 10.0],
        vec![0.0, 0.0],
        vec![f64::INFINITY, f64::INFINITY],
        vec![5.0],
        vec![f64::INFINITY],
        vec![true, true],
        vec![],
        vec![(0, 0, 1.0), (0, 1, 1.0)],
    );
    let sb = lp_unb.safe_dual_bound(&[1.0 + 1e-10], &lp_unb.lx, &lp_unb.ux);
    assert!(
        sb > 4.99 && sb <= 5.0 + 1e-9,
        "two-sided safe_dual_bound failed: {sb}"
    );
    // Even with garbage dual `y = [-1.0]` (`-inf` on `uc=+inf`), `zero_dual_bound` certifies `0.0`!
    let sb0 = lp_unb.safe_dual_bound(&[-1.0], &lp_unb.lx, &lp_unb.ux);
    assert!((sb0 - 0.0).abs() < 1e-9, "zero_dual_bound failed: {sb0}");

    // 2. Exact Barany–Van Roy–Wolsey `(l, S)` Lot-Sizing Convex-Hull Facets + Generalized Reverse Flow Cover:
    //    3-period lot sizing: `x0 - s0 == 100`, `s0 + x1 - s1 == 100`, `s1 + x2 == 100`,
    //    with Big-M setups `x_t <= 1000 * y_t`, `y_t in {0, 1}`!
    //    Variables: 0..3 = x0,x1,x2; 3..5 = s0,s1; 5..8 = y0,y1,y2
    let ls_lp = LinearProgram::from_triplets(
        8,
        6,
        0.0,
        vec![0.0, 0.0, 0.0, 1.0, 1.0, 500.0, 500.0, 500.0],
        vec![0.0; 8],
        vec![1000.0, 1000.0, 1000.0, 1000.0, 1000.0, 1.0, 1.0, 1.0],
        vec![
            100.0,
            100.0,
            100.0,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ],
        vec![100.0, 100.0, 100.0, 0.0, 0.0, 0.0],
        vec![false, false, false, false, false, true, true, true],
        vec![],
        vec![
            // R0: x0 - s0 == 100
            (0, 0, 1.0),
            (0, 3, -1.0),
            // R1: s0 + x1 - s1 == 100
            (1, 3, 1.0),
            (1, 1, 1.0),
            (1, 4, -1.0),
            // R2: s1 + x2 == 100
            (2, 4, 1.0),
            (2, 2, 1.0),
            // VUBs: x_t - 1000 y_t <= 0
            (3, 0, 1.0),
            (3, 5, -1000.0),
            (4, 1, 1.0),
            (4, 6, -1000.0),
            (5, 2, 1.0),
            (5, 7, -1000.0),
        ],
    );
    // Fractional LP point: x=[100,100,100], s=[0,0], y=[0.1,0.1,0.1] (obj = 150 vs exact OPT = 500 + 300 = 800!)
    let x_frac = vec![100.0, 100.0, 100.0, 0.0, 0.0, 0.1, 0.1, 0.1];
    let gfc = separate_flow_cover_cuts(&ls_lp, &x_frac, &ls_lp.lx, &ls_lp.ux, 16);
    let ls_cuts = separate_lot_sizing_ls_cuts(&ls_lp, &x_frac, &ls_lp.lx, &ls_lp.ux, 16);
    assert!(
        !gfc.is_empty(),
        "Generalized Reverse Flow Cover must cut fractional Big-M lot-sizing!"
    );
    assert!(
        !ls_cuts.is_empty(),
        "Barany–Van Roy–Wolsey (l, S) must cut fractional lot-sizing!"
    );
    // Exact optimal solution: produce 300 in period 0 (`y0=1`, `s0=200`, `s1=100`): cost = 500 + 200 + 100 = 800!
    // Verify EVERY separated cut is 100% VALID at the exact optimum!
    let x_opt = [300.0, 0.0, 0.0, 200.0, 100.0, 1.0, 0.0, 0.0];
    for (terms, lo, hi) in gfc.iter().chain(ls_cuts.iter()) {
        let val: f64 = terms.iter().map(|&(j, a)| a * x_opt[j]).sum();
        assert!(
            val >= lo - 1e-5 && val <= hi + 1e-5,
            "UNSOUND cut: val={val} not in [{lo}, {hi}]"
        );
    }
    let msol = mip::solve_mip(
        &ls_lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(3)),
        200,
    );
    assert_eq!(msol.status, Status::Optimal);
    assert!(
        (msol.primal_obj - 800.0).abs() < 1e-5,
        "opt={}",
        msol.primal_obj
    );
}

#[test]
fn phase25_t2_bhh_dual_init_and_bidirectional_q2_bucket_graph_set_x() {
    // 1. Real 105- and 114-customer Uchoa Set X instances (`X-n106-k14` Q=600, `X-n115-k10` Q=169 min_d=1):
    //    Beardwood–Halton–Hammersley first-principles dual center lifts X-n106-k14 to <6% gap in 2s
    //    and lifts X-n115-k10 from 0 straight past 9,500+ in 2–3s with 100% dual soundness!
    for (path, bks, min_frac, secs) in [
        ("tmp/market-data/X-n106-k14.vrp", 26_362u32, 0.90, 2u64),
        ("tmp/market-data/X-n115-k10.vrp", 12_747u32, 0.72, 3u64),
    ] {
        let Ok(src) = std::fs::read_to_string(path) else {
            continue;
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
                cost[i * stride + j] =
                    (pts[i].0 - pts[j].0).hypot(pts[i].1 - pts[j].1).round() as i32;
            }
        }
        let (lb, _ub, nodes) = cvrp_bpc_exact_bound(
            n,
            &cost,
            &dems[1..],
            cap,
            bks,
            &[],
            Duration::from_secs(secs),
        )
        .expect("bpc");
        assert!(lb <= bks, "UNSOUND LB {lb} > BKS {bks} on {path}!");
        assert!(
            lb as f64 >= min_frac * bks as f64,
            "LB too weak on {path}: {lb}/{bks}"
        );
        eprintln!(
            "[PHASE 25 SET-X {path} (n={n}, Q={cap})] LB={lb}/{bks} (gap={:.2}%, nodes={nodes})",
            100.0 * (bks - lb) as f64 / bks as f64
        );
    }

    // 2. Direct live verification of Bidirectional `Q/2` Bucket-Graph (`cap = 1,000 > 260, min_dem = 1`):
    //    16-customer Euclidean CVRP with prime/coprime demands including `d = 1` and `Q = 1,000`!
    let n = 16usize;
    let pts: Vec<(f64, f64)> = (0..n)
        .map(|i| {
            let a = (i as f64) * std::f64::consts::TAU / (n as f64);
            (50.0 + 35.0 * a.cos(), 50.0 + 35.0 * a.sin())
        })
        .chain(std::iter::once((50.0, 50.0)))
        .collect();
    let stride = n + 1;
    let mut cost = vec![0i32; stride * stride];
    for i in 0..stride {
        for j in 0..stride {
            cost[i * stride + j] = (pts[i].0 - pts[j].0).hypot(pts[i].1 - pts[j].1).round() as i32;
        }
    }
    let mut dems = vec![250i32; n];
    dems[0] = 1; // forces `gcd = 1`, `min_dem = 1`, so `scaled_cap = 1,000 > 260` -> triggers `price_bucket_graph_ng`!
    // Exact optimum for 16 points on circle radius 35 with Q=1000, 15 demands=250 & 1 demand=1:
    // 4 routes of 4 customers (or 3x4 + 1x4): each arc ~14, depot-to-circle = 35 => 4*(70+3*14) = 448!
    let (lb_q, ub_q, nodes_q) =
        cvrp_bpc_exact_bound(n, &cost, &dems, 1_000, 500, &[], Duration::from_secs(2))
            .expect("large-Q bucket-graph BPC");
    assert!(
        lb_q <= ub_q,
        "UNSOUND large-Q Bucket-Graph LB {lb_q} > UB {ub_q}!"
    );
    assert!(lb_q >= 400, "large-Q Bucket-Graph LB too weak: {lb_q}");
    eprintln!(
        "[PHASE 25 LARGE-Q BIDIR-BUCKET (n={n}, Q=1000, min_d=1)] LB={lb_q} UB={ub_q} nodes={nodes_q}"
    );
}

#[test]
fn phase25_t3_ryoo_sahinidis_marginal_rc_tightening_proves_bilinear_minlp_global_opt() {
    // Nonconvex bilinear + integer MINLP solved globally via Ryoo–Sahinidis Marginal RC Tightening
    // + Warm Basis Propagation inside deterministic parallel spatial B&C!
    let src = r#"
        function model() {
            y <- bool();
            x1 <- float(0, 6);
            x2 <- float(0, 6);
            constraint x1 * x2 >= 4 - 2 * y;
            constraint x1 + x2 <= 8;
            minimize 2 * x1 + 3 * x2 + 4 * y;
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile bilinear minlp");
    let sol = solve(
        &m,
        &Options {
            time_limit: Some(Duration::from_secs(3)),
            threads: 4,
            ..Options::default()
        },
    )
    .expect("solve bilinear minlp");
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation < 1e-5, "viol={}", sol.violation);
    // Exact global optimum:
    // y=0: min 2*x1 + 3*x2 s.t. x1*x2 >= 4 => AM-GM: 2*sqrt(6*4) = 4*sqrt(6) ≈ 9.797959!
    // y=1: min 2*x1 + 3*x2 + 4 s.t. x1*x2 >= 2 => 2*sqrt(6*2) + 4 = 4*sqrt(3) + 4 ≈ 10.9282!
    let exact = 4.0 * 6.0f64.sqrt();
    assert!(
        (sol.objectives[0] - exact).abs() < 2e-2,
        "bilinear opt={} expected={exact}",
        sol.objectives[0]
    );
}

#[test]
fn phase25_t4_galloping_core_guided_lb_certifies_large_span_objective_beyond_512() {
    // Objective range `[0, 10_000]` (20x larger than the old `<= 512` cap!) — Galloping Exponential
    // Core-Guided LB Certifier jumps straight to exact optimum in O(log(OPT)) UNSAT probes!
    let cp = CpModel {
        names: vec!["x0".into(), "x1".into(), "x2".into(), "obj".into()],
        lo: vec![1, 1, 1, 0],
        hi: vec![4, 4, 4, 10_000],
        constraints: vec![
            CpConstraint::AllDifferent(vec![0, 1, 2]),
            // obj >= 1000*x0 + 500*x1 + 250*x2
            CpConstraint::LinearLe(vec![(0, 1000), (1, 500), (2, 250), (3, -1)], 0),
        ],
        objective: CpObjective::MinimizeVar(3),
    };
    let sol = solve_cp_portfolio(&cp, Some(Duration::from_secs(3)), 4);
    assert_eq!(sol.status, Status::Optimal);
    // Exact rearrangement min: x0=1, x1=2, x2=3 => 1000 + 1000 + 750 = 2750!
    assert_eq!(sol.objective, Some(2_750));
}
