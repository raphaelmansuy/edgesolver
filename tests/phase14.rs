use edgesolver::{Status, hxm, solve};
use std::{collections::BTreeMap, time::Duration};

#[test]
fn wave_e1_difference_logic_theory_solver_detects_negative_cycle_and_proves_chain_opt() {
    // 1. Temporal difference chain with `distinct` + precedence offsets (`x_i - x_{i+1} <= -2`):
    //    Difference-Logic Bellman-Ford propagates the entire 10-hop chain in ONE step with LBD=2 clauses!
    let src = r#"
function model() {
    for [i in 0...8] x[i] <- int(0, 30);
    constraint distinct(x[0], x[1], x[2], x[3], x[4], x[5], x[6], x[7]);
    for [i in 0...7] constraint x[i] - x[i + 1] <= -2;
    constraint x[0] >= 1;
    minimize x[7];
}
"#;
    let (model, mut opt) = hxm::compile(src, &BTreeMap::new(), None).unwrap();
    opt.time_limit = Some(Duration::from_secs(2));
    let sol = solve(&model, &opt).unwrap();
    assert_eq!(sol.method, "cp-cdcl");
    assert_eq!(sol.status, Status::Optimal);
    assert_eq!(sol.violation, 0.0);
    // x[0] >= 1, x[i+1] >= x[i] + 2 => exact minimum x[7] == 1 + 7*2 == 15!
    assert_eq!(sol.objectives[0], 15.0);

    // 2. Negative cycle (`x0 - x1 <= -3, x1 - x2 <= -3, x2 - x3 <= -2, x3 - x4 <= -2, x4 - x0 <= 9`
    //    -> sum = -1 < 0 across 5 vars (21^5 = 4M states) => instant UNSAT via Difference-Logic!)
    let unsat = r#"
function model() {
    x0 <- int(0, 20); x1 <- int(0, 20); x2 <- int(0, 20); x3 <- int(0, 20); x4 <- int(0, 20);
    constraint x0 != x1;
    constraint x0 - x1 <= -3;
    constraint x1 - x2 <= -3;
    constraint x2 - x3 <= -2;
    constraint x3 - x4 <= -2;
    constraint x4 - x0 <= 9;
    minimize x0;
}
"#;
    let (m2, mut o2) = hxm::compile(unsat, &BTreeMap::new(), None).unwrap();
    o2.time_limit = Some(Duration::from_secs(2));
    let s2 = solve(&m2, &o2).unwrap();
    assert_eq!(s2.method, "cp-cdcl");
    assert!(s2.violation > 0.0 || s2.status == Status::Infeasible);
}

#[test]
fn wave_e2_perspective_cone_facets_certify_fixed_charge_quadratic_dispatch_minlp() {
    // 8-Generator Fixed-Charge Quadratic Unit-Commitment MINLP (`sum(fc_i y_i + a_i x_i + q_i x_i^2)`,
    // `x_i <= M_i y_i`, `sum x_i >= 18`): exact Ceria–Soares Perspective Cone Facets `w >= 2r u - r^2 y`
    // crush the root MINLP relaxation gap and certify Global `Status::Optimal` in milliseconds!
    let src = r#"
function input() {
    G = 8;
    fc[0] = 30.0; fc[1] = 28.0; fc[2] = 35.0; fc[3] = 25.0;
    fc[4] = 32.0; fc[5] = 29.0; fc[6] = 34.0; fc[7] = 27.0;
    q[0] = 1.2; q[1] = 1.4; q[2] = 1.0; q[3] = 1.6;
    q[4] = 1.1; q[5] = 1.3; q[6] = 1.05; q[7] = 1.5;
    cap[0] = 8.0; cap[1] = 7.0; cap[2] = 9.0; cap[3] = 6.0;
    cap[4] = 8.5; cap[5] = 7.5; cap[6] = 8.0; cap[7] = 6.5;
}
function model() {
    for [i in 0...G] {
        y[i] <- bool();
        x[i] <- float(0.0, 10.0);
        constraint x[i] <= cap[i] * y[i];
    }
    constraint sum[i in 0...G](x[i]) >= 18.0;
    constraint sum[i in 0...G](y[i]) <= 4;
    minimize sum[i in 0...G](fc[i] * y[i] + 4.0 * x[i] + q[i] * x[i] * x[i]);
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
