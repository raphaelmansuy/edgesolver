use edgesolver::{
    Status, hxm,
    ipm::solve_ipm,
    lp::{LinearProgram, LpStatus},
    mip::{eval_primal, solve_mip},
    solve,
};
use std::{collections::BTreeMap, time::Duration};

#[test]
fn full_hxm_language_maps_json_lambdas_switch_try_distinct_disjoint_cover_math() {
    let src = r#"
use math;
use json;

function input() {
    cfg = json.parse("{\"cap\": 10, \"weights\": [4, 3, 5, 2]}");
    cfg.bonus = 100;
    local scale = x => x * 2;
    local vals = cfg["weights"].map(scale);
    vals.sort((a, b) => a - b); // [4, 6, 8, 10]
    sortedFirst = vals.first(); // 4
    local big = vals.filter(v => v >= 8); // [8, 10]
    bigCount = big.count(); // 2
    local tag = "";
    switch (cfg.cap) {
        case 5: tag = "small"; break;
        case 10: tag = "exact"; break;
        default: tag = "other";
    }
    hasBonus = "bonus" in cfg; // 1
    caughtErr = 0;
    try {
        throw "boom";
    } catch (e) {
        if (e.contains("boom")) caughtErr++;
    }
    piFloor = math.floor(math.PI * 100); // 314
    extra = sortedFirst + bigCount + hasBonus + caughtErr + (tag == "exact" ? 10 : 0) + piFloor; // 332
}

function model() {
    for [i in 0...4] p[i] <- int(1, 4);
    constraint distinct(p[0], p[1], p[2], p[3]);
    r0 <- list(4);
    r1 <- list(4);
    constraint disjoint(r0, r1);
    constraint cover(r0, r1);
    maximize sum[i in 0...4]((i + 1) * p[i]) + extra;
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_millis(500));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.violation, 0.0);
    // Max distinct sum = 1*1 + 2*2 + 3*3 + 4*4 = 30; 30 + 332 = 362!
    assert_eq!(sol.objectives[0], 362.0);
}

#[test]
fn hyperbolic_and_inverse_trig_ad_nlp_converges() {
    // min (tanh(x) - 0.5)^2 + (atan(y) - 0.4)^2 + (cbrt(z) - 2.0)^2
    let src = r#"
use math;
function model() {
    x <- float(-3.0, 3.0);
    y <- float(-3.0, 3.0);
    z <- float(0.5, 16.0);
    minimize (math.tanh(x) - 0.5) * (math.tanh(x) - 0.5)
           + (math.atan(y) - 0.4) * (math.atan(y) - 0.4)
           + (math.cbrt(z) - 2.0) * (math.cbrt(z) - 2.0);
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(2));
    opt.seed = 1;
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "ad-nlp");
    assert_eq!(sol.violation, 0.0);
    assert!(sol.objectives[0] < 1e-12, "got {}", sol.objectives[0]);
}

#[test]
fn symmetry_breaking_solves_identical_bin_packing_fast() {
    let bins = 6usize;
    let items = [45.0, 42.0, 38.0, 35.0, 31.0, 28.0, 24.0, 21.0, 18.0, 15.0]; // sum=297 => min 3 bins!
    let n = bins + items.len() * bins;
    let mut c = vec![0.0; n];
    for cj in c.iter_mut().take(bins) {
        *cj = 1.0;
    }
    let mut triplets = Vec::new();
    let mut lc = Vec::new();
    let mut uc = Vec::new();
    for i in 0..items.len() {
        let r = lc.len();
        for b in 0..bins {
            triplets.push((r, bins + i * bins + b, 1.0));
        }
        lc.push(1.0);
        uc.push(1.0);
    }
    for b in 0..bins {
        let r = lc.len();
        for (i, &wi) in items.iter().enumerate() {
            triplets.push((r, bins + i * bins + b, wi));
        }
        triplets.push((r, b, -100.0));
        lc.push(f64::NEG_INFINITY);
        uc.push(0.0);
    }
    let lp = LinearProgram::from_triplets(
        n,
        lc.len(),
        0.0,
        c,
        vec![0.0; n],
        vec![1.0; n],
        lc,
        uc,
        vec![true; n],
        vec![],
        triplets,
    );
    let res = solve_mip(&lp, true, 1, None, 2_000);
    assert_eq!(res.status, Status::Optimal);
    let (viol, obj) = eval_primal(&lp, &res.x);
    assert!(viol <= 1e-6);
    assert_eq!(obj, 3.0);
    assert!(
        res.nodes < 100,
        "symmetry breaking should keep tree tiny, got {}",
        res.nodes
    );
}

#[test]
fn flow_cover_cuts_solve_fixed_charge_capacity_milp() {
    let s = 12usize;
    let u = [
        18.0, 22.0, 15.0, 25.0, 20.0, 17.0, 24.0, 19.0, 16.0, 21.0, 23.0, 14.0,
    ];
    let fc = [
        40.0, 52.0, 35.0, 60.0, 48.0, 39.0, 58.0, 44.0, 37.0, 50.0, 55.0, 33.0,
    ];
    let vc = [3.1, 2.5, 3.8, 2.2, 2.9, 3.4, 2.3, 2.8, 3.5, 2.7, 2.4, 3.9];
    let n = 2 * s;
    let mut c = Vec::with_capacity(n);
    c.extend_from_slice(&fc);
    c.extend(vc.iter().map(|&v| -v));
    let mut ux = vec![1.0; s];
    ux.extend_from_slice(&u);
    let mut is_int = vec![true; s];
    is_int.extend(vec![false; s]);
    let mut triplets = Vec::new();
    let mut lc = vec![f64::NEG_INFINITY];
    let mut uc = vec![65.0];
    for j in 0..s {
        triplets.push((0, s + j, 1.0));
    }
    for (j, &uj) in u.iter().enumerate() {
        let r = lc.len();
        triplets.push((r, s + j, 1.0));
        triplets.push((r, j, -uj));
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
        triplets,
    );
    let res = solve_mip(&lp, false, 1, None, 2_000);
    assert_eq!(res.status, Status::Optimal);
    let (viol, obj) = eval_primal(&lp, &res.x);
    assert!(viol <= 1e-6);
    assert!((obj - res.dual_bound).abs() <= 1e-3);
}

#[test]
fn mehrotra_ipm_certifies_medium_lp() {
    let m = 40usize;
    let n = 80usize;
    let mut c = vec![0.0; n];
    let mut triplets = Vec::new();
    for (j, cj) in c.iter_mut().enumerate() {
        *cj = -((j % 11 + 1) as f64);
        triplets.push((j % m, j, 1.0 + (j % 4) as f64));
        triplets.push(((j * 3 + 7) % m, j, 0.5 + (j % 3) as f64));
    }
    let lp = LinearProgram::from_triplets(
        n,
        m,
        0.0,
        c,
        vec![0.0; n],
        vec![5.0; n],
        vec![f64::NEG_INFINITY; m],
        vec![8.0; m],
        vec![false; n],
        vec![],
        triplets,
    );
    let sol = solve_ipm(&lp, None, None, 1e-8, 60, None).unwrap();
    assert_eq!(sol.status, LpStatus::Optimal);
    assert!(sol.safe_dual_bound <= sol.primal_obj + 1e-5);
    assert!((sol.primal_obj - sol.safe_dual_bound).abs() < 1e-4);
}
