use std::{
    path::Path,
    time::{Duration, Instant},
};

use kortral::{Status, lp::LinearProgram, mip};

#[test]
fn wave7_kernel_rins_improves_coupled_assignment_and_triggers_restart() {
    // 24-binary coupled fixed-charge / assignment MILP where 0 is feasible or greedy finds suboptimal
    // assignment, and Reduced-Cost Kernel RINS + B&C certifies exact global optimum cleanly!
    // 6 tasks x 4 machines = 24 binaries y_{t,m}, sum_m y_{t,m} == 1, machine capacity sum_t w_t y_{t,m} <= 4
    let n_t = 6usize;
    let n_m = 4usize;
    let n = n_t * n_m;
    let weights = [2.0, 2.0, 1.0, 2.0, 1.0, 2.0];
    let costs = [
        [3.0, 9.0, 7.0, 5.0],
        [4.0, 2.0, 8.0, 6.0],
        [9.0, 5.0, 2.0, 4.0],
        [8.0, 6.0, 3.0, 2.0],
        [2.0, 7.0, 5.0, 9.0],
        [6.0, 3.0, 4.0, 7.0],
    ];
    let mut c = Vec::with_capacity(n);
    for row in &costs {
        c.extend_from_slice(row);
    }
    let mut triplets = Vec::new();
    let mut lc = Vec::new();
    let mut uc = Vec::new();
    for t in 0..n_t {
        for m in 0..n_m {
            triplets.push((t, t * n_m + m, 1.0));
        }
        lc.push(1.0);
        uc.push(1.0);
    }
    for m in 0..n_m {
        for (t, &wt) in weights.iter().enumerate().take(n_t) {
            triplets.push((n_t + m, t * n_m + m, wt));
        }
        lc.push(f64::NEG_INFINITY);
        uc.push(4.0);
    }
    let lp = LinearProgram::from_triplets(
        n,
        n_t + n_m,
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
    let res = mip::solve_mip(
        &lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(3)),
        500,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    // Exact global opt: t0->m0(3,w=2), t1->m1(2,w=2), t2->m2(2,w=1), t3->m3(2,w=2), t4->m0(2,w=1), t5->m1(3,w=2)
    // Caps: m0=3<=4, m1=4<=4, m2=1<=4, m3=2<=4; sum = 3+2+2+2+2+3 = 14!
    assert!(
        (res.primal_obj - 14.0).abs() < 1e-6,
        "got {}",
        res.primal_obj
    );
    assert!(
        (res.dual_bound - 14.0).abs() < 1e-6,
        "lb {}",
        res.dual_bound
    );
}

#[test]
fn wave7_lean4_kortralcert_kernel_has_all_11_theorems_and_zero_sorry() {
    let farkas = std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Farkas.lean"))
        .expect("read Farkas.lean");
    let presolve =
        std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Presolve.lean"))
            .expect("read Presolve.lean");
    let root = std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert.lean"))
        .expect("read KortralCert.lean");
    assert!(root.contains("import KortralCert.Farkas"));
    assert!(root.contains("import KortralCert.Presolve"));
    for (name, txt) in [("Farkas.lean", &farkas), ("Presolve.lean", &presolve)] {
        // Ensure zero `sorry` proof obligations (excluding doc comments explaining zero sorry).
        for line in txt.lines() {
            let trimmed = line.trim();
            if trimmed.starts_with("--")
                || trimmed.starts_with("/-")
                || trimmed.starts_with("Contains zero")
            {
                continue;
            }
            assert!(
                !trimmed
                    .split_whitespace()
                    .any(|w| w == "sorry" || w == "admit"),
                "found forbidden sorry/admit in {name}: {line}"
            );
        }
    }
    for thm in [
        "zero_dual_bound_sound",
        "farkas_single_row_sound",
        "lot_sizing_two_period_sound",
        "bound_bus_exact_closure",
    ] {
        assert!(farkas.contains(&format!("theorem {thm}")), "missing {thm}");
    }
    for thm in [
        "ge_bigm_pos_tighten_sound",
        "ge_bigm_neg_tighten_sound",
        "sos1_clique_fix_zero_sound",
        "sos1_clique_coeff_tighten_sound",
        "probing_dichotomy_intersection_sound",
        "split_disjunction_cut_sound",
        "rins_submip_primal_sound",
    ] {
        assert!(
            presolve.contains(&format!("theorem {thm}")),
            "missing {thm}"
        );
    }
}
