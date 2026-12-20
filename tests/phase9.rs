use edgesolver::{
    Status, hxm,
    ipm::solve_ipm,
    lp::{LinearProgram, LpStatus},
    solve,
};
use std::{collections::BTreeMap, time::Duration};

#[test]
fn frontier1_sparse_ldl_mehrotra_ipm_solves_large_badly_scaled_lp() {
    // 2,500-row, 5,000-col badly scaled multi-stage supply-chain LP (6 OOM scaling!)
    let n_stages = 2_500usize;
    let n_cols = 2 * n_stages;
    let mut c = vec![0.0; n_cols];
    let mut lb = vec![0.0; n_cols];
    let mut ub = vec![0.0; n_cols];
    let mut lc = vec![f64::NEG_INFINITY; n_stages];
    let mut uc = vec![0.0; n_stages];
    let mut triplets = Vec::with_capacity(n_stages * 4);

    for i in 0..n_stages {
        let scale = 10.0f64.powi(((i % 7) as i32) - 3);
        let j0 = 2 * i;
        let j1 = 2 * i + 1;
        c[j0] = (1.5 + (i % 5) as f64) * scale;
        c[j1] = (3.2 + (i % 3) as f64) * scale;
        lb[j0] = 0.0;
        ub[j0] = 100.0 / scale;
        lb[j1] = 0.0;
        ub[j1] = 100.0 / scale;
        // Row i: scale*x_{j0} + 1.5*scale*x_{j1} >= 10.0 + (i % 7), coupled with previous stage!
        triplets.push((i, j0, scale));
        triplets.push((i, j1, 1.5 * scale));
        if i > 0 {
            let prev_scale = 10.0f64.powi((((i - 1) % 7) as i32) - 3);
            triplets.push((i, 2 * (i - 1), 0.25 * prev_scale));
        }
        lc[i] = 10.0 + (i % 7) as f64;
        uc[i] = f64::INFINITY;
    }

    let lp = LinearProgram::from_triplets(
        n_cols,
        n_stages,
        0.0,
        c,
        lb,
        ub,
        lc,
        uc,
        vec![false; n_cols],
        vec![],
        triplets,
    );
    let sol = solve_ipm(&lp, None, None, 1e-7, 60, None).expect("sparse IPM must succeed");
    assert_eq!(sol.status, LpStatus::Optimal);
    assert!(sol.primal_res < 1e-6, "primal_res={}", sol.primal_res);
    assert!(sol.dual_res < 1e-6, "dual_res={}", sol.dual_res);
    assert!(
        (sol.primal_obj - sol.dual_obj).abs() / (1.0 + sol.primal_obj.abs()) < 1e-5,
        "obj={} dual={}",
        sol.primal_obj,
        sol.dual_obj
    );
}

#[test]
fn frontier2_sparse_ipopt_solves_meshed_nonlinear_ac_opf_equalities() {
    // 400-variable (100-bus, 201 nonlinear trig equality constraints) meshed AC-OPF!
    let src = r#"
function input() {
    B = 100;
    for [i in 0...B] {
        Pd[i] = 0.20 + 0.02 * (i % 5);
        Qd[i] = 0.05 + 0.01 * (i % 3);
        c1[i] = 12.0 + 1.5 * (i % 7);
        c2[i] = 2.0 + 0.4 * (i % 4);
    }
}
function model() {
    for [i in 0...B] {
        Pg[i] <- float(0.0, 2.5);
        Qg[i] <- float(-1.0, 1.0);
        V[i]  <- float(0.95, 1.05);
        th[i] <- float(-0.35, 0.35);
    }
    constraint th[0] == 0.0;
    for [i in 0...B] {
        local p_next <- (i + 1 < B) ? (4.0 * V[i] * V[i+1] * sin(th[i] - th[i+1]) + 0.4 * V[i] * (V[i] - V[i+1] * cos(th[i] - th[i+1]))) : 0.0;
        local p_prev <- (i > 0)     ? (4.0 * V[i] * V[i-1] * sin(th[i] - th[i-1]) + 0.4 * V[i] * (V[i] - V[i-1] * cos(th[i] - th[i-1]))) : 0.0;
        local p_ch   <- (i + 5 < B) ? (1.5 * V[i] * V[i+5] * sin(th[i] - th[i+5])) : 0.0;
        local p_chm  <- (i >= 5)    ? (1.5 * V[i] * V[i-5] * sin(th[i] - th[i-5])) : 0.0;
        constraint Pg[i] - Pd[i] == p_next + p_prev + p_ch + p_chm;

        local q_next <- (i + 1 < B) ? (4.0 * V[i] * (V[i] - V[i+1] * cos(th[i] - th[i+1])) - 0.4 * V[i] * V[i+1] * sin(th[i] - th[i+1])) : 0.0;
        local q_prev <- (i > 0)     ? (4.0 * V[i] * (V[i] - V[i-1] * cos(th[i] - th[i-1])) - 0.4 * V[i] * V[i-1] * sin(th[i] - th[i-1])) : 0.0;
        constraint Qg[i] - Qd[i] == q_next + q_prev;
    }
    minimize sum[i in 0...B](c1[i] * Pg[i] + c2[i] * Pg[i] * Pg[i] + 0.5 * Qg[i] * Qg[i]);
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(5));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "ad-nlp");
    assert_eq!(sol.status, Status::Feasible);
    assert!(sol.violation <= 1e-9, "viol={}", sol.violation);
    assert!(sol.objectives[0] < 450.0, "obj={}", sol.objectives[0]);
}

#[test]
fn frontier3_global_minlp_multi_plant_bilinear_pooling() {
    // 270-variable (30 coupled Haverly plants: 90 binaries + 180 continuous + bilinear equalities!)
    let src = r#"
function input() {
    P = 30;
    for [k in 0...P] {
        spec2[k] = 1.65 + 0.05 * (k % 5);
        lease[k] = 40.0 + 5.0 * (k % 6);
    }
}
function model() {
    for [k in 0...P] {
        y0[k] <- bool(); y1[k] <- bool(); y2[k] <- bool();
        f0[k] <- float(0, 200); f1[k] <- float(0, 200); f2[k] <- float(0, 200);
        p[k]  <- float(1.0, 3.0);
        x1[k] <- float(0, 100); x2[k] <- float(0, 200);

        constraint f0[k] <= 200 * y0[k];
        constraint f1[k] <= 200 * y1[k];
        constraint f2[k] <= 200 * y2[k];
        constraint f0[k] + f1[k] == x1[k] + x2[k];
        constraint p[k] * (x1[k] + x2[k]) == 3.0 * f0[k] + 1.0 * f1[k];
        constraint p[k] * x1[k] + 2.0 * f2[k] <= 2.5 * (x1[k] + f2[k]);
        constraint p[k] * x2[k] <= spec2[k] * x2[k];

        prof[k] <- 9.0 * (x1[k] + f2[k]) + 15.0 * x2[k]
                 - 6.0 * f0[k] - 16.0 * f1[k] - 10.0 * f2[k]
                 - lease[k] * y0[k] - lease[k] * y1[k] - 30.0 * y2[k];
    }
    for [k in 0...(P - 1)]
        constraint f0[k] + f0[k + 1] <= 320.0;
    maximize sum[k in 0...P](prof[k]);
}
"#;
    let exact_opt: f64 = (0..30)
        .map(|k| {
            1000.0 * (1.65 + 0.05 * (k % 5) as f64 - 1.0)
                - 200.0
                - 2.0 * (40.0 + 5.0 * (k % 6) as f64)
        })
        .sum();
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(4));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "minlp-sbb");
    assert!(matches!(sol.status, Status::Feasible | Status::Optimal));
    assert!(sol.violation <= 1e-9, "viol={}", sol.violation);
    assert!(
        (sol.objectives[0] - exact_opt).abs() <= 1.0,
        "got={} expected={}",
        sol.objectives[0],
        exact_opt
    );
}

#[test]
fn frontier4_composite_vrp_coupled_lrp_mixed_fleet_nonlinear_fuel() {
    // Heavily-coupled Enterprise Soup: 6 warehouses (budget <= 4) + 18 mixed-fleet trucks
    // + 60 customers + coupled safety stock + nonlinear aerodynamic fuel speed!
    let src = r#"
function input() {
    W = 6; K = 18; N = 60;
    for [w in 0...W] {
        wx[w] = 20 + (w % 3) * 50;
        wy[w] = 30 + floor(w / 3) * 80;
        wFixed[w] = 900 + (w % 3) * 200;
    }
    for [k in 0...K] {
        depotOf[k] = k % W;
        truckCap[k] = k < 9 ? 110 : 150;
    }
    for [i in 0...N] {
        local w = i % 4; // concentrated around warehouses 0,1,2,3!
        cx[i] = wx[w] + ((i * 11) % 21) - 10;
        cy[i] = wy[w] + ((i * 13) % 21) - 10;
        demands[i] = 10 + (i * 5) % 13;
    }
    for [w in 0...W] for [i in 0...N]
        distW[w][i] = sqrt((cx[i] - wx[w]) * (cx[i] - wx[w]) + (cy[i] - wy[w]) * (cy[i] - wy[w]));
    for [i in 0...N] for [j in 0...N]
        distC[i][j] = sqrt((cx[i] - cx[j]) * (cx[i] - cx[j]) + (cy[i] - cy[j]) * (cy[i] - cy[j]));
}
function model() {
    for [w in 0...W] {
        open[w] <- bool();
        stock[w] <- float(0, 600);
    }
    constraint sum[w in 0...W](open[w]) <= 4;
    for [k in 0...K] {
        seq[k] <- list(N);
        speed[k] <- float(45, 95);
    }
    constraint partition[k in 0...K](seq[k]);
    for [k in 0...K] {
        local s <- seq[k];
        local c <- count(s);
        local w = depotOf[k];
        load[k] <- sum(s, i => demands[i]);
        constraint load[k] <= truckCap[k] * open[w];
        dist[k] <- sum(1...c, i => distC[s[i - 1]][s[i]])
            + (c > 0 ? (distW[w][s[0]] + distW[w][s[c - 1]]) : 0);
        fuelCost[k] <- dist[k] * (0.0001 * speed[k] * speed[k] + 60.0 / speed[k]);
    }
    for [w in 0...W] {
        wLoad[w] <- sum[k in 0...K : depotOf[k] == w](load[k]);
        constraint stock[w] >= 0.20 * wLoad[w];
        invCost[w] <- open[w] * wFixed[w] + 0.02 * stock[w] * stock[w] + (open[w] ? 800.0 / (stock[w] + 5.0) : 0);
    }
    minimize sum[w in 0...W](invCost[w]) + sum[k in 0...K](fuelCost[k]);
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(2));
    opt.threads = 2;
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "composite-vrp");
    assert_eq!(sol.status, Status::Feasible);
    assert_eq!(sol.violation, 0.0);

    // Compare against generic descent on the exact same model and verify composite-vrp beats it cleanly!
    let mut gopt = opt.clone();
    gopt.generic = true;
    let gsol = solve(&model, &gopt).unwrap();
    assert!(
        gsol.violation > 0.0 || sol.objectives[0] < gsol.objectives[0] * 0.90,
        "composite={} generic_viol={} generic_obj={:?}",
        sol.objectives[0],
        gsol.violation,
        gsol.objectives
    );
}
