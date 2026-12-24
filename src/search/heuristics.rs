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
use crate::time::{Duration, Instant};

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

/// Wave 9A — Wallace (2010) ZI-Round + Continuous Slack-Freeing Shifting (HiGHS `Z` + `I`):
/// Strictly O(nnz) per pass, zero LP solves, scales cleanly up to `n = 250_000`!
/// Starts from a continuous relaxation point `root_x`, maintains exact feasible row activities,
/// iteratively snaps/shifts fractional integer variables inside exact feasible slack intervals,
/// frees blocking slacks via continuous shifting, and polishes continuous costs at zero violation!
pub(crate) fn zi_round_and_shift(
    lp: &LinearProgram,
    root_lx: &[f64],
    root_ux: &[f64],
    root_x: &[f64],
    deadline: Option<Instant>,
) -> Option<(Vec<f64>, f64, f64)> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n == 0 || m == 0 || n > 250_000 || m > 400_000 || root_x.len() < n {
        return None;
    }

    let mut x: Vec<f64> = (0..n)
        .map(|j| root_x[j].clamp(root_lx[j], root_ux[j]))
        .collect();
    let mut act = vec![0.0f64; m];
    lp.mul_a(&x, &mut act);

    // Require starting continuous relaxation to be nearly primal-feasible (otherwise ZI slacks are invalid).
    let mut max_row_viol = 0.0f64;
    for (i, &ai) in act.iter().enumerate().take(m) {
        if lp.lc[i].is_finite() && ai < lp.lc[i] {
            max_row_viol = max_row_viol.max(lp.lc[i] - ai);
        }
        if lp.uc[i].is_finite() && ai > lp.uc[i] {
            max_row_viol = max_row_viol.max(ai - lp.uc[i]);
        }
    }
    if max_row_viol > 1e-4 {
        return None;
    }

    // Helper: compute exact maximum feasible `(max_dn, max_up)` shift for variable `j` preserving ALL row bounds.
    let feasible_shift_range = |j: usize, xj: f64, act: &[f64]| -> (f64, f64) {
        let mut max_dn = if root_lx[j].is_finite() {
            (xj - root_lx[j]).max(0.0)
        } else {
            1e9
        };
        let mut max_up = if root_ux[j].is_finite() {
            (root_ux[j] - xj).max(0.0)
        } else {
            1e9
        };
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            let r = lp.row_idx[k];
            let a = lp.col_val[k];
            if a.abs() <= 1e-12 {
                continue;
            }
            let s_lo = if lp.lc[r].is_finite() {
                (act[r] - lp.lc[r]).max(0.0)
            } else {
                f64::INFINITY
            };
            let s_hi = if lp.uc[r].is_finite() {
                (lp.uc[r] - act[r]).max(0.0)
            } else {
                f64::INFINITY
            };
            if a > 0.0 {
                max_dn = max_dn.min(s_lo / a);
                max_up = max_up.min(s_hi / a);
            } else {
                let na = -a;
                max_dn = max_dn.min(s_hi / na);
                max_up = max_up.min(s_lo / na);
            }
            if max_dn <= 1e-12 && max_up <= 1e-12 {
                break;
            }
        }
        (max_dn.max(0.0), max_up.max(0.0))
    };

    let apply_shift = |j: usize, dx: f64, x: &mut [f64], act: &mut [f64]| {
        x[j] += dx;
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            act[lp.row_idx[k]] += lp.col_val[k] * dx;
        }
    };

    let mut frac_ints: Vec<(f64, usize)> = Vec::new();
    let mut tight_rows: Vec<usize> = Vec::new();

    for pass in 0..8usize {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        frac_ints.clear();
        for (j, &xj) in x.iter().enumerate().take(n) {
            if lp.is_int[j] {
                let f = xj - xj.floor();
                if f > 1e-6 && f < 1.0 - 1e-6 {
                    frac_ints.push((f.min(1.0 - f), j));
                }
            }
        }
        if frac_ints.is_empty() {
            break;
        }
        frac_ints.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let mut moved = false;
        tight_rows.clear();
        for &(_, j) in &frac_ints {
            let xj = x[j];
            let f = xj - xj.floor();
            if f <= 1e-6 || f >= 1.0 - 1e-6 {
                continue;
            }
            let (max_dn, max_up) = feasible_shift_range(j, xj, &act);
            let can_dn = max_dn + 1e-9 >= f;
            let can_up = max_up + 1e-9 >= 1.0 - f;
            let dx = if can_dn && can_up {
                if lp.c[j] > 1e-12 {
                    -f
                } else if lp.c[j] < -1e-12 {
                    1.0 - f
                } else if f <= 0.5 {
                    -f
                } else {
                    1.0 - f
                }
            } else if can_dn {
                -f
            } else if can_up {
                1.0 - f
            } else {
                let p_dn = if f > 1e-9 { max_dn / f } else { 0.0 };
                let p_up = if 1.0 - f > 1e-9 {
                    max_up / (1.0 - f)
                } else {
                    0.0
                };
                if p_dn >= p_up && max_dn > 1e-6 {
                    -(0.5 * max_dn)
                } else if max_up > 1e-6 {
                    0.5 * max_up
                } else {
                    if tight_rows.len() < 128 {
                        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                            let r = lp.row_idx[k];
                            let s_lo = if lp.lc[r].is_finite() {
                                (act[r] - lp.lc[r]).abs()
                            } else {
                                f64::INFINITY
                            };
                            let s_hi = if lp.uc[r].is_finite() {
                                (lp.uc[r] - act[r]).abs()
                            } else {
                                f64::INFINITY
                            };
                            if s_lo.min(s_hi) <= 1e-5 {
                                tight_rows.push(r);
                            }
                        }
                    }
                    0.0
                }
            };
            if dx.abs() > 1e-12 {
                apply_shift(j, dx, &mut x, &mut act);
                moved = true;
            }
        }

        // Step 2: Continuous Slack-Freeing Shifting (`I`) on tight rows blocking fractional integers!
        if !tight_rows.is_empty() && pass < 6 {
            tight_rows.sort_unstable();
            tight_rows.dedup();
            for &r in tight_rows.iter().take(64) {
                let tight_lo = lp.lc[r].is_finite() && (act[r] - lp.lc[r]).abs() <= 1e-5;
                let tight_hi = lp.uc[r].is_finite() && (lp.uc[r] - act[r]).abs() <= 1e-5;
                if tight_lo && tight_hi {
                    continue;
                }
                let want_inc_act = tight_lo;
                for k in lp.row_ptr[r]..lp.row_ptr[r + 1] {
                    let j = lp.col_idx[k];
                    if lp.is_int[j] {
                        continue;
                    }
                    let a = lp.row_val[k];
                    if a.abs() <= 1e-12 {
                        continue;
                    }
                    let (max_dn, max_up) = feasible_shift_range(j, x[j], &act);
                    let want_up = (want_inc_act && a > 0.0) || (!want_inc_act && a < 0.0);
                    let step = if want_up && max_up > 1e-6 {
                        0.5 * max_up.min(1.0)
                    } else if !want_up && max_dn > 1e-6 {
                        -(0.5 * max_dn.min(1.0))
                    } else {
                        0.0
                    };
                    if step.abs() > 1e-12 {
                        apply_shift(j, step, &mut x, &mut act);
                        moved = true;
                        break;
                    }
                }
            }
        }

        if !moved {
            break;
        }
    }

    // Check if all integer variables snapped cleanly to integers!
    let mut all_int = true;
    for j in 0..n {
        if lp.is_int[j] {
            let rv = x[j].round().clamp(root_lx[j], root_ux[j]);
            if (x[j] - rv).abs() > 1e-5 {
                all_int = false;
                break;
            }
            let dx = rv - x[j];
            if dx.abs() > 1e-15 {
                apply_shift(j, dx, &mut x, &mut act);
            }
        }
    }
    if !all_int {
        return None;
    }

    // Step 3: Exact Cost-Improving Continuous Polish (zero violation, 2 passes)!
    for _ in 0..2 {
        let mut improved = false;
        for j in 0..n {
            if lp.is_int[j] || lp.c[j].abs() <= 1e-12 {
                continue;
            }
            let (max_dn, max_up) = feasible_shift_range(j, x[j], &act);
            let dx = if lp.c[j] > 0.0 && max_dn > 1e-9 {
                -max_dn
            } else if lp.c[j] < 0.0 && max_up > 1e-9 {
                max_up
            } else {
                0.0
            };
            if dx.abs() > 1e-12 {
                apply_shift(j, dx, &mut x, &mut act);
                improved = true;
            }
        }
        if !improved {
            break;
        }
    }

    let (v, o) = eval_primal_public(lp, &x);
    (v <= 1e-7).then_some((x, v, o))
}

/// Wave 18F-24 — Objective Feasibility Pump 2.0 with FBBT Constraint Propagation & Cycle Perturbation
/// (Fischetti & Salvagnin 2009; Achterberg & Berthold 2007 — Gurobi / SCIP 10.1 / HiGHS):
/// For hard-feasibility MILPs where no incumbent exists yet (`best_viol > 1e-7`), alternates:
///   1. FBBT-propagated rounding (fixing rounded integers one by one while propagating row activities
///      so subsequent integers never round into immediate infeasibility!),
///   2. Hash-table cycle detection + deterministic fractional-priority bit-flip perturbation,
///   3. Warm-started Sparse Dual Simplex L1-distance projection LP blended with decaying original
///      objective `(1 - alpha) * ||x_I - x_tilde_I||_1 + alpha * (c / ||c||)^T x`.
///
/// Strictly verifies every candidate via `eval_primal_public(lp, &x)` (`viol <= 1e-7`)!
#[allow(clippy::too_many_arguments)]
pub(crate) fn feasibility_pump_2(
    lp: &LinearProgram,
    root_lx: &[f64],
    root_ux: &[f64],
    x_root: &[f64],
    seed: u64,
    deadline: Option<Instant>,
) -> Option<(Vec<f64>, f64, f64)> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n == 0 || m == 0 || m > 6_000 || n > 12_000 || x_root.len() != n {
        return None;
    }
    let bin_vars: Vec<usize> = (0..n)
        .filter(|&j| {
            lp.is_int[j]
                && root_lx[j] >= -1e-9
                && root_ux[j] <= 1.0 + 1e-9
                && root_ux[j] - root_lx[j] > 0.5
        })
        .collect();
    if bin_vars.is_empty() {
        return None;
    }

    let c_norm = lp.c.iter().map(|v| v * v).sum::<f64>().sqrt().max(1.0);
    let mut x_cur = x_root.to_vec();
    let mut seen_hashes: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let mut rng = seed ^ 0x4650_3230_5f53_4545;
    let mut next_u64 = || -> u64 {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        rng
    };

    let mut pump_lp = lp.clone();
    let mut warm_basis = None;
    let mut x_tilde = vec![0.0; n];
    let mut p_lx = vec![0.0; n];
    let mut p_ux = vec![0.0; n];
    let mut order: Vec<(f64, usize)> = Vec::with_capacity(n);

    for round in 0..10usize {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        // Step 1: FBBT-Propagated Rounding (FP 2.0) — sort integer vars by ascending fractionality!
        p_lx.copy_from_slice(root_lx);
        p_ux.copy_from_slice(root_ux);
        order.clear();
        for j in 0..n {
            if lp.is_int[j] && p_ux[j] - p_lx[j] > 0.5 {
                let rv = x_cur[j].round().clamp(p_lx[j], p_ux[j]);
                order.push(((x_cur[j] - rv).abs(), j));
            }
        }
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));

        let mut propagated_ok = true;
        for &(_, j) in &order {
            if p_ux[j] - p_lx[j] <= 0.5 {
                continue;
            }
            let rv = x_cur[j].round().clamp(p_lx[j], p_ux[j]);
            p_lx[j] = rv;
            p_ux[j] = rv;
            // Lightweight local 1-hop FBBT propagation on rows touching `j`!
            if lp.col_ptr[j + 1] - lp.col_ptr[j] <= 32 {
                for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                    let r = lp.row_idx[k];
                    let rs = lp.row_ptr[r];
                    let re = lp.row_ptr[r + 1];
                    if re - rs > 32 {
                        continue;
                    }
                    let mut min_a = 0.0;
                    let mut max_a = 0.0;
                    let mut min_inf = 0usize;
                    let mut max_inf = 0usize;
                    for t in rs..re {
                        let jj = lp.col_idx[t];
                        let a = lp.row_val[t];
                        let (lo_t, hi_t) = if a > 0.0 {
                            (a * p_lx[jj], a * p_ux[jj])
                        } else {
                            (a * p_ux[jj], a * p_lx[jj])
                        };
                        if lo_t.is_finite() {
                            min_a += lo_t;
                        } else {
                            min_inf += 1;
                        }
                        if hi_t.is_finite() {
                            max_a += hi_t;
                        } else {
                            max_inf += 1;
                        }
                    }
                    if (min_inf == 0 && lp.uc[r].is_finite() && min_a > lp.uc[r] + 1e-6)
                        || (max_inf == 0 && lp.lc[r].is_finite() && max_a < lp.lc[r] - 1e-6)
                    {
                        propagated_ok = false;
                        break;
                    }
                    for t in rs..re {
                        let jj = lp.col_idx[t];
                        if !lp.is_int[jj] || p_ux[jj] - p_lx[jj] <= 0.5 {
                            continue;
                        }
                        let a = lp.row_val[t];
                        if a.abs() <= 1e-9 {
                            continue;
                        }
                        if lp.uc[r].is_finite() {
                            let c_t = if a > 0.0 { a * p_lx[jj] } else { a * p_ux[jj] };
                            if min_inf == usize::from(!c_t.is_finite()) {
                                let rhs =
                                    lp.uc[r] - (min_a - if c_t.is_finite() { c_t } else { 0.0 });
                                if a > 0.0 {
                                    p_ux[jj] = p_ux[jj].min((rhs / a + 1e-7).floor());
                                } else {
                                    p_lx[jj] = p_lx[jj].max((rhs / a - 1e-7).ceil());
                                }
                            }
                        }
                        if lp.lc[r].is_finite() {
                            let c_t = if a > 0.0 { a * p_ux[jj] } else { a * p_lx[jj] };
                            if max_inf == usize::from(!c_t.is_finite()) {
                                let rhs =
                                    lp.lc[r] - (max_a - if c_t.is_finite() { c_t } else { 0.0 });
                                if a > 0.0 {
                                    p_lx[jj] = p_lx[jj].max((rhs / a - 1e-7).ceil());
                                } else {
                                    p_ux[jj] = p_ux[jj].min((rhs / a + 1e-7).floor());
                                }
                            }
                        }
                        if p_lx[jj] > p_ux[jj] + 1e-7 {
                            propagated_ok = false;
                            break;
                        }
                    }
                    if !propagated_ok {
                        break;
                    }
                }
            }
            if !propagated_ok {
                break;
            }
        }

        // Build `x_tilde` from propagated integer assignment (or direct rounding if propagation conflicted).
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for j in 0..n {
            if lp.is_int[j] {
                let v = if propagated_ok && p_ux[j] - p_lx[j] <= 0.5 {
                    p_lx[j].round()
                } else {
                    x_cur[j].round().clamp(root_lx[j], root_ux[j])
                };
                x_tilde[j] = v;
                h = h.wrapping_mul(0x0100_0000_01b3) ^ (v as i64 as u64);
            } else {
                x_tilde[j] = x_cur[j].clamp(root_lx[j], root_ux[j]);
            }
        }

        // Quick feasibility check on `x_tilde` (and continuous recourse LP if pure integers are feasible!).
        let (v0, o0) = eval_primal_public(lp, &x_tilde);
        if v0 <= 1e-7 {
            return Some((x_tilde, v0, o0));
        }
        if propagated_ok
            && lp.is_int.contains(&false)
            && deadline.is_none_or(|d| Instant::now() < d)
            && let Some(sr) = super::sparse_simplex::solve_sparse_dual_simplex(
                lp,
                Some(&p_lx),
                Some(&p_ux),
                None,
                1_500,
                false,
                deadline,
            )
            && sr.sol.status == super::lp::LpStatus::Optimal
        {
            let (vc, oc) = eval_primal_public(lp, &sr.sol.x);
            if vc <= 1e-7 {
                return Some((sr.sol.x, vc, oc));
            }
        }

        // Step 2: Cycle Detection + Perturbation (flip top-T fractional binaries on cycle!).
        if !seen_hashes.insert(h) {
            let mut fracs: Vec<(f64, usize)> = bin_vars
                .iter()
                .map(|&j| {
                    let frac = (x_cur[j] - x_tilde[j]).abs();
                    let jitter = ((next_u64() & 0xffff) as f64) * 1e-6;
                    (frac + jitter, j)
                })
                .collect();
            fracs.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
            let flip_n = (bin_vars.len() / 10).clamp(4, 32).min(fracs.len());
            for &(_, j) in fracs.iter().take(flip_n) {
                x_tilde[j] = 1.0 - x_tilde[j];
            }
        }

        // Step 3: Solve Objective-Blended L1 Distance Projection LP via Warm-Started Dual Simplex!
        let alpha = 0.4 * 0.65_f64.powi(round as i32);
        let beta = 1.0 - alpha;
        for j in 0..n {
            let mut cj = alpha * (lp.c[j] / c_norm);
            if lp.is_int[j] && root_lx[j] >= -1e-9 && root_ux[j] <= 1.0 + 1e-9 {
                cj += if x_tilde[j] < 0.5 { beta } else { -beta };
            }
            pump_lp.c[j] = cj;
        }
        let Some(sr) = super::sparse_simplex::solve_sparse_dual_simplex(
            &pump_lp,
            Some(root_lx),
            Some(root_ux),
            warm_basis.as_ref(),
            1_200,
            false,
            deadline,
        ) else {
            break;
        };
        if sr.sol.status != super::lp::LpStatus::Optimal {
            break;
        }
        warm_basis = sr.basis;
        x_cur = sr.sol.x;
        let (vp, op) = eval_primal_public(lp, &x_cur);
        if vp <= 1e-7 {
            return Some((x_cur, vp, op));
        }
    }
    None
}
