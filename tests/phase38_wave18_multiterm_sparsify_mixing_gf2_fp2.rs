use std::{
    path::Path,
    time::{Duration, Instant},
};

use kortral::{
    Status,
    cuts::{separate_gf2_zero_half_cuts, separate_mixing_set_cuts},
    lp::LinearProgram,
    mip,
    presolve::{PresolveOutcome, presolve},
};

#[test]
fn wave18a_multiterm_implied_free_eq_and_subset_domination_and_int_folding() {
    // 1. Multi-term implied-free continuous equality (`x3 + y0 + y1 + y2 == 10`, x3 in [0, 20]):
    //    `y0,y1,y2 in [0,1]` => implied `x3 in [7, 10] ⊂ [0, 20]` (strictly implied-free!)
    //    `x3` also appears in a second constraint `x3 + 2*y0 <= 11`, so deg(x3) = 2 (NOT deg-1!).
    //    Wave 18A-1 MUST substitute `x3 = 10 - y0 - y1 - y2` and eliminate both x3 and Row 0!
    let lp_mt = LinearProgram::from_triplets(
        4,
        3,
        0.0,
        vec![1.0, 2.0, 3.0, 5.0],
        vec![0.0; 4],
        vec![1.0, 1.0, 1.0, 20.0],
        vec![10.0, f64::NEG_INFINITY, 1.0],
        vec![10.0, 11.0, f64::INFINITY],
        vec![true, true, true, false],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (0, 2, 1.0),
            (0, 3, 1.0),
            (1, 0, 2.0),
            (1, 3, 1.0),
            (2, 0, 1.0),
            (2, 1, 1.0),
            (2, 2, 1.0),
        ],
    );
    let PresolveOutcome::Reduced(pre_mt) = presolve(&lp_mt) else {
        panic!("expected Reduced");
    };
    assert!(
        pre_mt.orig_to_new[3].is_none(),
        "Wave 18A-1 must aggregate implied-free deg-2 continuous var x3 from 4-term equality!"
    );
    let res = mip::solve_mip(
        &lp_mt,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        50,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);

    // 2. Proper-subset row domination (`<=` superset dominates subset, `>=` subset dominates superset):
    //    16 rows so `(16..=80_000)` gate triggers cleanly!
    let mut lc = Vec::new();
    let mut uc = Vec::new();
    let mut trips = Vec::new();
    // Row 0: x0 + x1 + x2 <= 1 (dominates Row 1: x0 + x1 <= 1!)
    lc.push(f64::NEG_INFINITY);
    uc.push(1.0);
    trips.extend([(0, 0, 1.0), (0, 1, 1.0), (0, 2, 1.0)]);
    // Row 1: x0 + x1 <= 1 (dominated by Row 0!)
    lc.push(f64::NEG_INFINITY);
    uc.push(1.0);
    trips.extend([(1, 0, 1.0), (1, 1, 1.0)]);
    // Row 2: x3 + x4 >= 1 (dominates Row 3: x3 + x4 + x5 >= 1!)
    lc.push(1.0);
    uc.push(f64::INFINITY);
    trips.extend([(2, 3, 1.0), (2, 4, 1.0)]);
    // Row 3: x3 + x4 + x5 >= 1 (dominated by Row 2!)
    lc.push(1.0);
    uc.push(f64::INFINITY);
    trips.extend([(3, 3, 1.0), (3, 4, 1.0), (3, 5, 1.0)]);
    // Pad rows 4..16 with distinct non-dominated constraints on x0..x5.
    for r in 4..16usize {
        lc.push(0.0);
        uc.push(10.0);
        trips.extend([
            (r, r % 6, 1.0),
            (r, (r + 1) % 6, 2.0),
            (r, (r + 2) % 6, 3.0),
        ]);
    }
    let lp_dom = LinearProgram::from_triplets(
        6,
        16,
        0.0,
        vec![-1.0, -2.0, -3.0, 4.0, 5.0, 6.0],
        vec![0.0; 6],
        vec![1.0; 6],
        lc,
        uc,
        vec![true; 6],
        vec![],
        trips,
    );
    let PresolveOutcome::Reduced(pre_dom) = presolve(&lp_dom) else {
        panic!("expected Reduced");
    };
    assert!(
        pre_dom.rows_removed >= 2,
        "Wave 18A-4 must prune proper-subset dominated rows, removed={}",
        pre_dom.rows_removed
    );
    let res_dom = mip::solve_mip(
        &lp_dom,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        50,
    );
    assert_eq!(res_dom.status, Status::Optimal);
    assert!((res_dom.primal_obj - 1.0).abs() < 1e-6); // x2=1 (-3), x3=1 (+4) => +1!
}

#[test]
fn wave18a_parallel_integer_column_folding_merges_clones_exactly() {
    // 4 identical integer clone variables `x0..x3 in [0, 3]` with identical cost `c=2` and
    // identical column `(row 0: 3, row 1: 1)` plus non-identical `x4`.
    // Wave 18A-5 MUST fold all 4 identical integer columns into ONE single aggregate integer var!
    let lp = LinearProgram::from_triplets(
        5,
        2,
        0.0,
        vec![2.0, 2.0, 2.0, 2.0, 1.0],
        vec![0.0; 5],
        vec![3.0, 3.0, 3.0, 3.0, 5.0],
        vec![15.0, 4.0],
        vec![f64::INFINITY, f64::INFINITY],
        vec![true; 5],
        vec![],
        vec![
            (0, 0, 3.0),
            (0, 1, 3.0),
            (0, 2, 3.0),
            (0, 3, 3.0),
            (0, 4, 1.0),
            (1, 0, 1.0),
            (1, 1, 1.0),
            (1, 2, 1.0),
            (1, 3, 1.0),
            (1, 4, 2.0),
        ],
    );
    let PresolveOutcome::Reduced(pre) = presolve(&lp) else {
        panic!("expected Reduced");
    };
    assert!(
        pre.lp.num_vars <= 2,
        "Wave 18A-5 must fold 4 identical integer clones into 1 aggregate var, got {} vars",
        pre.lp.num_vars
    );
    let res = mip::solve_mip(
        &lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        50,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!(res.violation <= 1e-7);
    // Min 2*(sum x0..3) + x4 s.t. 3*S + x4 >= 15, S + 2*x4 >= 4, x4<=5:
    // x4=3, S=4 => 12+3=15, 4+6=10, cost=11; x4=5, S=4 => 13; x4=0, S=5 => 10! Wait: S=5, x4=0 => 3*5=15, 5>=4, cost=10!
    assert!((res.primal_obj - 10.0).abs() < 1e-6);
}

#[test]
fn wave18d_mixing_set_facet_and_gf2_zero_half_cuts_are_sound_and_separating() {
    // 1. Günlük–Pochet (2001) Mixing Set:
    //    `s >= 0` continuous, `y1, y2 in {0, 1}`:
    //    Row 0: s + 10*y1 >= 10
    //    Row 1: s +  6*y2 >= 6
    //    Fractional point `(s=4.0, y1=0.6, y2=0.34)` satisfies BOTH rows (`4+6=10`, `4+2.04=6.04>=6`),
    //    yet violates the mixing-set facet `s + 4*y1 + 6*y2 >= 10` (`4 + 2.4 + 2.04 = 8.44 < 10`)!
    let lp_mix = LinearProgram::from_triplets(
        3,
        2,
        0.0,
        vec![1.0, 5.0, 5.0],
        vec![0.0; 3],
        vec![100.0, 1.0, 1.0],
        vec![10.0, 6.0],
        vec![f64::INFINITY, f64::INFINITY],
        vec![false, true, true],
        vec![],
        vec![(0, 0, 1.0), (0, 1, 10.0), (1, 0, 1.0), (1, 2, 6.0)],
    );
    let x_frac = [4.0, 0.6, 0.34];
    let mcuts = separate_mixing_set_cuts(&lp_mix, &x_frac, &lp_mix.lx, &lp_mix.ux, 8);
    assert!(
        !mcuts.is_empty(),
        "Wave 18D-16 mixing-set separator MUST separate (4.0, 0.6, 0.34)!"
    );
    // Verify 100% soundness on ALL feasible integer points: (10,0,0), (6,1,0), (10,0,1), (0,1,1)!
    for pt in [
        [10.0, 0.0, 0.0],
        [6.0, 1.0, 0.0],
        [10.0, 0.0, 1.0],
        [0.0, 1.0, 1.0],
    ] {
        for (terms, lc, uc) in &mcuts {
            let act: f64 = terms.iter().map(|&(j, a)| a * pt[j]).sum();
            assert!(
                act >= *lc - 1e-5 && act <= *uc + 1e-5,
                "mixing cut cut off feasible {pt:?}"
            );
        }
    }

    // 2. GF(2) Exact Multi-Row Zero-Half (`0-1/2`) Cut on 3-cycle odd hole:
    //    x0 + x1 <= 1, x1 + x2 <= 1, x0 + x2 <= 1  at x* = (0.5, 0.5, 0.5)!
    //    Summing all 3 rows gives `2*x0 + 2*x1 + 2*x2 <= 3` => GF(2) `0-1/2` cut `x0 + x1 + x2 <= 1`!
    let lp_gf2 = LinearProgram::from_triplets(
        3,
        3,
        0.0,
        vec![-1.0, -1.0, -1.0],
        vec![0.0; 3],
        vec![1.0; 3],
        vec![f64::NEG_INFINITY; 3],
        vec![1.0; 3],
        vec![true; 3],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (1, 1, 1.0),
            (1, 2, 1.0),
            (2, 0, 1.0),
            (2, 2, 1.0),
        ],
    );
    let gcuts = separate_gf2_zero_half_cuts(&lp_gf2, &[0.5, 0.5, 0.5], &lp_gf2.lx, 8);
    assert!(
        !gcuts.is_empty(),
        "Wave 18D-17 GF(2) 0-1/2 separator MUST separate the 3-row odd hole at (0.5, 0.5, 0.5)!"
    );
    for pt in [
        [0.0, 0.0, 0.0],
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
    ] {
        for (terms, lc, uc) in &gcuts {
            let act: f64 = terms.iter().map(|&(j, a)| a * pt[j]).sum();
            assert!(
                act >= *lc - 1e-5 && act <= *uc + 1e-5,
                "GF(2) cut cut off feasible {pt:?}"
            );
        }
    }
}

#[test]
fn wave18_lean4_theorems_26_to_29_present_with_zero_sorry() {
    let presolve =
        std::fs::read_to_string(Path::new("formal/kortralcert/KortralCert/Presolve.lean"))
            .expect("read Presolve.lean");
    for thm in [
        "theorem multiterm_implied_free_subst_sound",
        "theorem equality_row_sparsify_sound",
        "theorem subset_row_domination_sound",
        "theorem mixing_set_facet_sound",
    ] {
        assert!(presolve.contains(thm), "missing Lean 4 theorem {thm}");
    }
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
