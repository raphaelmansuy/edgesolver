use std::{
    path::Path,
    time::{Duration, Instant},
};

use kortral::{
    Status,
    lp::LinearProgram,
    mip,
    presolve::{PresolveOutcome, presolve},
};

#[test]
fn wave11_fourier_motzkin_deg2_collapses_20_layer_dag_with_zero_fill() {
    // 20-layer continuous DAG chain with TWO endpoints:
    //   y0, y1 in {0, 1}, y0 + y1 <= 1
    //   x_0 <= y0, x_1 <= x_0, ..., x_19 <= x_18, AND sink x_20 <= x_19, x_20 <= y1 (or y0!)
    //   Specifically: x_0 <= y0, x_k <= x_{k-1} (k=1..19), and bottom node z <= x_19, z <= y0, c[z] = -9.0!
    //   Here x_0..x_19 ALL have degree 2 (`x_{k+1} <= x_k <= x_{k-1}`), so deg-1 peeling CANNOT touch them,
    //   while Wave 11A Fourier-Motzkin deg-2 elimination collapses ALL 20 intermediate variables in O(nnz)!
    let layers = 20usize;
    let n = layers + 2; // 0: binary y0, 1..=20: x_0..x_19 (deg 2!), 21: z (sink, c = -9.0)
    let mut c = vec![0.0; n];
    c[n - 1] = -9.0;
    let mut is_int = vec![false; n];
    is_int[0] = true;
    let mut triplets = Vec::new();
    let mut lc = Vec::new();
    let mut uc = Vec::new();
    // Row 0: x_0 - y0 <= 0
    triplets.push((0, 1, 1.0));
    triplets.push((0, 0, -1.0));
    lc.push(f64::NEG_INFINITY);
    uc.push(0.0);
    // Rows 1..layers: x_k - x_{k-1} <= 0
    for k in 1..layers {
        triplets.push((k, k + 1, 1.0));
        triplets.push((k, k, -1.0));
        lc.push(f64::NEG_INFINITY);
        uc.push(0.0);
    }
    // Row layers: z - x_{layers-1} <= 0
    triplets.push((layers, n - 1, 1.0));
    triplets.push((layers, layers, -1.0));
    lc.push(f64::NEG_INFINITY);
    uc.push(0.0);
    // Row layers+1: z - y0 <= 0 (gives z degree 2 so z cannot be peeled before the chain collapses!)
    triplets.push((layers + 1, n - 1, 1.0));
    triplets.push((layers + 1, 0, -1.0));
    lc.push(f64::NEG_INFINITY);
    uc.push(0.0);

    let lp = LinearProgram::from_triplets(
        n,
        layers + 2,
        0.0,
        c,
        vec![0.0; n],
        vec![1.0; n],
        lc,
        uc,
        is_int,
        vec![],
        triplets,
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    assert!(
        pre.lp.num_vars <= 4 && pre.lp.num_cons <= 2,
        "Fourier-Motzkin deg-2 must collapse 20-layer DAG! got {}x{}",
        pre.lp.num_vars,
        pre.lp.num_cons
    );
    let res = mip::solve_mip(
        &lp,
        false,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        50,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    assert!((res.primal_obj - (-9.0)).abs() < 1e-6);
    assert!(res.x.iter().all(|&v| (v - 1.0).abs() < 1e-6));
}

#[test]
fn wave11_lean4_theorem16_fourier_motzkin_present_with_zero_sorry() {
    let presolve =
        std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Presolve.lean"))
            .expect("read Presolve.lean");
    assert!(presolve.contains("theorem fourier_motzkin_deg2_elim_sound"));
    for line in presolve.lines() {
        let t = line.trim();
        if t.starts_with("--") || t.starts_with("/-") || t.starts_with("Contains zero") {
            continue;
        }
        assert!(
            !t.split_whitespace().any(|w| w == "sorry" || w == "admit"),
            "forbidden sorry/admit: {line}"
        );
    }
}
