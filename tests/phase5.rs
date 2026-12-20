use edgesolver::{
    Status, hxm,
    lp::LinearProgram,
    mip::{eval_primal, solve_mip},
    solve,
};
use std::{collections::BTreeMap, time::Duration};

#[test]
fn sparse_industrial_badly_scaled_bigm_milp_proves_optimal() {
    // Badly scaled Big-M facility location MILP spanning 1e-4 to 1e+6 with 4 facilities & 6 customers.
    let f_cnt = 4usize;
    let c_cnt = 6usize;
    let n = f_cnt + f_cnt * c_cnt;
    let fixed = [300.0, 260.0, 350.0, 220.0];
    let caps = [60.0, 70.0, 80.0, 50.0];
    let dem = [15.0, 20.0, 18.0, 12.0, 22.0, 16.0];
    let mut c = vec![0.0; n];
    let mut lx = vec![0.0; n];
    let mut ux = vec![1.0; n];
    let mut is_int = vec![false; n];
    for i in 0..f_cnt {
        c[i] = fixed[i];
        is_int[i] = true;
    }
    for i in 0..f_cnt {
        for (j, &dj) in dem.iter().enumerate() {
            let idx = f_cnt + i * c_cnt + j;
            c[idx] = 5.0 + ((i * 7 + j * 13) % 19) as f64;
            ux[idx] = dj;
        }
    }
    let mut triplets = Vec::new();
    let mut lc = Vec::new();
    let mut uc = Vec::new();
    // Demand rows scaled by 1e-4 (badly scaled!).
    for (j, &dj) in dem.iter().enumerate() {
        let r = lc.len();
        for i in 0..f_cnt {
            triplets.push((r, f_cnt + i * c_cnt + j, 1e-4));
        }
        lc.push(dj * 1e-4);
        uc.push(f64::INFINITY);
    }
    // Capacity rows + sloppy Big-M = 1e6 linking rows!
    for (i, &cap_i) in caps.iter().enumerate() {
        let r = lc.len();
        for j in 0..c_cnt {
            triplets.push((r, f_cnt + i * c_cnt + j, 1.0));
        }
        triplets.push((r, i, -cap_i));
        lc.push(f64::NEG_INFINITY);
        uc.push(0.0);

        for j in 0..c_cnt {
            let r2 = lc.len();
            triplets.push((r2, f_cnt + i * c_cnt + j, 1.0));
            triplets.push((r2, i, -1e6));
            lc.push(f64::NEG_INFINITY);
            uc.push(0.0);
        }
    }
    let lp = LinearProgram::from_triplets(
        n,
        lc.len(),
        0.0,
        c,
        lx.clone(),
        ux.clone(),
        lc,
        uc,
        is_int,
        vec![],
        triplets,
    );
    let res = solve_mip(&lp, true, 1, None, 2_000);
    assert_eq!(res.status, Status::Optimal);
    let (viol, obj) = eval_primal(&lp, &res.x);
    assert!(viol <= 1e-6);
    assert!((obj - res.dual_bound).abs() <= 1e-4);
    let _ = (&mut lx, &mut ux);
}

#[test]
fn clique_set_packing_cuts_close_at_root() {
    // 4 disjoint 5-cliques expressed ONLY as pairwise x_u + x_v <= 1!
    let n = 20usize;
    let c: Vec<f64> = (0..n).map(|j| -((10 + (j * 7) % 19) as f64)).collect();
    let mut triplets = Vec::new();
    let mut lc = Vec::new();
    let mut uc = Vec::new();
    for cl in 0..4 {
        for a in 0..5 {
            for b in a + 1..5 {
                let r = lc.len();
                triplets.push((r, cl * 5 + a, 1.0));
                triplets.push((r, cl * 5 + b, 1.0));
                lc.push(f64::NEG_INFINITY);
                uc.push(1.0);
            }
        }
    }
    let lp = LinearProgram::from_triplets(
        n,
        lc.len(),
        0.0,
        c.clone(),
        vec![0.0; n],
        vec![1.0; n],
        lc,
        uc,
        vec![true; n],
        vec![],
        triplets,
    );
    let res = solve_mip(&lp, true, 1, None, 500);
    assert_eq!(res.status, Status::Optimal);
    // Exact optimum is sum of minimum (most negative) cost in each 5-clique!
    let expected: f64 = (0..4)
        .map(|cl| (0..5).map(|t| c[cl * 5 + t]).fold(f64::INFINITY, f64::min))
        .sum();
    assert!((res.primal_obj - expected).abs() < 1e-6);
    assert_eq!(res.nodes, 1, "clique cuts should close at root node!");
}

#[test]
fn native_pdptw_solves_zero_lateness_with_pairing_and_precedence() {
    let src = r#"
function input() {
    nbCustomers = 6;
    nbTrucks = 3;
    truckCapacity = 30;
    maxHorizon = 300;
    // 3 requests: (0->1), (2->3), (4->5)
    xs[0] = 10; ys[0] = 0;  demands[0] = 15;  earliestStart[0] = 0;  latestEnd[0] = 100; serviceTime[0] = 5; pickUpIndex[0] = -1; deliveryIndex[0] = 1;
    xs[1] = 20; ys[1] = 0;  demands[1] = -15; earliestStart[1] = 10; latestEnd[1] = 150; serviceTime[1] = 5; pickUpIndex[1] = 0;  deliveryIndex[1] = -1;
    xs[2] = 0;  ys[2] = 10; demands[2] = 20;  earliestStart[2] = 0;  latestEnd[2] = 120; serviceTime[2] = 5; pickUpIndex[2] = -1; deliveryIndex[2] = 3;
    xs[3] = 0;  ys[3] = 20; demands[3] = -20; earliestStart[3] = 15; latestEnd[3] = 180; serviceTime[3] = 5; pickUpIndex[3] = 2;  deliveryIndex[3] = -1;
    xs[4] = 12; ys[4] = 2;  demands[4] = 15;  earliestStart[4] = 5;  latestEnd[4] = 140; serviceTime[4] = 5; pickUpIndex[4] = -1; deliveryIndex[4] = 5;
    xs[5] = 22; ys[5] = 2;  demands[5] = -15; earliestStart[5] = 20; latestEnd[5] = 200; serviceTime[5] = 5; pickUpIndex[5] = 4;  deliveryIndex[5] = -1;
    for [i in 0...6] {
        distDepot[i] = sqrt(xs[i] * xs[i] + ys[i] * ys[i]);
        for [j in 0...6] {
            distMatrix[i][j] = sqrt((xs[i] - xs[j]) * (xs[i] - xs[j]) + (ys[i] - ys[j]) * (ys[i] - ys[j]));
        }
    }
}
function model() {
    for [k in 0...nbTrucks] customersSequences[k] <- list(nbCustomers);
    constraint partition[k in 0...nbTrucks](customersSequences[k]);
    for [i in 0...nbCustomers : pickUpIndex[i] == -1] {
        local j = deliveryIndex[i];
        local pk <- find(customersSequences, i);
        local dk <- find(customersSequences, j);
        constraint pk == dk;
        constraint indexOf(customersSequences[pk], i) <= indexOf(customersSequences[dk], j);
    }
    for [k in 0...nbTrucks] {
        local sequence <- customersSequences[k];
        local c <- count(sequence);
        trucksUsed[k] <- c > 0;
        routeQuantity[k] <- array(0...c, (i, prev) => prev + demands[sequence[i]], 0);
        constraint and(0...c, i => routeQuantity[k][i] <= truckCapacity);
        distRoutes[k] <- sum(1...c, i => distMatrix[sequence[i - 1]][sequence[i]])
            + (trucksUsed[k] ? (distDepot[sequence[0]] + distDepot[sequence[c - 1]]) : 0);
        endTime[k] <- array(0...c, (i, prev) =>
            max(earliestStart[sequence[i]], i == 0 ? distDepot[sequence[0]] : prev + distMatrix[sequence[i - 1]][sequence[i]])
            + serviceTime[sequence[i]], 0);
        homeLateness[k] <- trucksUsed[k] ? max(0, endTime[k][c - 1] + distDepot[sequence[c - 1]] - maxHorizon) : 0;
        lateness[k] <- homeLateness[k] + sum(0...c, i => max(0, endTime[k][i] - latestEnd[sequence[i]]));
    }
    minimize sum[k in 0...nbTrucks](lateness[k]);
    minimize sum[k in 0...nbTrucks](trucksUsed[k]);
    minimize round(100 * sum[k in 0...nbTrucks](distRoutes[k])) / 100;
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_millis(250));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "pdptw-alns");
    assert_eq!(sol.violation, 0.0);
    assert_eq!(sol.objectives[0], 0.0, "zero lateness expected");
    assert_eq!(sol.objectives[1], 1.0, "all 3 pairs fit on 1 truck!");
}

#[test]
fn native_multi_depot_heterogeneous_fleet_vrp_beats_naive() {
    let src = r#"
function input() {
    nbCustomers = 12; nbTrucks = 4;
    dx[0] = 0; dy[0] = 0; dx[1] = 100; dy[1] = 0;
    truckCap[0] = 40; truckFixed[0] = 50;  truckRate[0] = 1.0; truckDepot[0] = 0;
    truckCap[1] = 90; truckFixed[1] = 120; truckRate[1] = 1.5; truckDepot[1] = 0;
    truckCap[2] = 40; truckFixed[2] = 50;  truckRate[2] = 1.0; truckDepot[2] = 1;
    truckCap[3] = 90; truckFixed[3] = 120; truckRate[3] = 1.5; truckDepot[3] = 1;
    for [i in 0...12] {
        local d = i < 6 ? 0 : 1;
        cx[i] = dx[d] + (i % 6) * 3 + 2;
        cy[i] = (i % 3) * 4;
        demands[i] = 10;
    }
    for [d in 0...2] for [i in 0...12]
        distDepot[d][i] = sqrt((cx[i] - dx[d]) * (cx[i] - dx[d]) + (cy[i] - dy[d]) * (cy[i] - dy[d]));
    for [i in 0...12] for [j in 0...12]
        distMatrix[i][j] = sqrt((cx[i] - cx[j]) * (cx[i] - cx[j]) + (cy[i] - cy[j]) * (cy[i] - cy[j]));
}
function model() {
    for [k in 0...nbTrucks] seq[k] <- list(nbCustomers);
    constraint partition[k in 0...nbTrucks](seq[k]);
    for [k in 0...nbTrucks] {
        local s <- seq[k]; local c <- count(s); local d = truckDepot[k];
        used[k] <- c > 0;
        constraint sum(s, i => demands[i]) <= truckCap[k];
        dist[k] <- sum(1...c, i => distMatrix[s[i - 1]][s[i]]) + (used[k] ? (distDepot[d][s[0]] + distDepot[d][s[c - 1]]) : 0);
        cost[k] <- (used[k] ? truckFixed[k] : 0) + truckRate[k] * dist[k];
    }
    minimize sum[k in 0...nbTrucks](cost[k]);
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_millis(250));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "rich-vrp");
    assert_eq!(sol.violation, 0.0);
    assert!(sol.objectives[0] < 400.0, "got {}", sol.objectives[0]);
}

#[test]
fn global_minlp_proves_bilinear_pooling_optimal() {
    let src = r#"
function model() {
    y0 <- bool(); y1 <- bool(); y2 <- bool();
    f0 <- float(0, 200); f1 <- float(0, 200); f2 <- float(0, 200);
    p  <- float(1.0, 3.0);
    x1 <- float(0, 100); x2 <- float(0, 200);
    constraint f0 <= 200 * y0;
    constraint f1 <= 200 * y1;
    constraint f2 <= 200 * y2;
    constraint f0 + f1 == x1 + x2;
    constraint p * (x1 + x2) == 3.0 * f0 + 1.0 * f1;
    constraint p * x1 + 2.0 * f2 <= 2.5 * (x1 + f2);
    constraint p * x2 <= 1.8 * x2;
    profit <- 9.0 * (x1 + f2) + 15.0 * x2 - 6.0 * f0 - 16.0 * f1 - 10.0 * f2 - 50.0 * y0 - 50.0 * y1 - 30.0 * y2;
    maximize profit;
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(3));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "minlp-sbb");
    assert_eq!(sol.status, Status::Optimal);
    assert_eq!(sol.violation, 0.0);
    assert!(
        (sol.objectives[0] - 500.0).abs() < 0.05,
        "expected ~500.0, got {}",
        sol.objectives[0]
    );
}

#[test]
fn large_scale_1000_var_constrained_nlp_zero_alloc_converges() {
    let src = r#"
function model() {
    for [i in 0...1000] x[i] <- float(-2.0, 2.0);
    for [k in 0...250]
        constraint x[4 * k] * x[4 * k] + x[4 * k + 1] * x[4 * k + 1] <= 2.5;
    obj <- sum[k in 0...500](100.0 * (x[2 * k + 1] - x[2 * k] * x[2 * k]) * (x[2 * k + 1] - x[2 * k] * x[2 * k])
        + (1.0 - x[2 * k]) * (1.0 - x[2 * k]));
    minimize obj;
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(3));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "ad-nlp");
    assert_eq!(sol.violation, 0.0);
    assert!(sol.objectives[0] < 1e-10, "got {}", sol.objectives[0]);
}
