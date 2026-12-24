//! Exact Revised Dual Simplex LP solver with warm-start basis reuse,
//! Harris two-pass ratio test, periodic LU refactorization, Neumaier-Shcherbina
//! safe dual bounds, and exact Gomory Mixed-Integer (GMI) cut generation.
//!
//! Used automatically for small/medium and ill-conditioned LPs (`m <= 800, n <= 2000`)
//! and warm-started Branch-and-Cut nodes (re-optimizing child nodes in ~5-20 pivots!).
use super::lp::{LinearProgram, LinearRow, LpSolution, LpStatus};
use crate::time::Instant;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VarStatus {
    Basic(usize), // row position in basis 0..m
    AtLo,
    AtHi,
    FreeZero,
}

#[derive(Clone, Debug)]
pub struct BasisState {
    pub basis: Vec<usize>,      // length m: var index in 0..n+m
    pub status: Vec<VarStatus>, // length n+m
}

impl BasisState {
    /// Remove a cut only along with its basic logical column. Expanding
    /// the basis determinant along that unit column proves that the
    /// remaining basis is nonsingular. Return retained cut row indices.
    pub(super) fn drop_basic_slacks(&mut self, n: usize, original: usize) -> Vec<usize> {
        let mut remove = vec![false; self.basis.len()];
        let mut kept = vec![];
        let mut ids = vec![0; self.basis.len()];
        let mut status = self.status[..n].to_vec();
        for (i, &s) in self.status[n..].iter().enumerate() {
            if i >= original
                && let VarStatus::Basic(k) = s
            {
                remove[k] = true;
                continue;
            }
            if i >= original {
                kept.push(i);
            }
            ids[i] = status.len();
            status.push(s);
        }
        let mut basis = vec![];
        for (k, &j) in self.basis.iter().enumerate() {
            if !remove[k] {
                let id = if j < n { j } else { ids[j - n] };
                status[id] = VarStatus::Basic(basis.len());
                basis.push(id);
            }
        }
        self.status = status;
        self.basis = basis;
        kept
    }

    /// Insert nonbasic columns before the logical variables.
    pub(super) fn with_columns(mut self, n: usize, count: usize) -> Self {
        for j in &mut self.basis {
            if *j >= n {
                *j += count;
            }
        }
        self.status
            .splice(n..n, std::iter::repeat_n(VarStatus::AtLo, count));
        self
    }

    /// Extend the existing factorization's index set with basic row slacks.
    pub(super) fn with_basic_slacks(&self, n: usize, rows: std::ops::Range<usize>) -> Self {
        let mut next = self.clone();
        next.basis.extend(rows.clone().map(|r| n + r));
        next.status.extend(rows.map(VarStatus::Basic));
        next
    }
}

pub struct SimplexResult {
    pub sol: LpSolution,
    pub basis: Option<BasisState>,
    pub gmi_cuts: Vec<LinearRow>,
    /// Exact Farkas dual infeasibility ray `y` when `sol.status == LpStatus::Infeasible`
    /// (satisfies `y^T A x` strictly contradicting row/variable bounds for 1-UIP conflict analysis!).
    pub farkas_y: Option<Vec<f64>>,
}

pub(super) fn interrupted(
    record: super::lp::DualRecord<'_>,
    pivots: usize,
) -> Option<SimplexResult> {
    Some(SimplexResult {
        sol: record.interrupted(pivots)?,
        basis: None,
        gmi_cuts: vec![],
        farkas_y: None,
    })
}

/// Solve an LP relaxation with Exact Revised Dual Simplex (supporting warm-start basis from parent B&B node!)
/// and optionally extract exact Gomory Mixed-Integer (GMI) cuts from the optimal fractional tableau.
#[allow(clippy::too_many_arguments)]
pub fn solve_dual_simplex(
    lp: &LinearProgram,
    lx_override: Option<&[f64]>,
    ux_override: Option<&[f64]>,
    warm_basis: Option<&BasisState>,
    max_pivots: usize,
    extract_gmi: bool,
    deadline: Option<Instant>,
) -> Option<SimplexResult> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    // Keep dense B^{-1} cache-resident & fast (m <= 650 => B^{-1} <= 3.3 MB).
    if m == 0 || m > 650 || n == 0 {
        return None;
    }
    let lx_in = lx_override.unwrap_or(&lp.lx);
    let ux_in = ux_override.unwrap_or(&lp.ux);

    // Quick box check + require finite bounds on structural variables for zero-Phase-I Dual Simplex
    // (or bounded range; unbounded structural vars fall back cleanly to rPDHG).
    let total = n + m;
    let mut lo = vec![0.0; total];
    let mut hi = vec![0.0; total];
    let mut cost = vec![0.0; total];
    for j in 0..n {
        if lx_in[j] > ux_in[j] + 1e-11 {
            return Some(infeasible_res(n, m));
        }
        if !lx_in[j].is_finite() || !ux_in[j].is_finite() {
            return None; // fall back to rPDHG for unbounded structural variables
        }
        lo[j] = lx_in[j];
        hi[j] = ux_in[j];
        cost[j] = lp.c[j];
    }
    for i in 0..m {
        if lp.lc[i] > lp.uc[i] + 1e-11 {
            return Some(infeasible_res(n, m));
        }
        lo[n + i] = lp.lc[i];
        hi[n + i] = lp.uc[i];
        cost[n + i] = 0.0;
    }

    // Standard form: A x - s = 0, where var j in 0..n has column A[:,j], and logical n+i has column -e_i.
    // Initialize basis from warm_basis (if compatible) or all logicals B = -I_m.
    let mut basis: Vec<usize>;
    let mut status: Vec<VarStatus>;
    let mut b_inv = vec![0.0f64; m * m]; // row-major m x m

    let mut used_warm = false;
    if let Some(wb) = warm_basis
        && wb.basis.len() == m
        && wb.status.len() == total
    {
        basis = wb.basis.clone();
        status = wb.status.clone();
        if refactorize(lp, &basis, &mut b_inv) {
            used_warm = true;
        }
    } else {
        basis = (0..m).map(|i| n + i).collect();
        status = vec![VarStatus::AtLo; total];
    }

    if !used_warm {
        basis = (0..m).map(|i| n + i).collect();
        status = vec![VarStatus::AtLo; total];
        for i in 0..m {
            status[n + i] = VarStatus::Basic(i);
        }
        b_inv.fill(0.0);
        for i in 0..m {
            b_inv[i * m + i] = -1.0;
        }
    }

    let mut y = vec![0.0; m];
    let mut rc = vec![0.0; total];
    let mut x_b = vec![0.0; m];
    let mut rhs = vec![0.0; m];
    let mut alpha = vec![0.0; total];
    let mut piv_col = vec![0.0; m];

    let cost_orig = cost.clone();
    // Helper: compute y = c_B^T B^{-1} and all non-basic reduced costs rc[j] = c_j - y^T a_j.
    let prices = |c_vec: &[f64], basis: &[usize], b_inv: &[f64], y: &mut [f64]| {
        y.fill(0.0);
        for r in 0..m {
            let cb = c_vec[basis[r]];
            if cb != 0.0 {
                let row = &b_inv[r * m..(r + 1) * m];
                for c_idx in 0..m {
                    y[c_idx] += cb * row[c_idx];
                }
            }
        }
    };
    let recompute_duals =
        |c_vec: &[f64], basis: &[usize], b_inv: &[f64], y: &mut [f64], rc: &mut [f64]| {
            prices(c_vec, basis, b_inv, y);
            for j in 0..n {
                let mut ya = 0.0;
                for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                    ya += y[lp.row_idx[k]] * lp.col_val[k];
                }
                rc[j] = c_vec[j] - ya;
            }
            // Logical column is -e_i => c_{n+i} - y^T (-e_i) = c_{n+i} + y[i]!
            for i in 0..m {
                rc[n + i] = c_vec[n + i] + y[i];
            }
        };

    // Place every nonbasic variable at its dual-feasible bound!
    // Check if dual feasibility holds (logicals with one-sided infinite bounds must have right sign).
    recompute_duals(&cost, &basis, &b_inv, &mut y, &mut rc);
    let mut dual_feasible = true;
    for j in 0..total {
        if matches!(status[j], VarStatus::Basic(_)) {
            continue;
        }
        if lo[j] == hi[j] {
            status[j] = VarStatus::AtLo;
        } else if rc[j] > 1e-6 {
            if lo[j].is_finite() {
                status[j] = VarStatus::AtLo;
            } else {
                dual_feasible = false;
                break;
            }
        } else if rc[j] < -1e-6 {
            if hi[j].is_finite() {
                status[j] = VarStatus::AtHi;
            } else {
                dual_feasible = false;
                break;
            }
        } else if matches!(status[j], VarStatus::AtLo) && lo[j].is_finite() {
            // Preserve warm-start AtLo!
        } else if matches!(status[j], VarStatus::AtHi) && hi[j].is_finite() {
            // Preserve warm-start AtHi (critical for degenerate binary/set-partitioning warm starts!)
        } else if lo[j].is_finite() {
            status[j] = VarStatus::AtLo;
        } else if hi[j].is_finite() {
            status[j] = VarStatus::AtHi;
        } else {
            status[j] = VarStatus::FreeZero;
        }
    }

    // If warm basis lost dual feasibility (rare), reset to clean dual-feasible logical basis B = -I_m!
    if !dual_feasible {
        basis = (0..m).map(|i| n + i).collect();
        status = vec![VarStatus::AtLo; total];
        for i in 0..m {
            status[n + i] = VarStatus::Basic(i);
        }
        b_inv.fill(0.0);
        for i in 0..m {
            b_inv[i * m + i] = -1.0;
        }
        recompute_duals(&cost, &basis, &b_inv, &mut y, &mut rc);
        for j in 0..n {
            status[j] = if rc[j] >= 0.0 {
                VarStatus::AtLo
            } else {
                VarStatus::AtHi
            };
        }
    }

    // Helper: recompute basic primal values x_B = -B^{-1} (A_N x_N) from scratch.
    let recompute_primal =
        |status: &[VarStatus], b_inv: &[f64], rhs: &mut [f64], x_b: &mut [f64]| {
            rhs.fill(0.0);
            for j in 0..n {
                let xj = match status[j] {
                    VarStatus::AtLo => lo[j],
                    VarStatus::AtHi => hi[j],
                    _ => continue,
                };
                if xj != 0.0 {
                    for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                        rhs[lp.row_idx[k]] -= lp.col_val[k] * xj;
                    }
                }
            }
            for i in 0..m {
                let si = match status[n + i] {
                    VarStatus::AtLo => lo[n + i],
                    VarStatus::AtHi => hi[n + i],
                    _ => continue,
                };
                if si != 0.0 {
                    // Logical col is -e_i, so -(-e_i)*si = +si!
                    rhs[i] += si;
                }
            }
            for r in 0..m {
                let row = &b_inv[r * m..(r + 1) * m];
                let mut acc = 0.0;
                for c_idx in 0..m {
                    acc += row[c_idx] * rhs[c_idx];
                }
                x_b[r] = acc;
            }
        };

    recompute_primal(&status, &b_inv, &mut rhs, &mut x_b);

    let primal_tol = 1e-7;
    let pivot_tol = 1e-9;
    let mut pivots = 0usize;
    let mut since_refac = 0usize;
    let mut lp_status = LpStatus::IterationLimit;

    let mut zero_steps = 0usize;
    let mut perturbed = false;
    let mut farkas_y: Option<Vec<f64>> = None;

    let mut record = super::lp::DualRecord::new(lp, lx_in, ux_in);
    for iter in 1..=max_pivots {
        if iter.is_multiple_of(64) {
            prices(&cost_orig, &basis, &b_inv, &mut y);
            record.observe(&y, None);
        }
        if iter & 7 == 0 && deadline.is_some_and(|d| Instant::now() >= d) {
            lp_status = LpStatus::TimeLimit;
            break;
        }

        // 1. Exact Dual Steepest-Edge (Forrest-Goldfarb) Leaving Row Selection!
        let mut leave_r = usize::MAX;
        let mut leave_sign = 0.0f64; // -1 if below lo, +1 if above hi
        let mut best_dse = 0.0f64;
        for r in 0..m {
            let bv = basis[r];
            let v = x_b[r];
            let (viol, sgn) = if lo[bv].is_finite() && lo[bv] - v > primal_tol {
                (lo[bv] - v, -1.0)
            } else if hi[bv].is_finite() && v - hi[bv] > primal_tol {
                (v - hi[bv], 1.0)
            } else {
                continue;
            };
            let row = &b_inv[r * m..(r + 1) * m];
            let w: f64 = row.iter().map(|&val| val * val).sum::<f64>().max(1e-4);
            let score = (viol * viol) / w;
            if score > best_dse {
                best_dse = score;
                leave_r = r;
                leave_sign = sgn;
            }
        }
        if leave_r == usize::MAX {
            // Unperturb back to exact original objective & verify clean primal+dual feasibility!
            if perturbed {
                cost.copy_from_slice(&cost_orig);
                perturbed = false;
                zero_steps = 0;
                if since_refac > 0 && !refactorize(lp, &basis, &mut b_inv) {
                    return interrupted(record, pivots);
                }
                since_refac = 0;
                recompute_duals(&cost, &basis, &b_inv, &mut y, &mut rc);
                let mut flipped = false;
                for j in 0..total {
                    if lo[j].is_finite() && hi[j].is_finite() && lo[j] < hi[j] {
                        match status[j] {
                            VarStatus::AtLo if rc[j] < -1e-7 => {
                                status[j] = VarStatus::AtHi;
                                flipped = true;
                            }
                            VarStatus::AtHi if rc[j] > 1e-7 => {
                                status[j] = VarStatus::AtLo;
                                flipped = true;
                            }
                            _ => {}
                        }
                    }
                }
                if flipped {
                    recompute_primal(&status, &b_inv, &mut rhs, &mut x_b);
                    continue;
                }
            }
            // Re-verify primal & dual after clean refactorization if drifted!
            if since_refac > 0 {
                if !refactorize(lp, &basis, &mut b_inv) {
                    return interrupted(record, pivots);
                }
                recompute_duals(&cost, &basis, &b_inv, &mut y, &mut rc);
                recompute_primal(&status, &b_inv, &mut rhs, &mut x_b);
                since_refac = 0;
                // Re-check primal feasibility cleanly after refactorization.
                let still_bad = (0..m).any(|r| {
                    let bv = basis[r];
                    (lo[bv].is_finite() && lo[bv] - x_b[r] > primal_tol)
                        || (hi[bv].is_finite() && x_b[r] - hi[bv] > primal_tol)
                });
                if still_bad {
                    continue;
                }
            }
            lp_status = LpStatus::Optimal;
            break;
        }

        // 2. Compute tableau row alpha_j = (e_{leave_r}^T B^{-1}) * a_j for all non-basics!
        let row_inv = &b_inv[leave_r * m..(leave_r + 1) * m];
        for j in 0..n {
            if matches!(status[j], VarStatus::Basic(_)) {
                alpha[j] = 0.0;
                continue;
            }
            let mut acc = 0.0;
            for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                acc += row_inv[lp.row_idx[k]] * lp.col_val[k];
            }
            alpha[j] = acc;
        }
        for (i, &ri) in row_inv.iter().enumerate().take(m) {
            let idx = n + i;
            if matches!(status[idx], VarStatus::Basic(_)) {
                alpha[idx] = 0.0;
            } else {
                alpha[idx] = -ri;
            }
        }

        // 3. Harris two-pass dual ratio test!
        // Want entering j so that leaving variable moves toward its violated bound:
        // - leave_sign = -1 (x_B < lo => want x_B to INCREASE => -alpha_j * dx_j > 0):
        //     AtLo (dx_j > 0): need alpha_j < -pivot_tol  (i.e. leave_sign * alpha_j > pivot_tol)
        //     AtHi (dx_j < 0): need alpha_j >  pivot_tol  (i.e. leave_sign * alpha_j < -pivot_tol)
        // - leave_sign = +1 (x_B > hi => want x_B to DECREASE => -alpha_j * dx_j < 0):
        //     AtLo (dx_j > 0): need alpha_j >  pivot_tol  (i.e. leave_sign * alpha_j > pivot_tol)
        //     AtHi (dx_j < 0): need alpha_j < -pivot_tol  (i.e. leave_sign * alpha_j < -pivot_tol)
        let dual_eps = 1e-9;
        let mut theta_max = f64::INFINITY;
        for j in 0..total {
            if lo[j] == hi[j] {
                continue;
            }
            let a = leave_sign * alpha[j];
            let ratio = match status[j] {
                VarStatus::AtLo if a > pivot_tol => (rc[j].max(0.0) + dual_eps) / a,
                VarStatus::AtHi if a < -pivot_tol => ((-rc[j]).max(0.0) + dual_eps) / (-a),
                _ => continue,
            };
            if ratio < theta_max {
                theta_max = ratio;
            }
        }
        if !theta_max.is_finite() {
            // Re-verify after clean refactorization before declaring infeasibility!
            if since_refac > 0 && refactorize(lp, &basis, &mut b_inv) {
                recompute_duals(&cost, &basis, &b_inv, &mut y, &mut rc);
                recompute_primal(&status, &b_inv, &mut rhs, &mut x_b);
                since_refac = 0;
                continue;
            }
            farkas_y = Some(
                b_inv[leave_r * m..(leave_r + 1) * m]
                    .iter()
                    .map(|&v| -leave_sign * v)
                    .collect(),
            );
            lp_status = LpStatus::Infeasible;
            break;
        }

        // Pass 2: pick candidate within theta_max maximizing |alpha_j| (numerical stability).
        let mut enter_j = usize::MAX;
        let mut best_piv = 0.0;
        let mut enter_ratio = 0.0;
        for j in 0..total {
            if lo[j] == hi[j] {
                continue;
            }
            let a = leave_sign * alpha[j];
            let (elig, exact_r) = match status[j] {
                VarStatus::AtLo if a > pivot_tol => (true, rc[j].max(0.0) / a),
                VarStatus::AtHi if a < -pivot_tol => (true, (-rc[j]).max(0.0) / (-a)),
                _ => (false, f64::INFINITY),
            };
            if elig && exact_r <= theta_max + 1e-12 && a.abs() > best_piv {
                best_piv = a.abs();
                enter_j = j;
                enter_ratio = exact_r;
            }
        }
        if enter_j == usize::MAX {
            farkas_y = Some(
                b_inv[leave_r * m..(leave_r + 1) * m]
                    .iter()
                    .map(|&v| -leave_sign * v)
                    .collect(),
            );
            lp_status = LpStatus::Infeasible;
            break;
        }

        // 4. Compute pivot column u = B^{-1} * a_{enter_j}.
        if enter_j < n {
            for r in 0..m {
                let row = &b_inv[r * m..(r + 1) * m];
                let mut acc = 0.0;
                for k in lp.col_ptr[enter_j]..lp.col_ptr[enter_j + 1] {
                    acc += row[lp.row_idx[k]] * lp.col_val[k];
                }
                piv_col[r] = acc;
            }
        } else {
            let row_idx = enter_j - n;
            for r in 0..m {
                piv_col[r] = -b_inv[r * m + row_idx];
            }
        }

        let piv = piv_col[leave_r];
        if piv.abs() < 1e-10 {
            if since_refac > 0 && refactorize(lp, &basis, &mut b_inv) {
                recompute_duals(&cost, &basis, &b_inv, &mut y, &mut rc);
                recompute_primal(&status, &b_inv, &mut rhs, &mut x_b);
                since_refac = 0;
                continue;
            }
            return interrupted(record, pivots); // numerically ill-conditioned -> fall back cleanly to rPDHG
        }

        // 5. Execute basis exchange & Sherman-Morrison update of B^{-1}, x_B, rc!
        let leave_var = basis[leave_r];
        let leave_target = if leave_sign < 0.0 {
            lo[leave_var]
        } else {
            hi[leave_var]
        };
        let enter_old_val = match status[enter_j] {
            VarStatus::AtLo => lo[enter_j],
            VarStatus::AtHi => hi[enter_j],
            _ => 0.0,
        };
        let delta_leave = leave_target - x_b[leave_r];
        let delta_enter = -delta_leave / piv;

        // Update basic primal values.
        for r in 0..m {
            if r == leave_r {
                x_b[r] = enter_old_val + delta_enter;
            } else {
                x_b[r] -= piv_col[r] * delta_enter;
            }
        }

        // Update basis & status.
        basis[leave_r] = enter_j;
        status[enter_j] = VarStatus::Basic(leave_r);
        status[leave_var] = if leave_sign < 0.0 {
            VarStatus::AtLo
        } else {
            VarStatus::AtHi
        };

        // Rank-1 Sherman-Morrison update of B^{-1}.
        let inv_piv = 1.0 / piv;
        let leave_row_copy: Vec<f64> = b_inv[leave_r * m..(leave_r + 1) * m]
            .iter()
            .map(|&v| v * inv_piv)
            .collect();
        b_inv[leave_r * m..(leave_r + 1) * m].copy_from_slice(&leave_row_copy);
        for r in 0..m {
            if r == leave_r {
                continue;
            }
            let factor = piv_col[r];
            if factor == 0.0 {
                continue;
            }
            let dst = &mut b_inv[r * m..(r + 1) * m];
            for c_idx in 0..m {
                dst[c_idx] -= factor * leave_row_copy[c_idx];
            }
        }

        // Update duals & reduced costs cleanly.
        let dual_step = -leave_sign * enter_ratio;
        for j in 0..total {
            if !matches!(status[j], VarStatus::Basic(_)) {
                rc[j] += dual_step * alpha[j];
            }
        }
        rc[leave_var] = dual_step;
        rc[enter_j] = 0.0;

        if enter_ratio <= 1e-11 {
            zero_steps += 1;
            if zero_steps == 16 && !perturbed {
                perturbed = true;
                for j in 0..total {
                    if lo[j].is_finite() && hi[j].is_finite() && lo[j] < hi[j] {
                        let u = 0.5
                            + 0.5
                                * (((j.wrapping_mul(2_654_435_761) >> 16) & 0xffff) as f64
                                    / 65535.0);
                        let eps = 1e-6 * (1.0 + cost_orig[j].abs()) * u;
                        match status[j] {
                            VarStatus::AtLo => cost[j] += eps,
                            VarStatus::AtHi => cost[j] -= eps,
                            _ => {}
                        }
                    }
                }
                recompute_duals(&cost, &basis, &b_inv, &mut y, &mut rc);
            }
        } else {
            zero_steps = 0;
        }

        pivots += 1;
        since_refac += 1;
        if since_refac >= 64 {
            if !refactorize(lp, &basis, &mut b_inv) {
                return interrupted(record, pivots);
            }
            recompute_duals(&cost, &basis, &b_inv, &mut y, &mut rc);
            recompute_primal(&status, &b_inv, &mut rhs, &mut x_b);
            since_refac = 0;
        }
    }

    // Extract primal x, exact dual y, and Neumaier-Shcherbina safe dual bound!
    let mut x = vec![0.0; n];
    for j in 0..n {
        x[j] = match status[j] {
            VarStatus::Basic(r) => x_b[r].clamp(lo[j], hi[j]),
            VarStatus::AtLo => lo[j],
            VarStatus::AtHi => hi[j],
            VarStatus::FreeZero => 0.0,
        };
    }

    // Always evaluate final exact duals against ORIGINAL unperturbed `cost_orig`!
    recompute_duals(&cost_orig, &basis, &b_inv, &mut y, &mut rc);
    for (i, yi) in y.iter_mut().enumerate().take(m) {
        if !lp.lc[i].is_finite() && !lp.uc[i].is_finite() {
            *yi = 0.0;
        } else if !lp.lc[i].is_finite() {
            *yi = yi.min(0.0);
        } else if !lp.uc[i].is_finite() {
            *yi = yi.max(0.0);
        }
    }

    let safe_dual = if lp_status == LpStatus::Infeasible {
        f64::INFINITY
    } else {
        lp.safe_dual_bound(&y, lx_in, ux_in)
    };
    let primal_obj = lp.c0 + (0..n).map(|j| lp.c[j] * x[j]).sum::<f64>();

    // Optionally extract exact Gomory Mixed-Integer (GMI) cuts from optimal fractional tableau!
    let mut gmi_cuts = Vec::new();
    if extract_gmi && lp_status == LpStatus::Optimal {
        gmi_cuts = extract_gmi_cuts(lp, &basis, &status, &b_inv, &x_b, &lo, &hi, 12);
    }

    let optimal = lp_status == LpStatus::Optimal;
    let residual = if optimal { 0. } else { f64::INFINITY };
    Some(SimplexResult {
        sol: LpSolution {
            status: lp_status,
            x,
            y,
            primal_obj,
            dual_obj: safe_dual,
            safe_dual_bound: record.retain(safe_dual),
            primal_res: residual,
            dual_res: residual,
            iterations: pivots,
        },
        basis: optimal.then_some(BasisState { basis, status }),
        gmi_cuts,
        farkas_y,
    })
}

/// Extract mathematically sound Gomory Mixed-Integer (GMI) cuts from optimal Simplex tableau rows.
#[allow(clippy::too_many_arguments)]
fn extract_gmi_cuts(
    lp: &LinearProgram,
    basis: &[usize],
    status: &[VarStatus],
    b_inv: &[f64],
    x_b: &[f64],
    lo: &[f64],
    hi: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    let total = n + m;
    let mut cuts = Vec::new();

    // Check which logicals s_i = (A x)_i are guaranteed integer-valued (all integer vars & integer coeffs).
    let logical_int: Vec<bool> = (0..m)
        .map(|i| {
            (lp.row_ptr[i]..lp.row_ptr[i + 1])
                .all(|k| lp.is_int[lp.col_idx[k]] && lp.row_val[k].fract() == 0.0)
        })
        .collect();

    // Pick fractional integer basic rows ranked by closest to 0.5!
    let mut rows: Vec<(f64, usize)> = Vec::new();
    for r in 0..m {
        let bv = basis[r];
        if bv >= n || !lp.is_int[bv] {
            continue;
        }
        let f0 = x_b[r] - x_b[r].floor();
        if f0 > 0.03 && f0 < 0.97 {
            let score = f0.min(1.0 - f0);
            rows.push((score, r));
        }
    }
    rows.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));

    let mut cut_col = vec![0.0f64; n];
    for &(_, r) in rows.iter().take(max_cuts) {
        let f0 = x_b[r] - x_b[r].floor();
        let row_inv = &b_inv[r * m..(r + 1) * m];
        cut_col.fill(0.0);
        let mut rhs = 1.0f64; // sum pi_j z_j >= 1  =>  -sum pi_j z_j <= -1
        let mut valid = true;

        for j in 0..total {
            if matches!(status[j], VarStatus::Basic(_)) {
                continue;
            }
            let a_bar = if j < n {
                let mut acc = 0.0;
                for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                    acc += row_inv[lp.row_idx[k]] * lp.col_val[k];
                }
                acc
            } else {
                -row_inv[j - n]
            };
            if a_bar.abs() < 1e-11 {
                continue;
            }
            // Shift to nonnegative z_j >= 0:
            // AtLo: z_j = x_j - lo[j] >= 0, a_tilde = +a_bar
            // AtHi: z_j = hi[j] - x_j >= 0, a_tilde = -a_bar
            let (a_tilde, z_sign, bound) = match status[j] {
                VarStatus::AtLo if lo[j].is_finite() => (a_bar, 1.0, lo[j]),
                VarStatus::AtHi if hi[j].is_finite() => (-a_bar, -1.0, hi[j]),
                _ => {
                    valid = false;
                    break;
                }
            };
            // Shifted variable `z_j = |x_j - bound|` is integer ONLY if both `x_j` AND `bound` are integer!
            let is_j_int = (bound - bound.round()).abs() <= 1e-11
                && if j < n {
                    lp.is_int[j]
                } else {
                    logical_int[j - n]
                };
            let pi = if is_j_int {
                let fj = a_tilde - a_tilde.floor();
                if fj <= f0 {
                    fj / f0
                } else {
                    (1.0 - fj) / (1.0 - f0)
                }
            } else if a_tilde >= 0.0 {
                a_tilde / f0
            } else {
                -a_tilde / (1.0 - f0)
            };
            if !pi.is_finite() || pi > 1e5 {
                valid = false;
                break;
            }
            if pi <= 1e-12 {
                continue;
            }
            // Add pi * z_j >= ... where z_j = z_sign * (x_j - bound) = z_sign * x_j - z_sign * bound:
            // Move constant to RHS: sum (pi * z_sign) * x_j >= 1 + sum (pi * z_sign * bound)
            // Multiply by -1 for `<=`: sum (-pi * z_sign) * x_j <= -1 - sum (pi * z_sign * bound)
            let coef = -pi * z_sign;
            rhs += pi * z_sign * bound;
            if j < n {
                cut_col[j] += coef;
            } else {
                // Substitute logical s_i = sum_k A_{i,k} x_k!
                let i = j - n;
                for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                    cut_col[lp.col_idx[k]] += coef * lp.row_val[k];
                }
            }
        }
        if !valid {
            continue;
        }
        // Normalize max coeff to 1.0 and add tiny conservative numerical relaxation (+1e-7) so
        // IEEE-754 roundoff can NEVER invalidate a feasible integer point!
        let max_c = cut_col.iter().map(|v| v.abs()).fold(0.0f64, f64::max);
        if max_c < 1e-8 || !max_c.is_finite() {
            continue;
        }
        let inv = 1.0 / max_c;
        let mut terms = Vec::new();
        for (j, &v) in cut_col.iter().enumerate() {
            let scaled = v * inv;
            if scaled.abs() >= 1e-10 {
                terms.push((j, scaled));
            }
        }
        let uc = (-rhs) * inv + 1e-7 * (1.0 + rhs.abs() * inv);
        if !terms.is_empty() && terms.len() <= 128 && uc.is_finite() {
            cuts.push((terms, f64::NEG_INFINITY, uc));
        }
    }
    cuts
}

/// Exact Gaussian-Jordan inversion with partial pivoting to compute B^{-1} from scratch.
fn refactorize(lp: &LinearProgram, basis: &[usize], b_inv: &mut [f64]) -> bool {
    let m = lp.num_cons;
    let n = lp.num_vars;
    // Build augmented [B | I] in flat row-major arrays.
    let mut a = vec![0.0f64; m * m];
    b_inv.fill(0.0);
    for r in 0..m {
        b_inv[r * m + r] = 1.0;
    }
    for (col_pos, &var) in basis.iter().enumerate() {
        if var < n {
            for k in lp.col_ptr[var]..lp.col_ptr[var + 1] {
                a[lp.row_idx[k] * m + col_pos] = lp.col_val[k];
            }
        } else {
            let row_idx = var - n;
            a[row_idx * m + col_pos] = -1.0;
        }
    }

    for p in 0..m {
        let mut best_r = p;
        let mut best_v = a[p * m + p].abs();
        for r in p + 1..m {
            let v = a[r * m + p].abs();
            if v > best_v {
                best_v = v;
                best_r = r;
            }
        }
        if best_v < 1e-11 {
            return false;
        }
        if best_r != p {
            for c in 0..m {
                a.swap(p * m + c, best_r * m + c);
                b_inv.swap(p * m + c, best_r * m + c);
            }
        }
        let inv_piv = 1.0 / a[p * m + p];
        for c in p..m {
            a[p * m + c] *= inv_piv;
        }
        for c in 0..m {
            b_inv[p * m + c] *= inv_piv;
        }
        for r in 0..m {
            if r == p {
                continue;
            }
            let f = a[r * m + p];
            if f == 0.0 {
                continue;
            }
            a[r * m + p] = 0.0;
            for c in p + 1..m {
                a[r * m + c] -= f * a[p * m + c];
            }
            for c in 0..m {
                b_inv[r * m + c] -= f * b_inv[p * m + c];
            }
        }
    }
    true
}

fn infeasible_res(n: usize, m: usize) -> SimplexResult {
    SimplexResult {
        sol: LpSolution {
            status: LpStatus::Infeasible,
            x: vec![0.0; n],
            y: vec![0.0; m],
            primal_obj: f64::INFINITY,
            dual_obj: f64::INFINITY,
            safe_dual_bound: f64::INFINITY,
            primal_res: f64::INFINITY,
            dual_res: 0.0,
            iterations: 0,
        },
        basis: None,
        gmi_cuts: vec![],
        farkas_y: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;

    #[test]
    fn dual_simplex_solves_lp_and_generates_sound_gmi_cuts() {
        let mut rng = Rng(98765);
        let mut total_gmi = 0usize;
        for _ in 0..80 {
            let n = 6;
            let m = 3;
            let mut weights = vec![vec![0.0; n]; m];
            let mut triplets = Vec::new();
            let mut c = Vec::with_capacity(n);
            for _ in 0..n {
                c.push(-((2 + rng.index(20)) as f64));
            }
            let mut uc = Vec::with_capacity(m);
            for (i, row) in weights.iter_mut().enumerate().take(m) {
                let mut sum = 0.0;
                for (j, cell) in row.iter_mut().enumerate().take(n) {
                    let a = (1 + rng.index(10)) as f64;
                    *cell = a;
                    triplets.push((i, j, a));
                    sum += a;
                }
                uc.push((sum * 0.45).floor());
            }
            let lp = LinearProgram::from_triplets(
                n,
                m,
                0.0,
                c,
                vec![0.0; n],
                vec![1.0; n],
                vec![f64::NEG_INFINITY; m],
                uc.clone(),
                vec![true; n],
                vec![],
                triplets,
            );
            let res = solve_dual_simplex(&lp, None, None, None, 2000, true, None).unwrap();
            assert_eq!(res.sol.status, LpStatus::Optimal);
            total_gmi += res.gmi_cuts.len();
            // Verify EVERY GMI cut against ALL 2^6 = 64 binary assignments!
            for (terms, _, cut_rhs) in res.gmi_cuts {
                for mask in 0..(1usize << n) {
                    let feas = (0..m).all(|i| {
                        let lhs: f64 = (0..n)
                            .filter(|&j| (mask >> j) & 1 == 1)
                            .map(|j| weights[i][j])
                            .sum();
                        lhs <= uc[i] + 1e-9
                    });
                    if feas {
                        let cut_lhs: f64 = terms
                            .iter()
                            .filter(|&&(j, _)| (mask >> j) & 1 == 1)
                            .map(|&(_, a)| a)
                            .sum();
                        assert!(
                            cut_lhs <= cut_rhs + 1e-6,
                            "INVALID GMI CUT: mask={mask:b} lhs={cut_lhs} > rhs={cut_rhs}"
                        );
                    }
                }
            }
        }
        assert!(
            total_gmi > 50,
            "expected GMI cuts generated, got {total_gmi}"
        );
    }
}
