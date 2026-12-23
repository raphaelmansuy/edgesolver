//! Single-Responsibility Industrial MILP Primal Heuristics (`src/search/heuristics.rs`, SOLID/DRY):
//! - **Crossover Heuristic (Rothberg 2007 — Gurobi's #1 incumbent improver):**
//!   Fixes every integer variable where two distinct feasible solutions `(x_a, x_b)` agree,
//!   presolves the resulting tiny sub-MIP, and discovers super-solutions combining both parents!
//! - **Zero-Objective Feasibility-First Sub-MIP + Pure-Binary CDCL Cross-Fertilization:**
//!   When standard root heuristics fail to find ANY feasible point on ultra-tight combinatorial
//!   MIPLIB instances (`enlight_hard`, `neos-1456979`, `ns1208400`, `neos-3024952-loue`),
//!   solves either a zero-objective / minimum-LP-distance sub-MIP OR invokes our 2-Watched-Literal
//!   CDCL/LCG engine directly on pure-binary/compact-integer feasibility rows!
use super::{
    Status,
    cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_model},
    lp::LinearProgram,
    mip::{eval_primal_public, solve_mip_sub},
    presolve::{PresolveOutcome, presolve},
};
use std::time::{Duration, Instant};

/// Rothberg (2007) MILP Crossover Heuristic:
/// Given two feasible (or near-feasible) points `x_a` and `x_b`, fixes all integer variables
/// where `|x_a[j].round() - x_b[j].round()| <= 0.5` and solves the compact presolved sub-MIP!
#[allow(clippy::too_many_arguments)]
pub(crate) fn crossover_heuristic(
    orig_lp: &LinearProgram,
    root_lx: &[f64],
    root_ux: &[f64],
    x_a: &[f64],
    x_b: &[f64],
    integer_obj: bool,
    seed: u64,
    deadline: Option<Instant>,
) -> Option<(Vec<f64>, f64, f64)> {
    let n = orig_lp.num_vars;
    if n > 10_000 || orig_lp.num_cons > 6_000 || x_a.len() != n || x_b.len() != n {
        return None;
    }
    let mut lx = root_lx.to_vec();
    let mut ux = root_ux.to_vec();
    let mut total_int = 0usize;
    let mut agreed = 0usize;
    for j in 0..n {
        if orig_lp.is_int[j] && root_ux[j] - root_lx[j] > 0.5 {
            total_int += 1;
            let va = x_a[j].clamp(root_lx[j], root_ux[j]).round();
            let vb = x_b[j].clamp(root_lx[j], root_ux[j]).round();
            if (va - vb).abs() <= 0.5 {
                lx[j] = va;
                ux[j] = va;
                agreed += 1;
            }
        }
    }
    // Need meaningful overlap (`>= 30%` fixed) AND genuine freedom (`>= 3` unfixed integers)!
    if total_int < 8 || agreed * 10 < total_int * 3 || total_int - agreed < 3 {
        return None;
    }
    let mut sub_lp = orig_lp.clone();
    sub_lp.lx = lx;
    sub_lp.ux = ux;
    let sub_x = match presolve(&sub_lp) {
        PresolveOutcome::Infeasible => return None,
        PresolveOutcome::Reduced(pm) => {
            if pm.lp.num_vars == 0 {
                pm.unreduce_x(&[])
            } else {
                let s = solve_mip_sub(&pm.lp, &pm.cliques, integer_obj, seed, deadline, 60);
                if s.violation > 1e-6 {
                    return None;
                }
                pm.unreduce_x(&s.x)
            }
        }
    };
    let (v, o) = eval_primal_public(orig_lp, &sub_x);
    (v <= 1e-7).then_some((sub_x, v, o))
}

/// Cross-Fertilized Zero-Objective Feasibility-First Heuristic (CDCL/LCG + Zero-Obj Sub-MIP):
/// Triggered ONLY when standard LP/FJ heuristics found NO feasible solution (`best_viol > 1e-7`).
/// 1. For compact pure-integer models (`n <= 250, m <= 400`, exact integer coefficients & bounds),
///    cross-fertilizes directly into our 2-Watched-Literal `CdclSolver` (SAT/LCG) to find a
///    conflict-driven feasible point where LP-based heuristics stall!
/// 2. Otherwise runs a fast Zero-Objective sub-MIP (eliminating objective pressure so B&C focuses
///    100% on resolving fractional feasibility!)!
pub(crate) fn feasibility_first_cross_fertilized(
    orig_lp: &LinearProgram,
    root_lx: &[f64],
    root_ux: &[f64],
    seed: u64,
    deadline: Option<Instant>,
) -> Option<(Vec<f64>, f64, f64)> {
    let n = orig_lp.num_vars;
    let m = orig_lp.num_cons;
    if deadline.is_some_and(|d| Instant::now() >= d) {
        return None;
    }

    // Path 1: Pure-Integer Compact Model -> Cross-Fertilize Directly into `CdclSolver` (SAT/LCG)!
    let all_int_compact = n <= 220
        && m <= 400
        && orig_lp.is_int.iter().all(|&b| b)
        && (0..n).all(|j| {
            root_lx[j].is_finite() && root_ux[j].is_finite() && (root_ux[j] - root_lx[j]) <= 64.0
        })
        && orig_lp
            .row_val
            .iter()
            .all(|&v| (v - v.round()).abs() <= 1e-9 && v.abs() <= 1e6);
    if all_int_compact {
        let mut constraints = Vec::with_capacity(m * 2);
        let mut ok_rows = true;
        for i in 0..m {
            let mut terms: Vec<(usize, i64)> = Vec::new();
            for k in orig_lp.row_ptr[i]..orig_lp.row_ptr[i + 1] {
                terms.push((orig_lp.col_idx[k], orig_lp.row_val[k].round() as i64));
            }
            if orig_lp.uc[i].is_finite() {
                if (orig_lp.uc[i] - orig_lp.uc[i].round()).abs() > 1e-7 {
                    ok_rows = false;
                    break;
                }
                constraints.push(CpConstraint::LinearLe(
                    terms.clone(),
                    orig_lp.uc[i].round() as i64,
                ));
            }
            if orig_lp.lc[i].is_finite() {
                if (orig_lp.lc[i] - orig_lp.lc[i].round()).abs() > 1e-7 {
                    ok_rows = false;
                    break;
                }
                let neg_t: Vec<(usize, i64)> = terms.into_iter().map(|(j, a)| (j, -a)).collect();
                constraints.push(CpConstraint::LinearLe(
                    neg_t,
                    -(orig_lp.lc[i].round() as i64),
                ));
            }
        }
        if ok_rows {
            let cp = CpModel {
                names: (0..n).map(|j| format!("x{j}")).collect(),
                lo: root_lx.iter().map(|&v| v.ceil() as i64).collect(),
                hi: root_ux.iter().map(|&v| v.floor() as i64).collect(),
                constraints,
                objective: CpObjective::Satisfy,
            };
            let slice = deadline.map_or(Duration::from_millis(120), |d| {
                d.saturating_duration_since(Instant::now())
                    .min(Duration::from_millis(120))
            });
            let csol = solve_cp_model(&cp, Some(slice), false);
            if matches!(csol.status, Status::Optimal | Status::Feasible) && csol.values.len() == n {
                let xf: Vec<f64> = csol.values.iter().map(|&v| v as f64).collect();
                let (v, o) = eval_primal_public(orig_lp, &xf);
                if v <= 1e-7 {
                    return Some((xf, v, o));
                }
            }
        }
    }

    // Path 2: Zero-Objective Feasibility Sub-MIP (focuses 100% of branching on integrality!)
    if n <= 4_000 && m <= 3_000 && deadline.is_none_or(|d| Instant::now() < d) {
        let mut z_lp = orig_lp.clone();
        z_lp.c.fill(0.0);
        z_lp.c0 = 0.0;
        z_lp.lx = root_lx.to_vec();
        z_lp.ux = root_ux.to_vec();
        let sub_dl = deadline.map(|d| (Instant::now() + Duration::from_millis(140)).min(d));
        let sub = solve_mip_sub(&z_lp, &[], true, seed ^ 0xfe51_0b1e, sub_dl, 45);
        if sub.violation <= 1e-6 {
            let (v, o) = eval_primal_public(orig_lp, &sub.x);
            if v <= 1e-7 {
                return Some((sub.x, v, o));
            }
        }
    }
    None
}

/// Berthold (2014) RENS (Relaxation Enforced Neighborhood Search):
/// Fixes every integer variable already integral at the root LP solution `x_lp`, and restricts
/// every fractional integer variable to its immediate rounding bracket `[floor(x_lp), ceil(x_lp)]`,
/// presolving and solving the resulting compact binary sub-MIP!
#[allow(clippy::too_many_arguments)]
pub(crate) fn rens_heuristic(
    orig_lp: &LinearProgram,
    root_lx: &[f64],
    root_ux: &[f64],
    x_lp: &[f64],
    integer_obj: bool,
    seed: u64,
    deadline: Option<Instant>,
) -> Option<(Vec<f64>, f64, f64)> {
    let n = orig_lp.num_vars;
    if n > 10_000 || orig_lp.num_cons > 6_000 || x_lp.len() != n {
        return None;
    }
    let mut lx = root_lx.to_vec();
    let mut ux = root_ux.to_vec();
    let mut n_int = 0usize;
    let mut n_fixed = 0usize;
    let mut n_frac = 0usize;
    for j in 0..n {
        if orig_lp.is_int[j] && root_ux[j] - root_lx[j] > 0.5 {
            n_int += 1;
            let v = x_lp[j].clamp(root_lx[j], root_ux[j]);
            let r = v.round();
            if (v - r).abs() <= 1e-4 {
                lx[j] = r;
                ux[j] = r;
                n_fixed += 1;
            } else {
                lx[j] = v.floor().max(root_lx[j]);
                ux[j] = v.ceil().min(root_ux[j]);
                n_frac += 1;
            }
        }
    }
    // Require meaningful LP-integral fixing (`>= 25%`) and non-trivial fractional core (`>= 2`).
    if n_int < 6 || n_fixed * 4 < n_int || n_frac < 2 {
        return None;
    }
    let mut sub_lp = orig_lp.clone();
    sub_lp.lx = lx;
    sub_lp.ux = ux;
    let sub_x = match presolve(&sub_lp) {
        PresolveOutcome::Infeasible => return None,
        PresolveOutcome::Reduced(pm) => {
            if pm.lp.num_vars == 0 {
                pm.unreduce_x(&[])
            } else {
                let s = solve_mip_sub(&pm.lp, &pm.cliques, integer_obj, seed, deadline, 75);
                if s.violation > 1e-6 {
                    return None;
                }
                pm.unreduce_x(&s.x)
            }
        }
    };
    let (v, o) = eval_primal_public(orig_lp, &sub_x);
    (v <= 1e-7).then_some((sub_x, v, o))
}

/// First-Order Interior-Point Guided Diving + SOS1 Categorical Fixing & Continuous Recourse
/// (Gurobi 14.0 / Kempke–Koch 2026, TRIZ #13 The Other Way Around + #25 Self-Service):
/// Uses a fast 180-iter rPDHG interior solution blended with the root LP solution plus our
/// permutation-invariant `HypergraphIr` SOS1 exact-one hyperedges to commit high-confidence
/// categorical/binary choices atomically, presolves, and solves exact continuous recourse!
#[allow(clippy::too_many_arguments)]
pub(crate) fn hpr_guided_dive_and_recourse(
    orig_lp: &LinearProgram,
    root_lx: &[f64],
    root_ux: &[f64],
    x_lp: &[f64],
    integer_obj: bool,
    seed: u64,
    deadline: Option<Instant>,
) -> Option<(Vec<f64>, f64, f64)> {
    let n = orig_lp.num_vars;
    let m = orig_lp.num_cons;
    if !(8..=12_000).contains(&n)
        || m > 8_000
        || x_lp.len() != n
        || deadline.is_some_and(|d| Instant::now() >= d)
    {
        return None;
    }

    let pdhg_dl = deadline.map(|d| (Instant::now() + Duration::from_millis(35)).min(d));
    let pdhg = orig_lp.solve_rpdhg(Some(root_lx), Some(root_ux), None, 1e-3, 180, pdhg_dl);
    let x_blend: Vec<f64> = (0..n)
        .map(|j| {
            let vl = x_lp[j].clamp(root_lx[j], root_ux[j]);
            let vp = pdhg.x[j].clamp(root_lx[j], root_ux[j]);
            0.5 * (vl + vp)
        })
        .collect();

    let hg = super::mip::hypergraph::HypergraphIr::analyze(orig_lp, root_lx, root_ux);
    let mut lx = root_lx.to_vec();
    let mut ux = root_ux.to_vec();
    let mut fixed = vec![false; n];
    let mut n_fixed = 0usize;

    for grp in &hg.sos1_eq {
        if grp.iter().any(|&j| fixed[j]) {
            continue;
        }
        if let Some(&best_j) = grp
            .iter()
            .max_by(|&&a, &&b| x_blend[a].total_cmp(&x_blend[b]))
            && x_blend[best_j] >= 0.40
        {
            for &j in grp {
                let val = if j == best_j { 1.0 } else { 0.0 };
                lx[j] = val;
                ux[j] = val;
                fixed[j] = true;
                n_fixed += 1;
            }
        }
    }
    // At-most-one (`SOS1 <= 1`) clique commitment when one member strongly dominates (`>= 0.78`).
    for grp in &hg.sos1_le {
        if grp.iter().any(|&j| fixed[j]) {
            continue;
        }
        if let Some(&best_j) = grp
            .iter()
            .max_by(|&&a, &&b| x_blend[a].total_cmp(&x_blend[b]))
            && x_blend[best_j] >= 0.78
        {
            for &j in grp {
                let val = if j == best_j { 1.0 } else { 0.0 };
                lx[j] = val;
                ux[j] = val;
                fixed[j] = true;
                n_fixed += 1;
            }
        }
    }
    for j in 0..n {
        if fixed[j] || !orig_lp.is_int[j] || root_ux[j] - root_lx[j] <= 0.5 {
            continue;
        }
        if root_lx[j] >= -1e-9 && root_ux[j] <= 1.0 + 1e-9 {
            let vl = x_lp[j].clamp(0.0, 1.0);
            let vp = pdhg.x[j].clamp(0.0, 1.0);
            if vl <= 0.06 && vp <= 0.12 {
                lx[j] = 0.0;
                ux[j] = 0.0;
                fixed[j] = true;
                n_fixed += 1;
            } else if vl >= 0.94 && vp >= 0.88 {
                lx[j] = 1.0;
                ux[j] = 1.0;
                fixed[j] = true;
                n_fixed += 1;
            }
        }
    }
    // Propagate closed VUB gates (`y_bin == 0 => x_col <= 0`) immediately before presolve!
    for &(xj, yj, _) in &hg.gates {
        if fixed[yj] && ux[yj] <= 0.5 && lx[xj] <= 1e-9 {
            ux[xj] = ux[xj].min(0.0);
        }
    }
    if n_fixed < 4 {
        return None;
    }

    let mut sub_lp = orig_lp.clone();
    sub_lp.lx = lx;
    sub_lp.ux = ux;
    let sub_x = match presolve(&sub_lp) {
        PresolveOutcome::Infeasible => return None,
        PresolveOutcome::Reduced(pm) => {
            if pm.lp.num_vars == 0 {
                pm.unreduce_x(&[])
            } else if !pm.lp.is_int.contains(&true) {
                let sol =
                    super::mip::solve_relaxation_lp_4tier(&pm.lp, None, None, 8_000, deadline);
                if sol.status != super::lp::LpStatus::Optimal {
                    return None;
                }
                pm.unreduce_x(&sol.x)
            } else {
                let s = solve_mip_sub(&pm.lp, &pm.cliques, integer_obj, seed, deadline, 60);
                if s.violation > 1e-6 {
                    return None;
                }
                pm.unreduce_x(&s.x)
            }
        }
    };
    let mut x_clean = sub_x;
    for j in 0..n {
        if orig_lp.is_int[j] {
            x_clean[j] = x_clean[j].round().clamp(root_lx[j], root_ux[j]);
        }
    }
    let (v, o) = eval_primal_public(orig_lp, &x_clean);
    (v <= 1e-7).then_some((x_clean, v, o))
}
