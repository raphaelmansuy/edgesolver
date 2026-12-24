//! Megiddo–Bixby–Saltzman Primal-Dual Simplex Crossover from Sparse LDL^T IPM Analytic Center!
//!
//! Converts an interior-point optimal solution `(x*, y*)` sitting at the analytic center of a
//! degenerate optimal face into an EXACT nonsingular vertex `BasisState` (`B x_B + N x_N = 0`):
//!   1. Optimal-partition identification via Megiddo–Tapia complementarity ratios
//!   2. Interiority-prioritized Crash Basis construction reusing `SparseBasis` (Markowitz-LU)
//!   3. Superbasic Primal Push (Harris ratio test + Product-Form Eta pivots) eliminating all
//!      interior nonbasic variables while preserving exact feasibility & optimal objective
//!   4. Warm-started Sparse Dual Simplex polish (0 to ~few cleanup pivots) producing a certified
//!      vertex basis ready for O(1)-pivot MILP B&B warm-starts and exact Sparse BTRAN GMI cuts!
use super::{
    lp::{LinearProgram, LpSolution, LpStatus},
    simplex::{BasisState, SimplexResult, VarStatus},
    sparse_simplex::{SparseBasis, solve_sparse_dual_simplex},
};
use crate::time::Instant;

#[inline]
fn nearest_bound_status(lo: f64, hi: f64, val: f64) -> VarStatus {
    if hi.is_finite() && (!lo.is_finite() || (hi - val) < (val - lo)) {
        VarStatus::AtHi
    } else {
        VarStatus::AtLo
    }
}

/// Convert an IPM optimal solution into a certified basic vertex solution (`SimplexResult`)
/// complete with `BasisState` and optional Sparse BTRAN GMI cuts!
pub fn ipm_crossover_to_basis(
    lp: &LinearProgram,
    lx_override: Option<&[f64]>,
    ux_override: Option<&[f64]>,
    ipm_sol: &LpSolution,
    want_gmi: bool,
    deadline: Option<Instant>,
) -> Option<SimplexResult> {
    attempt(lp, lx_override, ux_override, ipm_sol, want_gmi, deadline)
        .filter(|sr| matches!(sr.sol.status, LpStatus::Optimal | LpStatus::Infeasible))
}

// Internal callers can also salvage a certified bound without a basis.
pub(super) fn attempt(
    lp: &LinearProgram,
    lx_override: Option<&[f64]>,
    ux_override: Option<&[f64]>,
    ipm_sol: &LpSolution,
    want_gmi: bool,
    deadline: Option<Instant>,
) -> Option<SimplexResult> {
    let m = lp.num_cons;
    let n = lp.num_vars;
    if m == 0 || n == 0 || ipm_sol.x.len() < n || ipm_sol.y.len() < m {
        return None;
    }
    let lx_in = lx_override.unwrap_or(&lp.lx);
    let ux_in = ux_override.unwrap_or(&lp.ux);
    let total = n + m;

    // 1. Assemble unified structural [0..n) + logical [n..n+m) primal values `x_val`, bounds `[lo, hi]`,
    //    and dual reduced costs `rc` under standard form `A x - s = 0` (`s = A x in [lc, uc]`).
    let mut lo = vec![0.0; total];
    let mut hi = vec![0.0; total];
    let mut x_val = vec![0.0; total];
    let mut rc = vec![0.0; total];

    for j in 0..n {
        lo[j] = lx_in[j];
        hi[j] = ux_in[j];
        x_val[j] = ipm_sol.x[j].clamp(lo[j], hi[j]);
        let mut aty = 0.0;
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            aty += lp.col_val[k] * ipm_sol.y[lp.row_idx[k]];
        }
        // In IPM sign convention: `c - A^T y` is the reduced cost (`y` is dual of `Ax >= lc / <= uc`).
        rc[j] = lp.c[j] - aty;
    }
    for i in 0..m {
        lo[n + i] = lp.lc[i];
        hi[n + i] = lp.uc[i];
        let mut ax = 0.0;
        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
            ax += lp.row_val[k] * x_val[lp.col_idx[k]];
        }
        x_val[n + i] = ax.clamp(lo[n + i], hi[n + i]);
        rc[n + i] = ipm_sol.y[i];
    }

    // 2. Megiddo–Tapia interiority scoring: rank variables strictly inside `(lo, hi)` first!
    let mut interior_score = vec![0.0f64; total];
    let mut is_interior = vec![false; total];
    for v in 0..total {
        let dl = if lo[v].is_finite() {
            (x_val[v] - lo[v]).max(0.0)
        } else {
            1e6
        };
        let du = if hi[v].is_finite() {
            (hi[v] - x_val[v]).max(0.0)
        } else {
            1e6
        };
        let dist = dl.min(du);
        let tol = 1e-6 * (1.0 + x_val[v].abs());
        if dist > tol && (hi[v] - lo[v]) > 1e-9 {
            is_interior[v] = true;
            interior_score[v] = dist / (1.0 + rc[v].abs());
        }
    }

    // 3. Interiority-Prioritized Crash Basis Construction (starting from logical `B = -I_m`)!
    //    Replace tight/equality logical slacks with strictly-interior structural columns first.
    let mut basis: Vec<usize> = (0..m).map(|i| n + i).collect();
    let mut status: Vec<VarStatus> = vec![VarStatus::AtLo; total];
    for v in 0..n {
        status[v] = nearest_bound_status(lo[v], hi[v], x_val[v]);
    }
    for i in 0..m {
        status[n + i] = VarStatus::Basic(i);
    }

    // Rank structural columns by descending interiority score (most interior = strongest basis candidates).
    let mut cand_cols: Vec<usize> = (0..n).filter(|&j| interior_score[j] > 1e-8).collect();
    cand_cols.sort_unstable_by(|&a, &b| interior_score[b].total_cmp(&interior_score[a]));

    // Greedy crash pass: match interior structural columns to tight/less-interior logical rows!
    let mut row_claimed = vec![false; m];
    for &j in &cand_cols {
        let mut best_r = usize::MAX;
        let mut best_key = -1.0f64;
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            let r = lp.row_idx[k];
            if row_claimed[r] {
                continue;
            }
            let av = lp.col_val[k].abs();
            if av < 1e-6 {
                continue;
            }
            // Strongly prefer replacing equality/tight slacks (`!is_interior[n+r]`) with large pivot!
            let slack_bonus = if (hi[n + r] - lo[n + r]).abs() <= 1e-9 {
                100.0
            } else if !is_interior[n + r] {
                20.0
            } else if interior_score[j] > interior_score[n + r] {
                2.0
            } else {
                0.0
            };
            if slack_bonus > 0.0 {
                let key = slack_bonus * av.min(1e3);
                if key > best_key {
                    best_key = key;
                    best_r = r;
                }
            }
        }
        if best_r != usize::MAX {
            row_claimed[best_r] = true;
            let old_s = n + best_r;
            basis[best_r] = j;
            status[j] = VarStatus::Basic(best_r);
            status[old_s] = nearest_bound_status(lo[old_s], hi[old_s], x_val[old_s]);
        }
    }

    // Factorize crash basis; if singular or deadline-aborted on dense fill-in, fall back safely
    // to incremental pivot-checked crash starting from logical `B = -I_m`!
    let mut lu = if let Some(fac) = SparseBasis::factorize_with_deadline(lp, &basis, deadline) {
        fac
    } else if deadline.is_some_and(|d| Instant::now() >= d) {
        return None;
    } else {
        for i in 0..m {
            basis[i] = n + i;
            status[n + i] = VarStatus::Basic(i);
        }
        for j in 0..n {
            status[j] = nearest_bound_status(lo[j], hi[j], x_val[j]);
        }
        let mut fac = SparseBasis::logical(m);
        let mut a_col = vec![0.0; m];
        let mut work = vec![0.0; m];
        let mut u = vec![0.0; m];
        let max_inc = cand_cols.len().min(m);
        for &j in cand_cols.iter().take(max_inc) {
            if deadline.is_some_and(|d| Instant::now() >= d) {
                break;
            }
            a_col.fill(0.0);
            for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                a_col[lp.row_idx[k]] = lp.col_val[k];
            }
            fac.ftran(&a_col, &mut work, &mut u);
            let mut piv_r = usize::MAX;
            let mut piv_score = 1e-4f64;
            for r in 0..m {
                if basis[r] >= n && u[r].abs() > piv_score {
                    let s_id = basis[r];
                    let w = if !is_interior[s_id] { 10.0 } else { 1.0 };
                    if u[r].abs() * w > piv_score {
                        piv_score = u[r].abs() * w;
                        piv_r = r;
                    }
                }
            }
            if piv_r != usize::MAX {
                let old_s = basis[piv_r];
                basis[piv_r] = j;
                status[j] = VarStatus::Basic(piv_r);
                status[old_s] = if lo[old_s].is_finite()
                    && (!hi[old_s].is_finite()
                        || (x_val[old_s] - lo[old_s]) <= (hi[old_s] - x_val[old_s]))
                {
                    VarStatus::AtLo
                } else {
                    VarStatus::AtHi
                };
                fac.push_eta(piv_r, &u);
                if fac.etas.len() >= 64
                    && let Some(fresh) = SparseBasis::factorize_with_deadline(lp, &basis, deadline)
                {
                    fac = fresh;
                }
            }
        }
        if !fac.etas.is_empty()
            && let Some(fresh) = SparseBasis::factorize_with_deadline(lp, &basis, deadline)
        {
            fac = fresh;
        }
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        fac
    };

    // 4. Superbasic Primal Push (Megiddo 1991): eliminate every remaining nonbasic interior variable
    //    while maintaining `B x_B + N x_N = 0` and staying on the optimal face!
    let mut superbasics: Vec<usize> = (0..total)
        .filter(|&v| !matches!(status[v], VarStatus::Basic(_)) && is_interior[v])
        .collect();
    // Snap all non-interior nonbasic variables cleanly to their exact active bound.
    for v in 0..total {
        if !matches!(status[v], VarStatus::Basic(_)) && !is_interior[v] {
            x_val[v] = match status[v] {
                VarStatus::AtLo if lo[v].is_finite() => lo[v],
                VarStatus::AtHi if hi[v].is_finite() => hi[v],
                _ => x_val[v],
            };
        }
    }

    // Recompute exact basic values `x_b = -B^{-1} (N x_N)` so `A x - s = 0` holds to machine precision!
    let mut rhs = vec![0.0; m];
    let mut work = vec![0.0; m];
    let mut x_b = vec![0.0; m];
    let recompute_xb = |status: &[VarStatus],
                        x_val: &[f64],
                        lu: &SparseBasis,
                        rhs: &mut [f64],
                        work: &mut [f64],
                        x_b: &mut [f64]| {
        rhs.fill(0.0);
        for (j, &st) in status.iter().enumerate().take(n) {
            if !matches!(st, VarStatus::Basic(_)) {
                let xv = x_val[j];
                if xv != 0.0 {
                    for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                        rhs[lp.row_idx[k]] -= lp.col_val[k] * xv;
                    }
                }
            }
        }
        for i in 0..m {
            if !matches!(status[n + i], VarStatus::Basic(_)) {
                rhs[i] += x_val[n + i];
            }
        }
        lu.ftran(rhs, work, x_b);
    };
    recompute_xb(&status, &x_val, &lu, &mut rhs, &mut work, &mut x_b);
    for (r, &bv) in basis.iter().enumerate() {
        x_val[bv] = x_b[r];
    }

    let mut a_q = vec![0.0; m];
    let mut u = vec![0.0; m];
    // Push superbasics with smallest interiority first (quickest boundary hits!).
    superbasics.sort_unstable_by(|&a, &b| interior_score[a].total_cmp(&interior_score[b]));

    let mut push_pivots = 0usize;
    let max_push_pivots = (4 * m).clamp(500, 12_000);
    for q in superbasics {
        if push_pivots >= max_push_pivots || deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        if matches!(status[q], VarStatus::Basic(_)) {
            continue;
        }
        // Choose push direction toward nearest finite bound (preferring non-degrading reduced cost).
        let can_lo = lo[q].is_finite();
        let can_hi = hi[q].is_finite();
        if !can_lo && !can_hi {
            continue;
        }
        let dir = if can_lo && can_hi {
            if rc[q] > 1e-7 {
                -1.0
            } else if rc[q] < -1e-7 {
                1.0
            } else if (x_val[q] - lo[q]) <= (hi[q] - x_val[q]) {
                -1.0
            } else {
                1.0
            }
        } else if can_lo {
            -1.0
        } else {
            1.0
        };
        let target_bnd = if dir < 0.0 { lo[q] } else { hi[q] };
        let max_step = (target_bnd - x_val[q]).abs();
        if max_step <= 1e-11 {
            x_val[q] = target_bnd;
            status[q] = if dir < 0.0 {
                VarStatus::AtLo
            } else {
                VarStatus::AtHi
            };
            continue;
        }

        // Solve `B u = a_q`; then `d_B = -dir * u`!
        a_q.fill(0.0);
        if q < n {
            for k in lp.col_ptr[q]..lp.col_ptr[q + 1] {
                a_q[lp.row_idx[k]] = lp.col_val[k];
            }
        } else {
            a_q[q - n] = -1.0;
        }
        lu.ftran(&a_q, &mut work, &mut u);

        // Harris ratio test over basic variables `x_b[r] + alpha * (-dir * u[r]) in [lo[bv], hi[bv]]`!
        let mut alpha = max_step;
        let mut leave_r = usize::MAX;
        let mut leave_to_hi = false;
        let mut best_piv = 0.0f64;

        for (r, &bv) in basis.iter().enumerate() {
            let db = -dir * u[r];
            if db.abs() <= 1e-10 {
                continue;
            }
            let (bound_step, to_hi) = if db < 0.0 && lo[bv].is_finite() {
                (((x_b[r] - lo[bv]).max(0.0)) / (-db), false)
            } else if db > 0.0 && hi[bv].is_finite() {
                (((hi[bv] - x_b[r]).max(0.0)) / db, true)
            } else {
                continue;
            };
            if bound_step < alpha - 1e-10
                || ((bound_step - alpha).abs() <= 1e-10 && u[r].abs() > best_piv)
            {
                alpha = bound_step;
                leave_r = r;
                leave_to_hi = to_hi;
                best_piv = u[r].abs();
            }
        }

        // Advance `x_val[q]` and `x_b` by `alpha`!
        if alpha > 0.0 {
            x_val[q] += dir * alpha;
            for (r, &bv) in basis.iter().enumerate() {
                x_b[r] += alpha * (-dir * u[r]);
                x_val[bv] = x_b[r];
            }
        }

        if leave_r == usize::MAX || (x_val[q] - target_bnd).abs() <= 1e-9 {
            // Superbasic `q` hit its bound cleanly — eliminated with ZERO basis change!
            x_val[q] = target_bnd;
            status[q] = if dir < 0.0 {
                VarStatus::AtLo
            } else {
                VarStatus::AtHi
            };
        } else if u[leave_r].abs() > 1e-8 {
            // Basic variable `basis[leave_r]` hit its bound first — pivot `q` into `basis[leave_r]`!
            let old_bv = basis[leave_r];
            let old_bnd = if leave_to_hi { hi[old_bv] } else { lo[old_bv] };
            x_val[old_bv] = old_bnd;
            basis[leave_r] = q;
            status[old_bv] = if leave_to_hi {
                VarStatus::AtHi
            } else {
                VarStatus::AtLo
            };
            status[q] = VarStatus::Basic(leave_r);
            x_b[leave_r] = x_val[q];
            lu.push_eta(leave_r, &u);
            push_pivots += 1;
            if lu.etas.len() >= 64 || lu.eta_nnz > 4 * m + 4_000 {
                if let Some(fresh) = SparseBasis::factorize_with_deadline(lp, &basis, deadline) {
                    lu = fresh;
                    recompute_xb(&status, &x_val, &lu, &mut rhs, &mut work, &mut x_b);
                    for (r, &bv) in basis.iter().enumerate() {
                        x_val[bv] = x_b[r];
                    }
                } else {
                    break;
                }
            }
        }
    }

    // 4b. Wave 18C-13 — Dual Superbasic Push Phase (Megiddo 1991 / Bixby & Saltzman 1994):
    //     Recompute vertex dual prices `y = B^{-T} c_B` and flip any dual-violating finite-bounded
    //     nonbasic variables cleanly across `[lo, hi]` BEFORE handing the basis to Dual Simplex cleanup!
    if deadline.is_none_or(|d| Instant::now() < d) {
        let mut c_b = vec![0.0; m];
        let mut y_v = vec![0.0; m];
        for (r, &bv) in basis.iter().enumerate() {
            c_b[r] = if bv < n { lp.c[bv] } else { 0.0 };
        }
        lu.btran(&c_b, &mut work, &mut y_v);
        for j in 0..n {
            if matches!(status[j], VarStatus::Basic(_)) || !lo[j].is_finite() || !hi[j].is_finite()
            {
                continue;
            }
            let mut aty = 0.0;
            for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                aty += lp.col_val[k] * y_v[lp.row_idx[k]];
            }
            let dj = lp.c[j] - aty;
            match status[j] {
                VarStatus::AtLo if dj < -1e-7 => {
                    status[j] = VarStatus::AtHi;
                }
                VarStatus::AtHi if dj > 1e-7 => {
                    status[j] = VarStatus::AtLo;
                }
                _ => {}
            }
        }
        for (i, &ds) in y_v.iter().enumerate().take(m) {
            let s_id = n + i;
            if matches!(status[s_id], VarStatus::Basic(_))
                || !lo[s_id].is_finite()
                || !hi[s_id].is_finite()
            {
                continue;
            }
            match status[s_id] {
                VarStatus::AtLo if ds < -1e-7 => status[s_id] = VarStatus::AtHi,
                VarStatus::AtHi if ds > 1e-7 => status[s_id] = VarStatus::AtLo,
                _ => {}
            }
        }
    }

    // 5. Hand the clean vertex `BasisState` straight into Sparse Dual Simplex for exact polish & GMI cuts!
    let warm_basis = BasisState { basis, status };
    let max_cleanup = (4 * m).clamp(4_000, 30_000);
    solve_sparse_dual_simplex(
        lp,
        lx_override,
        ux_override,
        Some(&warm_basis),
        max_cleanup,
        want_gmi,
        deadline,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::ipm::solve_ipm;

    #[test]
    fn ipm_crossover_recovers_exact_vertex_basis_on_degenerate_lp() {
        // Degenerate 300-row, 600-col network/resource LP where IPM sits strictly in the analytic center!
        let m = 300usize;
        let n = 600usize;
        let mut c = vec![0.0; n];
        let lb = vec![0.0; n];
        let mut ub = vec![100.0; n];
        let mut lc = vec![f64::NEG_INFINITY; m];
        let mut uc = vec![0.0; m];
        let mut triplets = Vec::new();
        for i in 0..m {
            // Identical costs on pairs (2i, 2i+1) -> massive optimal-face degeneracy!
            let cost = 2.0 + (i % 7) as f64;
            c[2 * i] = cost;
            c[2 * i + 1] = cost;
            ub[2 * i] = 50.0;
            ub[2 * i + 1] = 50.0;
            triplets.push((i, 2 * i, 1.0));
            triplets.push((i, 2 * i + 1, 1.0));
            if i > 0 {
                triplets.push((i, 2 * (i - 1), 0.25));
            }
            lc[i] = 20.0 + (i % 5) as f64;
            uc[i] = f64::INFINITY;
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
            (cr.sol.primal_obj - ipm_sol.primal_obj).abs() < 1e-5,
            "crossover={} ipm={}",
            cr.sol.primal_obj,
            ipm_sol.primal_obj
        );
        // Verify crossover produced a clean vertex (not analytic center with 300+ interior ties)!
        let n_interior_ipm = (0..n)
            .filter(|&j| ipm_sol.x[j] > 1e-4 && ipm_sol.x[j] < 50.0 - 1e-4)
            .count();
        let n_interior_cr = (0..n)
            .filter(|&j| cr.sol.x[j] > 1e-4 && cr.sol.x[j] < 50.0 - 1e-4)
            .count();
        assert!(
            n_interior_cr <= m,
            "vertex must have <= m={m} basic variables strictly inside bounds (ipm had {n_interior_ipm}, crossover has {n_interior_cr})"
        );
    }
}
