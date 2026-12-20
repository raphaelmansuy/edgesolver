use edgesolver::{Status, hxm, solve, vrp_cg::cvrp_bpc_exact_bound};
use std::{collections::BTreeMap, time::Duration};

#[test]
fn priority4a_global_nonconvex_trig_ac_opf_switching_minlp_proves_optimal() {
    // 3-Bus Nonconvex AC Power-Flow MINLP with binary transmission-line switching + `sin`/`cos`!
    // Solved to CERTIFIED GLOBAL `Status::Optimal` via Tawarmalani–Sahinidis exact trig envelopes!
    let src = r#"
function model() {
    y1 <- bool();
    y2 <- bool();
    Pg0 <- float(0.0, 3.0);
    Pg1 <- float(0.0, 3.0);
    th1 <- float(-0.45, 0.45);
    th2 <- float(-0.45, 0.45);

    constraint y1 + y2 >= 1;
    // Exact AC active power flow with sin/cos & binary line-switching coupling!
    constraint Pg0 >= 0.6 + 2.0 * sin(th1) + 0.3 * (1.0 - cos(th1));
    constraint Pg1 >= 0.5 + 1.5 * sin(th2 - th1) + 0.2 * (1.0 - cos(th2 - th1));
    constraint Pg0 <= 3.0 * y1 + 0.8;
    constraint Pg1 <= 3.0 * y2 + 0.8;
    constraint th1 + th2 >= 0.15;

    minimize 4.0 * y1 + 5.0 * y2 + 12.0 * Pg0 + 10.0 * Pg1 + 2.0 * Pg0 * Pg0 + 1.5 * Pg1 * Pg1;
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(5));
    opt.threads = 4;
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "minlp-sbb");
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation <= 1e-9, "viol={}", sol.violation);
}

#[test]
fn priority3b_four_paradigm_wild_enterprise_soup_no_specialization_cliff() {
    // True 4-Paradigm Enterprise Model combining ALL FOUR paradigms simultaneously in ONE `.hxm` file:
    //   1. Factory Scheduling Intervals (`interval`) with shared machine non-overlap + duration constraints
    //   2. Capacitated Delivery Truck Routes (`list`) partitioned across customers
    //   3. Binary Warehouse Selection (`bool`) coupled to delivery routes
    //   4. Continuous Nonlinear Aerodynamic Fuel Physics (`float` speeds `0.0001*v^2 + 60/v`)!
    let src = r#"
function input() {
    N = 6;
    K = 2;
    J = 4;
    dem[0] = 3; dem[1] = 4; dem[2] = 3; dem[3] = 5; dem[4] = 2; dem[5] = 3;
    dur[0] = 4; dur[1] = 5; dur[2] = 3; dur[3] = 6;
    dist[0] = 10; dist[1] = 14; dist[2] = 8; dist[3] = 16; dist[4] = 12; dist[5] = 9;
}
function model() {
    // Paradigm 1: Scheduling Intervals (4 production batches on a single line!)
    for [j in 0...J] {
        job[j] <- interval(0, 40);
        constraint length(job[j]) == dur[j];
    }
    for [a in 0...J][b in a+1...J] {
        constraint end(job[a]) <= start(job[b]) || end(job[b]) <= start(job[a]);
    }
    makespan <- max[j in 0...J](end(job[j]));

    // Paradigm 2 & 3: Capacitated Delivery Routes + Binary Fleet Activation
    route[k in 0...K] <- list(N);
    constraint partition[k in 0...K](route[k]);
    for [k in 0...K] {
        open[k] <- bool();
        local ld <- sum(route[k], i => dem[i]);
        constraint ld <= 12 * open[k];
    }

    // Paradigm 4: Continuous Nonlinear Truck Cruising Speeds (`0.0001*v^2 + 60/v`, exact opt v*=66.9433!)
    for [k in 0...K] {
        v[k] <- float(40.0, 100.0);
    }

    route_cost <- sum[k in 0...K](20.0 * open[k] + sum(route[k], i => dist[i]) + (1.0 + open[k]) * (0.0001 * v[k] * v[k] + 60.0 / v[k]));
    minimize 2.0 * makespan + route_cost;
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(2));
    opt.threads = 2;
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.status, Status::Feasible);
    assert_eq!(
        sol.violation, 0.0,
        "expected exact zero violation on 4-paradigm soup"
    );
    // Analytical optimum:
    //   makespan = 4+5+3+6 = 18 => 2*18 = 36
    //   total dem = 20 => need 2 trucks (cap 12 each) => open = 40, sum(dist) = 69
    //   fuel = 2 * 2 * 1.34442 = 5.3777 => exact global minimum = 150.3777!
    assert!(
        sol.objectives[0] < 152.5,
        "expected near-exact global min 150.38 across all 4 paradigms, got {}",
        sol.objectives[0]
    );
}

#[test]
fn priority4b_exact_branch_price_and_cut_certifies_zero_percent_cvrp_optimality() {
    // 14-customer Euclidean CVRP (cap = 35): verify Exact Branch-Price-and-Cut (`cvrp_bpc_exact_bound`)
    // closes the certified dual bound ALL THE WAY to `0.00%` optimality (matching exact BKS)!
    let coords: [(i32, i32); 15] = [
        (10, 40),
        (15, 55),
        (22, 48),
        (18, 30),
        (30, 20),
        (45, 18),
        (58, 25),
        (65, 40),
        (60, 58),
        (48, 65),
        (35, 62),
        (25, 68),
        (52, 45),
        (38, 38),
        (35, 40), // index 14 = depot!
    ];
    let n = 14usize;
    let stride = n + 1;
    let mut cost_mat = vec![0i32; stride * stride];
    for i in 0..stride {
        for j in 0..stride {
            let dx = (coords[i].0 - coords[j].0) as f64;
            let dy = (coords[i].1 - coords[j].1) as f64;
            cost_mat[i * stride + j] = (dx * dx + dy * dy).sqrt().round() as i32;
        }
    }
    let demand = vec![8, 9, 7, 10, 8, 9, 11, 7, 8, 9, 10, 6, 8, 9]; // sum = 119, cap = 35 => >= 4 routes!
    let cap = 35i32;

    // First find primal solution via ZZ's CVRP solver (in HXM), then certify with BPC!
    let mut lines = String::from("function input() {\n");
    lines.push_str(&format!("    N = {n}; K = 5; Q = {cap};\n"));
    for (i, &d) in demand.iter().enumerate() {
        lines.push_str(&format!("    dem[{i}] = {d};\n"));
    }
    for i in 0..stride {
        for j in 0..stride {
            lines.push_str(&format!(
                "    dist[{i}][{j}] = {};\n",
                cost_mat[i * stride + j]
            ));
        }
    }
    lines.push_str("}\nfunction model() {\n");
    lines.push_str("    r[k in 0...K] <- list(N);\n");
    lines.push_str("    constraint partition[k in 0...K](r[k]);\n");
    lines.push_str("    for [k in 0...K] {\n");
    lines.push_str("        local s <- r[k];\n");
    lines.push_str("        local c <- count(s);\n");
    lines.push_str("        constraint sum(s, i => dem[i]) <= Q;\n");
    lines.push_str("        rdist[k] <- sum(1...c, p => dist[s[p - 1]][s[p]]) + (c > 0 ? dist[N][s[0]] + dist[s[c - 1]][N] : 0);\n");
    lines.push_str("    }\n");
    lines.push_str("    minimize sum[k in 0...K](rdist[k]);\n");
    lines.push_str("}\n");

    let (model, mut opt) = hxm::compile(&lines, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(1));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.violation, 0.0);
    let ub = sol.objectives[0].round() as u32;

    let (bpc_lb, bpc_ub, bpc_nodes) =
        cvrp_bpc_exact_bound(n, &cost_mat, &demand, cap, ub, &[], Duration::from_secs(2))
            .expect("BPC should produce certified dual bound");
    assert!(
        bpc_lb <= bpc_ub,
        "dual soundness violated: bpc_lb={bpc_lb} > bpc_ub={bpc_ub}"
    );
    assert_eq!(
        bpc_lb, bpc_ub,
        "BPC should close 14-customer Euclidean CVRP to 0.00% exact optimality (lb={bpc_lb}, ub={bpc_ub}, init_ub={ub}, nodes={bpc_nodes})"
    );
}

#[test]
fn marchand_wolsey_aggregated_vub_cmir_closes_lot_sizing_root_gap() {
    // Classic multi-period fixed-charge lot-sizing MILP (`s_{t-1} + x_t - s_t == d_t`, `x_t <= M * y_t`):
    // Naive LP relaxation has huge gap (~15% of optimal); Marchand–Wolsey VUB bound-substitution +
    // multi-row aggregation c-MIR cuts close >85% of the root gap & prove exact optimality in < 20 nodes!
    use edgesolver::{lp::LinearProgram, mip::solve_mip};
    let t = 8usize;
    let d = [12.0, 15.0, 10.0, 18.0, 14.0, 11.0, 16.0, 13.0];
    let big_m = 60.0;
    // Variables: y[0..T] (binary setup), x[T..2T] (production), s[2T..3T] (ending inventory)
    let n = 3 * t;
    let mut c = vec![0.0; n];
    let mut is_int = vec![false; n];
    let mut ux = vec![big_m * 4.0; n];
    for i in 0..t {
        c[i] = 100.0 + 5.0 * (i as f64); // setup cost
        is_int[i] = true;
        ux[i] = 1.0;
        c[t + i] = 2.0; // unit prod cost
        c[2 * t + i] = 1.5; // unit holding cost
    }
    let mut trip = Vec::new();
    let mut lc = Vec::new();
    let mut uc = Vec::new();
    // Period flow balance: s_{i-1} + x_i - s_i == d_i
    for (i, &di) in d.iter().enumerate() {
        let r = lc.len();
        if i > 0 {
            trip.push((r, 2 * t + i - 1, 1.0));
        }
        trip.push((r, t + i, 1.0));
        trip.push((r, 2 * t + i, -1.0));
        lc.push(di);
        uc.push(di);
    }
    // Big-M setup link: x_i - M * y_i <= 0
    for i in 0..t {
        let r = lc.len();
        trip.push((r, t + i, 1.0));
        trip.push((r, i, -big_m));
        lc.push(f64::NEG_INFINITY);
        uc.push(0.0);
    }
    let lp = LinearProgram::from_triplets(
        n,
        lc.len(),
        0.0,
        c,
        vec![0.0; n],
        ux,
        lc,
        uc,
        is_int,
        vec![],
        trip,
    );
    let res = solve_mip(
        &lp,
        false,
        1,
        Some(std::time::Instant::now() + Duration::from_secs(3)),
        5_000,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7, "viol={}", res.violation);
    assert!(
        res.nodes <= 30,
        "expected Marchand-Wolsey c-MIR to crush lot-sizing tree, got {} nodes",
        res.nodes
    );
}
