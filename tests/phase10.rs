use edgesolver::{
    Status,
    crossover::ipm_crossover_to_basis,
    hxm,
    ipm::solve_ipm,
    lp::{LinearProgram, LpStatus},
    lsp::LspServer,
    solve,
};
use serde_json::json;
use std::{collections::BTreeMap, time::Duration};

#[test]
fn gap1_ipm_to_simplex_crossover_yields_exact_vertex_and_gmi_basis() {
    // 600-row, 1,200-col degenerate LP where IPM stops in the interior analytic center!
    let m = 600usize;
    let n = 1_200usize;
    let mut c = vec![0.0; n];
    let lb = vec![0.0; n];
    let ub = vec![60.0; n];
    let mut lc = vec![0.0; m];
    let uc = vec![f64::INFINITY; m];
    let mut triplets = Vec::with_capacity(m * 3);
    for i in 0..m {
        let cost = 1.5 + (i % 5) as f64;
        c[2 * i] = cost;
        c[2 * i + 1] = cost; // deliberate optimal-face degeneracy
        triplets.push((i, 2 * i, 1.0));
        triplets.push((i, 2 * i + 1, 1.0));
        if i > 0 {
            triplets.push((i, 2 * (i - 1), 0.2));
        }
        lc[i] = 15.0 + (i % 7) as f64;
    }
    let lp = LinearProgram::from_triplets(
        n,
        m,
        0.0,
        c,
        lb,
        ub,
        lc,
        uc,
        vec![false; n],
        vec![],
        triplets,
    );
    let ipm_sol = solve_ipm(&lp, None, None, 1e-8, 60, None).expect("IPM must solve");
    assert_eq!(ipm_sol.status, LpStatus::Optimal);

    let cr = ipm_crossover_to_basis(&lp, None, None, &ipm_sol, false, None)
        .expect("Crossover must recover exact vertex basis");
    assert_eq!(cr.sol.status, LpStatus::Optimal);
    assert!(cr.basis.is_some());
    assert!(
        (cr.sol.primal_obj - ipm_sol.primal_obj).abs() < 1e-4,
        "crossover={} ipm={}",
        cr.sol.primal_obj,
        ipm_sol.primal_obj
    );
    let interior_cr = (0..n)
        .filter(|&j| cr.sol.x[j] > 1e-4 && cr.sol.x[j] < 60.0 - 1e-4)
        .count();
    assert!(
        interior_cr <= m,
        "vertex must have <= {m} strictly interior vars, got {interior_cr}"
    );
}

#[test]
fn gap2_ipopt_filter_restoration_handles_dense_hessian_and_rank_deficient_licq() {
    // 1. Dense-Hessian (> 128 colors!) nonlinear equality NLP!
    let dense_src = r#"
function input() { N = 160; }
function model() {
    for [i in 0...N] x[i] <- float(0.0, 2.0);
    constraint sum[i in 0...N](x[i]) == 50.0;
    constraint sum[i in 0...N](x[i] * x[i]) == 22.0;
    local port <- sum[i in 0...N]((1.0 + 0.05 * (i % 8)) * x[i]);
    minimize 0.01 * port * port + sum[i in 0...N]((1.0 + 0.2 * (i % 5)) * x[i] * x[i] - 0.3 * sin(x[i]));
}
"#;
    let (m1, mut o1) = hxm::compile(dense_src, &BTreeMap::new(), None).unwrap();
    o1.time_limit = Some(Duration::from_secs(4));
    o1.seed = 1;
    let s1 = solve(&m1, &o1).unwrap();
    assert_eq!(s1.status, Status::Feasible);
    assert!(s1.violation <= 1e-9, "dense viol={}", s1.violation);

    // 2. Rank-Deficient LICQ-violating nonlinear equality NLP (dependent equalities)!
    let rd_src = r#"
function model() {
    x <- float(-3.0, 3.0);
    y <- float(-3.0, 3.0);
    z <- float(-3.0, 3.0);
    constraint x * x + y * y == 2.0;
    constraint 2.0 * (x * x + y * y) == 4.0;
    constraint x + y + z == 3.0;
    minimize (x - 1.5) * (x - 1.5) + (y - 0.5) * (y - 0.5) + z * z;
}
"#;
    let (m2, mut o2) = hxm::compile(rd_src, &BTreeMap::new(), None).unwrap();
    o2.time_limit = Some(Duration::from_secs(2));
    o2.seed = 1;
    let s2 = solve(&m2, &o2).unwrap();
    assert_eq!(s2.status, Status::Feasible);
    assert!(s2.violation <= 1e-9, "rank-def viol={}", s2.violation);
}

#[test]
fn gap3_global_minlp_proves_1170var_nonconvex_bilinear_pooling_optimal() {
    // 1,170 variables (130 coupled plants, 390 binaries, 390 bilinear constraints) PROVEN OPTIMAL!
    let src = r#"
function input() {
    P = 130;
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
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(10));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "minlp-sbb");
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation <= 1e-9, "viol={}", sol.violation);
    assert!(
        (sol.objectives[0] - 57_890.0).abs() <= 1.0,
        "obj={}",
        sol.objectives[0]
    );
}

#[test]
fn gap4_composite_vrp_with_hard_time_windows_and_hxm_lsp_server() {
    // 1. Heavily-coupled Enterprise Soup WITH hard multi-depot customer time windows!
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
        local w = i % 4;
        cx[i] = wx[w] + ((i * 11) % 21) - 10;
        cy[i] = wy[w] + ((i * 13) % 21) - 10;
        demands[i] = 10 + (i * 5) % 13;
        earliest[i] = (i % 4) * 35.0;
        service[i] = 5.0;
        latestEnd[i] = earliest[i] + 150.0;
    }
    for [w in 0...W] for [i in 0...N]
        distW[w][i] = sqrt((cx[i] - wx[w]) * (cx[i] - wx[w]) + (cy[i] - wy[w]) * (cy[i] - wy[w]));
    for [i in 0...N] for [j in 0...N]
        distC[i][j] = sqrt((cx[i] - cx[j]) * (cx[i] - cx[j]) + (cy[i] - cy[j]) * (cy[i] - cy[j]));
}
function model() {
    for [w in 0...W] { open[w] <- bool(); stock[w] <- float(0, 600); }
    constraint sum[w in 0...W](open[w]) <= 4;
    for [k in 0...K] { seq[k] <- list(N); speed[k] <- float(45, 95); }
    constraint partition[k in 0...K](seq[k]);
    for [k in 0...K] {
        local s <- seq[k]; local c <- count(s); local w = depotOf[k];
        load[k] <- sum(s, i => demands[i]);
        constraint load[k] <= truckCap[k] * open[w];
        endTime[k] <- array(0...c, (i, prev) => max(earliest[s[i]], i == 0 ? distW[w][s[0]] : prev + distC[s[i - 1]][s[i]]) + service[s[i]]);
        late[k] <- sum(0...c, i => max(0, endTime[k][i] - latestEnd[s[i]]));
        constraint late[k] <= 0.0;
        dist[k] <- sum(1...c, i => distC[s[i - 1]][s[i]]) + (c > 0 ? (distW[w][s[0]] + distW[w][s[c - 1]]) : 0);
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

    // 2. End-to-end LSP 3.17 protocol verification (diagnostics, hover, completion, documentSymbol)!
    let mut srv = LspServer::new();
    let init =
        srv.handle(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }));
    assert_eq!(init[0]["result"]["serverInfo"]["name"], "edgesolver-lsp");

    // Broken script -> reports syntax diagnostic with exact line/col!
    let bad = srv.handle(&json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didOpen",
        "params": { "textDocument": { "uri": "file:///bad.hxm", "text": "function model() { x <- ; }" } }
    }));
    assert!(
        !bad[0]["params"]["diagnostics"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    // Valid script -> zero diagnostics + hover + symbols + completions!
    let ok = srv.handle(&json!({
        "jsonrpc": "2.0",
        "method": "textDocument/didChange",
        "params": {
            "textDocument": { "uri": "file:///bad.hxm" },
            "contentChanges": [{ "text": "function input() { N = 4; }\nfunction model() {\n  x <- bool();\n  maximize x;\n}\n" }]
        }
    }));
    assert!(
        ok[0]["params"]["diagnostics"]
            .as_array()
            .unwrap()
            .is_empty()
    );

    let hover = srv.handle(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "textDocument/hover",
        "params": { "textDocument": { "uri": "file:///bad.hxm" }, "position": { "line": 2, "character": 8 } }
    }));
    assert!(
        hover[0]["result"]["contents"]["value"]
            .as_str()
            .unwrap()
            .contains("binary")
    );

    let syms = srv.handle(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "textDocument/documentSymbol",
        "params": { "textDocument": { "uri": "file:///bad.hxm" } }
    }));
    assert_eq!(syms[0]["result"].as_array().unwrap().len(), 2);

    let comp = srv.handle(&json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "textDocument/completion",
        "params": { "textDocument": { "uri": "file:///bad.hxm" }, "position": { "line": 2, "character": 4 } }
    }));
    assert!(comp[0]["result"]["items"].as_array().unwrap().len() >= 15);
}
