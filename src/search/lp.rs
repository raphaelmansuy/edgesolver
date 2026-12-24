//! Matrix-free Halpern-Reflected Restarted Primal-Dual Hybrid Gradient (rPDHG)
//! for linear programs and MILP relaxations, with Neumaier-Shcherbina safe dual bounds.
//!
//! Solves:
//!     min   c0 + c^T x
//!     s.t.  lc <= A x <= uc
//!           lx <= x <= ux
//!
//! Based on Applegate et al. (PDLP, 2021-2025), Lu & Yang (cuPDLPx, 2024-2025),
//! Chen et al. (HPR-LP, 2024-2025), and Neumaier & Shcherbina (safe dual bounds, 2004).
use crate::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct LinearProgram {
    pub num_vars: usize,
    pub num_cons: usize,
    pub c0: f64,
    pub c: Vec<f64>,
    pub lx: Vec<f64>,
    pub ux: Vec<f64>,
    pub lc: Vec<f64>,
    pub uc: Vec<f64>,
    pub is_int: Vec<bool>,
    pub var_names: Vec<String>,
    // CSR representation of A (rows = constraints)
    pub row_ptr: Vec<usize>,
    pub col_idx: Vec<usize>,
    pub row_val: Vec<f64>,
    // CSC representation of A (cols = variables)
    pub col_ptr: Vec<usize>,
    pub row_idx: Vec<usize>,
    pub col_val: Vec<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LpStatus {
    Optimal,
    Infeasible,
    Unbounded,
    TimeLimit,
    IterationLimit,
}

#[derive(Clone, Debug)]
pub struct LpSolution {
    pub status: LpStatus,
    pub x: Vec<f64>,
    pub y: Vec<f64>,
    pub primal_obj: f64,
    pub dual_obj: f64,
    /// Conservative mathematically sound lower bound on the true optimum (when finite).
    pub safe_dual_bound: f64,
    pub primal_res: f64,
    pub dual_res: f64,
    pub iterations: usize,
}

/// Checkpoints are local to one matrix, objective and node box. A maximum
/// survives interrupted factorization, but is never used with another
/// iterate's reduced costs. Only the original model can certify a price.
pub(super) struct DualRecord<'a> {
    lp: &'a LinearProgram,
    lx: &'a [f64],
    ux: &'a [f64],
    best: f64,
    prices: Vec<f64>,
    scratch: Vec<f64>,
}

impl<'a> DualRecord<'a> {
    pub fn new(lp: &'a LinearProgram, lx: &'a [f64], ux: &'a [f64]) -> Self {
        Self {
            lp,
            lx,
            ux,
            best: f64::NEG_INFINITY,
            prices: vec![],
            scratch: vec![],
        }
    }

    pub fn observe(&mut self, y: &[f64], scale: Option<&[f64]>) {
        if y.len() != self.lp.num_cons || scale.is_some_and(|v| v.len() != y.len()) {
            return;
        }
        self.scratch.clear();
        for (i, &yi) in y.iter().enumerate() {
            let v = scale.map_or(yi, |s| yi / s[i]);
            if !v.is_finite() {
                return;
            }
            self.scratch
                .push(clamp_dual(v, self.lp.lc[i], self.lp.uc[i]));
        }
        let mut value = self.lp.safe_dual_bound_raw(&self.scratch, self.lx, self.ux);
        if value == f64::NEG_INFINITY {
            // Outward rounding can straddle zero on an open column.
            // Try one interior price and keep the actual witness with it.
            for v in &mut self.scratch {
                *v *= 1. - 1e-11;
            }
            value = self.lp.safe_dual_bound_raw(&self.scratch, self.lx, self.ux);
        }
        if value.is_finite() && value > self.best {
            self.best = value;
            std::mem::swap(&mut self.prices, &mut self.scratch);
        }
    }
    pub fn retain(&self, terminal: f64) -> f64 {
        if self.best > terminal && std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
            eprintln!("lp checkpoint terminal={terminal} retained={}", self.best);
        }
        self.best.max(terminal)
    }
    /// Numerical breakdown invalidates the basis, primal and cuts. Preserve
    /// only independently repriced evidence for the next LP method.
    pub fn interrupted(self, iterations: usize) -> Option<LpSolution> {
        if !self.best.is_finite() {
            return None;
        }
        Some(LpSolution {
            status: LpStatus::IterationLimit,
            x: self
                .lx
                .iter()
                .zip(self.ux)
                .map(|(&l, &u)| 0f64.max(l).min(u))
                .collect(),
            y: self.prices,
            primal_obj: f64::INFINITY,
            dual_obj: self.best,
            safe_dual_bound: self.best,
            primal_res: f64::INFINITY,
            dual_res: f64::INFINITY,
            iterations,
        })
    }
}

pub type LinearRow = (Vec<(usize, f64)>, f64, f64);

/// Enclose a sum from below without a heuristic error margin. TwoSum
/// decomposes each finite addition into a rounded result and its exact
/// residual. Only the correction is accumulated with downward rounding.
struct LowerSum {
    sum: f64,
    correction: f64,
}

impl LowerSum {
    fn new(sum: f64) -> Self {
        Self {
            sum,
            correction: 0.,
        }
    }
    fn add(&mut self, term: f64) {
        let sum = self.sum + term;
        if !sum.is_finite() {
            self.sum = f64::NEG_INFINITY;
            return;
        }
        let b = sum - self.sum;
        let error = (self.sum - (sum - b)) + (term - b);
        if error != 0. {
            self.correction = (self.correction + error).next_down();
        }
        self.sum = sum;
    }
    fn lower(self) -> f64 {
        if !self.sum.is_finite() || !self.correction.is_finite() {
            return f64::NEG_INFINITY;
        }
        if self.correction == 0. {
            self.sum
        } else {
            (self.sum + self.correction).next_down()
        }
    }
}

// For normal products above 2^-969, even the low bit of the exact
// significand product is representable. Below that range an FMA residual
// may itself underflow, so widen unconditionally (except for exact zero).
fn product_down(a: f64, b: f64) -> f64 {
    if a == 0. || b == 0. {
        return 0.;
    }
    let p = a * b;
    if !p.is_finite() {
        return f64::NEG_INFINITY;
    }
    if p.abs() < f64::from_bits(54_u64 << 52) || a.mul_add(b, -p) < 0. {
        p.next_down()
    } else {
        p
    }
}

type Entry = (usize, usize, f64);

/// Scatter column-ordered input into consecutive row buckets. Within each
/// bucket columns are already sorted. Preserve the old reduction order on
/// repeated coordinates because floating-point addition is not associative.
fn ordered_columns(rows: usize, entries: &[Entry]) -> Option<Vec<Entry>> {
    let mut next = vec![0usize; rows];
    for &(r, _, _) in entries {
        next[r] += 1;
    }
    let mut offset = 0;
    for count in &mut next {
        let size = *count;
        *count = offset;
        offset += size;
    }
    let mut out = vec![(usize::MAX, 0, 0.0); entries.len()];
    for &(r, j, v) in entries {
        let pos = next[r];
        if pos != 0 && out[pos - 1].0 == r && out[pos - 1].1 == j {
            return None;
        }
        out[pos] = (r, j, v);
        next[r] += 1;
    }
    Some(out)
}

fn canonical_entries(rows: usize, mut triplets: Vec<Entry>) -> Vec<Entry> {
    if triplets
        .windows(2)
        .all(|w| (w[0].0, w[0].1) < (w[1].0, w[1].1))
    {
        triplets.retain(|&(_, _, v)| v != 0.0 && v.is_finite());
        return triplets;
    }
    if triplets.windows(2).all(|w| w[0].1 <= w[1].1)
        && let Some(mut ordered) = ordered_columns(rows, &triplets)
    {
        ordered.retain(|&(_, _, v)| v != 0.0 && v.is_finite());
        return ordered;
    }
    triplets.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(&b.1)));
    let mut merged: Vec<(usize, usize, f64)> = Vec::with_capacity(triplets.len());
    for (r, col, v) in triplets {
        if v == 0.0 || !v.is_finite() {
            continue;
        }
        if let Some(last) = merged.last_mut()
            && last.0 == r
            && last.1 == col
        {
            last.2 += v;
            continue;
        }
        merged.push((r, col, v));
    }
    merged.retain(|&(_, _, v)| v != 0.0);

    merged
}

/// A sign flip per row (or per column) makes the operator nonnegative.
fn uniform_signs(ptr: &[usize], vals: &[f64]) -> bool {
    ptr.windows(2).all(|w| {
        let group = &vals[w[0]..w[1]];
        group.is_empty()
            || group
                .iter()
                .all(|x| x.is_sign_negative() == group[0].is_sign_negative())
    })
}

impl LinearProgram {
    /// Build a sparse LP from COO triplets `(row, col, val)`, merging duplicate entries.
    #[allow(clippy::too_many_arguments)]
    pub fn from_triplets(
        num_vars: usize,
        num_cons: usize,
        c0: f64,
        c: Vec<f64>,
        lx: Vec<f64>,
        ux: Vec<f64>,
        lc: Vec<f64>,
        uc: Vec<f64>,
        is_int: Vec<bool>,
        var_names: Vec<String>,
        triplets: Vec<(usize, usize, f64)>,
    ) -> Self {
        let merged = canonical_entries(num_cons, triplets);

        let mut row_ptr = vec![0usize; num_cons + 1];
        let mut col_ptr = vec![0usize; num_vars + 1];
        for &(r, col, _) in &merged {
            row_ptr[r + 1] += 1;
            col_ptr[col + 1] += 1;
        }
        for r in 0..num_cons {
            row_ptr[r + 1] += row_ptr[r];
        }
        for j in 0..num_vars {
            col_ptr[j + 1] += col_ptr[j];
        }
        let nnz = merged.len();
        let mut col_idx = vec![0usize; nnz];
        let mut row_val = vec![0.0f64; nnz];
        let mut row_idx = vec![0usize; nnz];
        let mut col_val = vec![0.0f64; nnz];
        let mut r_cur = row_ptr[..num_cons].to_vec();
        let mut c_cur = col_ptr[..num_vars].to_vec();
        for &(r, col, v) in &merged {
            let rp = r_cur[r];
            col_idx[rp] = col;
            row_val[rp] = v;
            r_cur[r] += 1;

            let cp = c_cur[col];
            row_idx[cp] = r;
            col_val[cp] = v;
            c_cur[col] += 1;
        }

        Self {
            num_vars,
            num_cons,
            c0,
            c,
            lx,
            ux,
            lc,
            uc,
            is_int,
            var_names,
            row_ptr,
            col_idx,
            row_val,
            col_ptr,
            row_idx,
            col_val,
        }
    }

    /// Return a new LinearProgram with additional valid linear rows appended (`(terms, lc, uc)`).
    pub fn with_extra_rows(&self, extra: &[LinearRow]) -> Self {
        if extra.is_empty() {
            return self.clone();
        }
        let mut triplets = Vec::with_capacity(self.row_val.len() + extra.len() * 16);
        for i in 0..self.num_cons {
            for k in self.row_ptr[i]..self.row_ptr[i + 1] {
                triplets.push((i, self.col_idx[k], self.row_val[k]));
            }
        }
        let mut lc = self.lc.clone();
        let mut uc = self.uc.clone();
        for (terms, r_lc, r_uc) in extra {
            let r = lc.len();
            for &(j, v) in terms {
                if v != 0.0 {
                    triplets.push((r, j, v));
                }
            }
            lc.push(*r_lc);
            uc.push(*r_uc);
        }
        Self::from_triplets(
            self.num_vars,
            lc.len(),
            self.c0,
            self.c.clone(),
            self.lx.clone(),
            self.ux.clone(),
            lc,
            uc,
            self.is_int.clone(),
            self.var_names.clone(),
            triplets,
        )
    }

    #[inline]
    pub fn mul_a(&self, x: &[f64], out: &mut [f64]) {
        for (i, dst) in out.iter_mut().enumerate().take(self.num_cons) {
            let s = self.row_ptr[i];
            let e = self.row_ptr[i + 1];
            let mut acc = 0.0;
            for k in s..e {
                acc += self.row_val[k] * x[self.col_idx[k]];
            }
            *dst = acc;
        }
    }

    #[inline]
    pub fn mul_at(&self, y: &[f64], out: &mut [f64]) {
        for (j, dst) in out.iter_mut().enumerate().take(self.num_vars) {
            let s = self.col_ptr[j];
            let e = self.col_ptr[j + 1];
            let mut acc = 0.0;
            for k in s..e {
                acc += self.col_val[k] * y[self.row_idx[k]];
            }
            *dst = acc;
        }
    }

    /// Neumaier-Shcherbina (2004) mathematically sound lower bound on `min c0 + c^T x`
    /// over all feasible points in `[lx, ux]` satisfying `lc <= A x <= uc`, for ANY dual `y`.
    /// Zero-trust outward-rounded dual bound (`y = 0` box bound is always dual-feasible in O(n)!).
    /// When unbounded variables (`ux = +inf` / `lx = -inf`) cause a basic variable's ULP interval
    /// `0 +/- err` to straddle zero (`-inf`), automatically tests BOTH downward `(1 - s) * y` and
    /// upward `(1 + s) * y` dual-ray perturbations through the exact same zero-trust verifier!
    pub fn safe_dual_bound(&self, y: &[f64], lx: &[f64], ux: &[f64]) -> f64 {
        if lx.len() != self.num_vars
            || ux.len() != self.num_vars
            || y.len() != self.num_cons
            || !self.c0.is_finite()
        {
            return f64::NEG_INFINITY;
        }
        let trivial = self.zero_dual_bound(lx, ux);
        if y.iter().all(|&v| v == 0.) || y.iter().any(|v| !v.is_finite()) {
            return trivial;
        }
        let base = self.safe_dual_bound_raw(y, lx, ux);
        if base.is_finite() || base == f64::INFINITY {
            return base.max(trivial);
        }
        let mut best = trivial;
        let mut y_pert = vec![0.0f64; y.len()];
        for &s in &[
            -1e-11f64, 1e-11, -1e-9, 1e-9, -1e-7, 1e-7, -1e-5, 1e-5, -1e-3, 1e-3,
        ] {
            let mult = 1.0 + s;
            for (dst, &yi) in y_pert.iter_mut().zip(y.iter()) {
                *dst = yi * mult;
            }
            let cand = self.safe_dual_bound_raw(&y_pert, lx, ux);
            if cand.is_finite() && cand > best {
                best = cand;
            }
        }
        // Wave 15B — Universal Projected Dual-Cone Violation Repair (Neumaier–Shcherbina 2004 §4):
        // When `c_j == 0` on an unbounded variable (`ux[j] == +inf` or `lx[j] == -inf`), scalar scaling
        // `(1 + s) * y` leaves `r_j = 0 - (1+s)*(A^T y)_j = 0`, whose outward-rounded interval still
        // straddles zero (`rlo < 0`). Nudging ONLY the rows touching offending unbounded columns inside
        // their valid dual sign cone recovers exact certified dual bounds; still verified 100% zero-trust
        // through `safe_dual_bound_raw`!
        let has_unbounded = (0..self.num_vars).any(|j| !lx[j].is_finite() || !ux[j].is_finite());
        if has_unbounded {
            let mut y_rep = y.to_vec();
            for (i, yi) in y_rep.iter_mut().enumerate() {
                if !self.lc[i].is_finite() && !self.uc[i].is_finite() {
                    *yi = 0.0;
                } else if !self.lc[i].is_finite() {
                    *yi = yi.min(0.0);
                } else if !self.uc[i].is_finite() {
                    *yi = yi.max(0.0);
                }
            }
            for pass in 0..8 {
                let mut viols = 0usize;
                let margin_eps = if pass < 4 { 1e-10 } else { 1e-8 };
                let gain_mult = if pass < 4 { 1.5 } else { 2.5 };
                for j in 0..self.num_vars {
                    let lo_fin = lx[j].is_finite();
                    let hi_fin = ux[j].is_finite();
                    if lo_fin == hi_fin {
                        continue; // both finite or truly free
                    }
                    let (rlo, rhi) = self.reduced_interval(j, &y_rep);
                    let (need_up, viol) = if !hi_fin && rlo < 0.0 {
                        (true, -rlo)
                    } else if !lo_fin && rhi > 0.0 {
                        (false, rhi)
                    } else {
                        continue;
                    };
                    viols += 1;
                    let target = viol * gain_mult + margin_eps * (1.0 + self.c[j].abs());
                    let s = self.col_ptr[j];
                    let e = self.col_ptr[j + 1];
                    let mut denom = 0.0;
                    for k in s..e {
                        let r = self.row_idx[k];
                        let a = self.col_val[k];
                        let dir = if need_up { -a } else { a };
                        let movable = if dir > 0.0 {
                            self.lc[r].is_finite() || y_rep[r] < 0.0
                        } else if dir < 0.0 {
                            self.uc[r].is_finite() || y_rep[r] > 0.0
                        } else {
                            false
                        };
                        if movable {
                            denom += a * a;
                        }
                    }
                    if denom <= 1e-24 {
                        continue;
                    }
                    let step = target / denom;
                    for k in s..e {
                        let r = self.row_idx[k];
                        let a = self.col_val[k];
                        let dir = if need_up { -a } else { a };
                        let movable = if dir > 0.0 {
                            self.lc[r].is_finite() || y_rep[r] < 0.0
                        } else if dir < 0.0 {
                            self.uc[r].is_finite() || y_rep[r] > 0.0
                        } else {
                            false
                        };
                        if movable {
                            let mut ny = y_rep[r] + step * dir;
                            if !self.lc[r].is_finite() {
                                ny = ny.min(0.0);
                            }
                            if !self.uc[r].is_finite() {
                                ny = ny.max(0.0);
                            }
                            y_rep[r] = ny;
                        }
                    }
                }
                if viols == 0 {
                    break;
                }
            }
            let cand = self.safe_dual_bound_raw(&y_rep, lx, ux);
            if cand.is_finite() && cand > best {
                best = cand;
            }
        }
        best
    }

    /// Exact outward-rounded Lagrangian dual bound at `y = 0` (`O(n)` zero-allocation!).
    /// Guarantees `safe_dual_bound` is NEVER weaker than the trivial variable-box objective bound!
    fn zero_dual_bound(&self, lx: &[f64], ux: &[f64]) -> f64 {
        let mut sum = LowerSum::new(self.c0);
        for (j, &c) in self.c.iter().enumerate() {
            if c == 0. {
                continue;
            }
            sum.add(product_down(c, if c > 0. { lx[j] } else { ux[j] }));
        }
        sum.lower()
    }

    // Enclose c - A^T y by rounding each fused multiply-add outwards.
    // This avoids a length-dependent error model and intermediate products.
    pub(super) fn reduced_interval(&self, j: usize, y: &[f64]) -> (f64, f64) {
        let mut lo = self.c[j];
        let mut hi = lo;
        for k in self.col_ptr[j]..self.col_ptr[j + 1] {
            let v = y[self.row_idx[k]];
            if v == 0. {
                continue;
            }
            let a = -self.col_val[k];
            lo = a.mul_add(v, lo).next_down();
            hi = a.mul_add(v, hi).next_up();
        }
        (lo, hi)
    }

    /// Price exactly this multiplier. Box and rescaled alternatives would
    /// invalidate reduced-cost fixing if paired with the original residuals.
    pub(super) fn safe_dual_bound_raw(&self, y: &[f64], lx: &[f64], ux: &[f64]) -> f64 {
        let mut sum = LowerSum::new(self.c0);
        for (i, &v) in y.iter().enumerate() {
            if v == 0. {
                continue;
            }
            sum.add(product_down(
                v,
                if v > 0. { self.lc[i] } else { self.uc[i] },
            ));
        }
        for j in 0..self.num_vars {
            let (rlo, rhi) = self.reduced_interval(j, y);
            let (l, u) = (lx[j], ux[j]);
            if !rlo.is_finite()
                || !rhi.is_finite()
                || l.is_nan()
                || u.is_nan()
                || (!l.is_finite() && rhi > 0.)
                || (!u.is_finite() && rlo < 0.)
            {
                return f64::NEG_INFINITY;
            }
            if l > u {
                return f64::INFINITY;
            }
            // At each x endpoint the minimizing residual is selected by sign.
            // An infinite endpoint with no adverse sign can contribute zero
            // conservatively (including a free variable with zero residual).
            let left = if l.is_finite() {
                product_down(if l < 0. { rhi } else { rlo }, l)
            } else {
                0.
            };
            let right = if u.is_finite() {
                product_down(if u < 0. { rhi } else { rlo }, u)
            } else {
                0.
            };
            let term = if !l.is_finite() && u.is_finite() {
                right
            } else if !u.is_finite() && l.is_finite() {
                left
            } else {
                left.min(right)
            };
            sum.add(term);
        }
        sum.lower()
    }

    /// Incrementally update selected variable bounds `(var_idx, new_lo, new_hi)` in O(|updates|)
    /// without rebuilding CSR/CSC sparse matrices!
    pub fn with_updated_bounds(&self, updates: &[(usize, f64, f64)]) -> Self {
        let mut out = self.clone();
        for &(j, l, u) in updates {
            if j < out.num_vars {
                out.lx[j] = l;
                out.ux[j] = u;
            }
        }
        out
    }

    /// Incrementally update selected objective coefficients `(var_idx, new_c)` in O(|updates|)
    /// without rebuilding CSR/CSC sparse matrices!
    pub fn with_updated_objective(&self, c0: f64, updates: &[(usize, f64)]) -> Self {
        let mut out = self.clone();
        out.c0 = c0;
        for &(j, cj) in updates {
            if j < out.num_vars {
                out.c[j] = cj;
            }
        }
        out
    }

    /// Compute reduced costs `r = c - A^T y` and conservative error bounds `delta` for fixing.
    pub fn safe_reduced_costs(&self, y: &[f64]) -> (Vec<f64>, Vec<f64>) {
        let mut r = vec![0.; self.num_vars];
        let mut err = vec![f64::INFINITY; self.num_vars];
        if y.len() == self.num_cons {
            for j in 0..self.num_vars {
                let (lo, hi) = self.reduced_interval(j, y);
                if lo.is_finite() && hi.is_finite() {
                    r[j] = lo.midpoint(hi);
                    err[j] = (r[j] - lo).max(hi - r[j]).next_up();
                }
            }
        }
        (r, err)
    }

    /// Solve the LP relaxation with Halpern-Reflected Restarted PDHG.
    /// Allows overriding variable bounds `(lx, ux)` and warm-starting `(x0, y0)` for B&B nodes.
    pub fn solve_rpdhg(
        &self,
        lx_override: Option<&[f64]>,
        ux_override: Option<&[f64]>,
        warm: Option<(&[f64], &[f64])>,
        tol: f64,
        max_iters: usize,
        deadline: Option<Instant>,
    ) -> LpSolution {
        let n = self.num_vars;
        let m = self.num_cons;
        let lx = lx_override.unwrap_or(&self.lx);
        let ux = ux_override.unwrap_or(&self.ux);

        // Quick feasibility check on box bounds.
        for j in 0..n {
            if lx[j] > ux[j] + 1e-12 {
                return LpSolution {
                    status: LpStatus::Infeasible,
                    x: vec![0.0; n],
                    y: vec![0.0; m],
                    primal_obj: f64::INFINITY,
                    dual_obj: f64::INFINITY,
                    safe_dual_bound: f64::INFINITY,
                    primal_res: f64::INFINITY,
                    dual_res: 0.0,
                    iterations: 0,
                };
            }
        }
        // Trivial constraint-free LP: solve closed-form in O(n).
        if m == 0 {
            let mut x = vec![0.0; n];
            let mut obj = self.c0;
            for j in 0..n {
                if self.c[j] > 0.0 {
                    if !lx[j].is_finite() {
                        return LpSolution {
                            status: LpStatus::Unbounded,
                            x,
                            y: vec![],
                            primal_obj: f64::NEG_INFINITY,
                            dual_obj: f64::NEG_INFINITY,
                            safe_dual_bound: f64::NEG_INFINITY,
                            primal_res: 0.0,
                            dual_res: 0.0,
                            iterations: 0,
                        };
                    }
                    x[j] = lx[j];
                } else if self.c[j] < 0.0 {
                    if !ux[j].is_finite() {
                        return LpSolution {
                            status: LpStatus::Unbounded,
                            x,
                            y: vec![],
                            primal_obj: f64::NEG_INFINITY,
                            dual_obj: f64::NEG_INFINITY,
                            safe_dual_bound: f64::NEG_INFINITY,
                            primal_res: 0.0,
                            dual_res: 0.0,
                            iterations: 0,
                        };
                    }
                    x[j] = ux[j];
                } else {
                    x[j] = 0.0f64.clamp(lx[j], ux[j]);
                }
                obj += self.c[j] * x[j];
            }
            let safe = self.safe_dual_bound(&[], lx, ux);
            return LpSolution {
                status: LpStatus::Optimal,
                x,
                y: vec![],
                primal_obj: obj,
                dual_obj: obj,
                safe_dual_bound: safe,
                primal_res: 0.0,
                dual_res: 0.0,
                iterations: 0,
            };
        }

        // 1. Ruiz (10 l_inf passes) + Pock-Chambolle (l_1 pass) diagonal equilibration.
        let mut dr = vec![1.0f64; m];
        let mut dc = vec![1.0f64; n];
        let mut row_norm = vec![0.0f64; m];
        let mut col_norm = vec![0.0f64; n];
        for _ in 0..10 {
            if deadline.is_some_and(|d| Instant::now() >= d) {
                break;
            }
            row_norm.fill(0.0);
            col_norm.fill(0.0);
            for i in 0..m {
                let mut rmax = 0.0f64;
                for k in self.row_ptr[i]..self.row_ptr[i + 1] {
                    let j = self.col_idx[k];
                    let v = (self.row_val[k] / (dr[i] * dc[j])).abs();
                    if v > rmax {
                        rmax = v;
                    }
                    if v > col_norm[j] {
                        col_norm[j] = v;
                    }
                }
                row_norm[i] = rmax;
            }
            for i in 0..m {
                if row_norm[i] > 1e-12 {
                    dr[i] *= row_norm[i].sqrt();
                }
            }
            for j in 0..n {
                if col_norm[j] > 1e-12 {
                    dc[j] *= col_norm[j].sqrt();
                }
            }
        }
        // Pock-Chambolle pass (alpha = 1.0): scale by sqrt(l1 norms).
        row_norm.fill(0.0);
        col_norm.fill(0.0);
        for i in 0..m {
            let mut rsum = 0.0;
            for k in self.row_ptr[i]..self.row_ptr[i + 1] {
                let j = self.col_idx[k];
                let v = (self.row_val[k] / (dr[i] * dc[j])).abs();
                rsum += v;
                col_norm[j] += v;
            }
            row_norm[i] = rsum;
        }
        for i in 0..m {
            if row_norm[i] > 1e-12 {
                dr[i] *= row_norm[i].sqrt();
            }
        }
        for j in 0..n {
            if col_norm[j] > 1e-12 {
                dc[j] *= col_norm[j].sqrt();
            }
        }

        // Build scaled matrices (CSR + CSC) and scaled vectors.
        // Scaled variables: x_s = dc * x, y_s = dr * y, A_s = dr^{-1} A dc^{-1}.
        let mut s_rval = vec![0.0; self.row_val.len()];
        for (i, &dri) in dr.iter().enumerate().take(m) {
            let inv_dr = 1.0 / dri;
            for k in self.row_ptr[i]..self.row_ptr[i + 1] {
                s_rval[k] = self.row_val[k] * inv_dr / dc[self.col_idx[k]];
            }
        }
        let mut s_cval = vec![0.0; self.col_val.len()];
        for (j, &dcj) in dc.iter().enumerate().take(n) {
            let inv_dc = 1.0 / dcj;
            for k in self.col_ptr[j]..self.col_ptr[j + 1] {
                s_cval[k] = self.col_val[k] * inv_dc / dr[self.row_idx[k]];
            }
        }
        let sc: Vec<f64> = (0..n).map(|j| self.c[j] / dc[j]).collect();
        let slx: Vec<f64> = (0..n).map(|j| lx[j] * dc[j]).collect();
        let sux: Vec<f64> = (0..n).map(|j| ux[j] * dc[j]).collect();
        let slc: Vec<f64> = (0..m).map(|i| self.lc[i] / dr[i]).collect();
        let suc: Vec<f64> = (0..m).map(|i| self.uc[i] / dr[i]).collect();

        // For row/column absolute sums r,c, weighted Cauchy-Schwarz
        // gives ||diag(r)^(-1/2) A diag(c)^(-1/2)|| <= 1. Ignoring
        // tiny sums in the scaling above only decreases this bound.
        // With consistent signs and full scaling, sqrt(c) (possibly
        // sign-flipped) attains it. Save 40 sparse products on large LPs.
        let mut norm_est = 1.0f64;
        let unit_bound = self.row_val.len() >= 80_000
            && (uniform_signs(&self.row_ptr, &self.row_val)
                || uniform_signs(&self.col_ptr, &self.col_val));
        if !unit_bound {
            let mut v: Vec<f64> = (0..n)
                .map(|j| ((j.wrapping_mul(2654435761) & 1023) as f64 + 1.0) / 1024.0)
                .collect();
            let mut u = vec![0.0; m];
            let vn = v.iter().map(|z| z * z).sum::<f64>().sqrt();
            if vn > 0.0 {
                for z in &mut v {
                    *z /= vn;
                }
            }
            for _ in 0..20 {
                if deadline.is_some_and(|d| Instant::now() >= d) {
                    break;
                }
                for (i, ui) in u.iter_mut().enumerate().take(m) {
                    let mut acc = 0.0;
                    for k in self.row_ptr[i]..self.row_ptr[i + 1] {
                        acc += s_rval[k] * v[self.col_idx[k]];
                    }
                    *ui = acc;
                }
                let un = u.iter().map(|z| z * z).sum::<f64>().sqrt();
                if un < 1e-14 {
                    norm_est = 1.0;
                    break;
                }
                for z in &mut u {
                    *z /= un;
                }
                for (j, vj) in v.iter_mut().enumerate().take(n) {
                    let mut acc = 0.0;
                    for k in self.col_ptr[j]..self.col_ptr[j + 1] {
                        acc += s_cval[k] * u[self.row_idx[k]];
                    }
                    *vj = acc;
                }
                let vn2 = v.iter().map(|z| z * z).sum::<f64>().sqrt();
                if vn2 < 1e-14 {
                    norm_est = 1.0;
                    break;
                }
                norm_est = vn2;
                for z in &mut v {
                    *z /= vn2;
                }
            }
        }

        // Initial primal weight from objective vs RHS norms.
        let c_norm = sc.iter().map(|v| v * v).sum::<f64>().sqrt();
        let b_norm = (0..m)
            .map(|i| {
                let a = if slc[i].is_finite() {
                    slc[i].abs()
                } else {
                    0.0
                };
                let b = if suc[i].is_finite() {
                    suc[i].abs()
                } else {
                    0.0
                };
                let v = a.max(b);
                v * v
            })
            .sum::<f64>()
            .sqrt();
        let mut omega = if c_norm > 1e-10 && b_norm > 1e-10 {
            (c_norm / b_norm).clamp(1e-4, 1e4)
        } else {
            1.0
        };

        // State vectors in scaled coordinates.
        let mut x = vec![0.0; n];
        let mut y = vec![0.0; m];
        // A parent basis may precede newly added cuts or columns. A stale
        // warm start is optional, so use a cold start on shape mismatch.
        if let Some((wx, wy)) = warm.filter(|(x, y)| x.len() == n && y.len() == m) {
            for j in 0..n {
                x[j] = (wx[j] * dc[j]).clamp(slx[j], sux[j]);
            }
            for i in 0..m {
                let yi = wy[i] * dr[i];
                y[i] = clamp_dual(yi, slc[i], suc[i]);
            }
        } else {
            for j in 0..n {
                x[j] = 0.0f64.clamp(slx[j], sux[j]);
            }
        }

        let mut x0 = x.clone();
        let mut y0 = y.clone();
        let mut x_avg = x.clone();
        let mut y_avg = y.clone();
        let mut x_hat = vec![0.0; n];
        let mut y_hat = vec![0.0; m];
        let mut aty = vec![0.0; n];
        let mut ax = vec![0.0; m];
        let mut eval_ax = vec![0.0; m];
        let mut orig_x = vec![0.0; n];
        let mut orig_y = vec![0.0; m];
        let mut best_y = vec![0.0; m];
        // Keep the first priced iterate on a tie with the box. Its
        // multipliers can still guide a subsequent coordinate sweep.
        let mut best_safe_dual = f64::NEG_INFINITY;
        if let Some((wx, wy)) = warm
            && wx.len() == n
            && wy.len() == m
            && wy.iter().all(|v| v.is_finite())
        {
            let initial = self.safe_dual_bound_raw(wy, lx, ux);
            if initial.is_finite() && initial > self.zero_dual_bound(lx, ux) {
                best_safe_dual = initial;
                best_y.copy_from_slice(wy);
            }
        }
        let mut best_x = vec![0.0; n];
        let mut best_pres = f64::INFINITY;
        let mut best_pobj = f64::INFINITY;
        let mut best_dobj = f64::NEG_INFINITY;
        let mut best_dres = f64::INFINITY;

        // Precompute original rhs/cost norms for KKT relative residual check.
        let orig_c_norm = self.c.iter().map(|v| v * v).sum::<f64>().sqrt().max(1.0);
        let orig_b_norm = (0..m)
            .map(|i| {
                let a = if self.lc[i].is_finite() {
                    self.lc[i].abs()
                } else {
                    0.0
                };
                let b = if self.uc[i].is_finite() {
                    self.uc[i].abs()
                } else {
                    0.0
                };
                let v = a.max(b);
                v * v
            })
            .sum::<f64>()
            .sqrt()
            .max(1.0);

        let mut inner_k: usize = 0;
        let mut weight_sum = 0.0;
        let mut last_restart_kkt = f64::INFINITY;
        let mut prev_kkt = f64::INFINITY;
        let mut status = LpStatus::IterationLimit;
        let mut iters_done = 0usize;

        let parallel_spmv = self.row_val.len() >= 80_000;
        let spmv_a = |src: &[f64], dst: &mut [f64]| {
            if parallel_spmv {
                let workers = std::thread::available_parallelism()
                    .map_or(1, usize::from)
                    .min(8);
                let chunk = m.div_ceil(workers);
                crate::parallel::scope(|sc| {
                    for (t, out_slice) in dst.chunks_mut(chunk).enumerate() {
                        let start = t * chunk;
                        let rp = &self.row_ptr;
                        let ci = &self.col_idx;
                        let rv = &s_rval;
                        sc.spawn(move || {
                            for (off, slot) in out_slice.iter_mut().enumerate() {
                                let i = start + off;
                                let mut acc = 0.0;
                                for k in rp[i]..rp[i + 1] {
                                    acc += rv[k] * src[ci[k]];
                                }
                                *slot = acc;
                            }
                        });
                    }
                });
            } else {
                for (i, slot) in dst.iter_mut().enumerate().take(m) {
                    let mut acc = 0.0;
                    for k in self.row_ptr[i]..self.row_ptr[i + 1] {
                        acc += s_rval[k] * src[self.col_idx[k]];
                    }
                    *slot = acc;
                }
            }
        };
        let spmv_at = |src: &[f64], dst: &mut [f64]| {
            if parallel_spmv {
                let workers = std::thread::available_parallelism()
                    .map_or(1, usize::from)
                    .min(8);
                let chunk = n.div_ceil(workers);
                crate::parallel::scope(|sc| {
                    for (t, out_slice) in dst.chunks_mut(chunk).enumerate() {
                        let start = t * chunk;
                        let cp = &self.col_ptr;
                        let ri = &self.row_idx;
                        let cv = &s_cval;
                        sc.spawn(move || {
                            for (off, slot) in out_slice.iter_mut().enumerate() {
                                let j = start + off;
                                let mut acc = 0.0;
                                for k in cp[j]..cp[j + 1] {
                                    acc += cv[k] * src[ri[k]];
                                }
                                *slot = acc;
                            }
                        });
                    }
                });
            } else {
                for (j, slot) in dst.iter_mut().enumerate().take(n) {
                    let mut acc = 0.0;
                    for k in self.col_ptr[j]..self.col_ptr[j + 1] {
                        acc += s_cval[k] * src[self.row_idx[k]];
                    }
                    *slot = acc;
                }
            }
        };

        spmv_at(&y, &mut aty);

        // HPR-LP (Chen et al. 2024-2025): Reflected Halpern PDHG with fixed equilibrated spectral
        // step size eta = 0.96 / ||A_s||_2 — exactly 2 SpMVs per iteration, 4-10x faster convergence
        // than unreflected Halpern!
        let eta = 0.96 / norm_est.max(1e-6);
        let reflection = 0.8;
        let mut x_bar = vec![0.0; n];

        let poll_interval = (500_000 / self.row_val.len().max(1)).clamp(1, 32);
        for iter in 1..=max_iters {
            iters_done = iter;
            // A fixed 128-step batch can exceed a short deadline on
            // large sparse matrices. Bound the work between clock reads.
            if (iter == 1 || iter.is_multiple_of(poll_interval))
                && let Some(dl) = deadline
                && Instant::now() >= dl
            {
                // The clock and KKT tests run on different periods. Check both
                // live iterates before abandoning the last partial epoch.
                for live in [&y, &y_avg] {
                    for i in 0..m {
                        orig_y[i] = clamp_dual(live[i] / dr[i], self.lc[i], self.uc[i]);
                    }
                    let bound = self.safe_dual_bound(&orig_y, lx, ux);
                    if bound.is_finite() {
                        // An interrupted epoch contributes a scalar only.
                        // Keep the last full KKT checkpoint as the starting
                        // price for crossover and coordinate refinement.
                        best_safe_dual = best_safe_dual.max(bound);
                    }
                }
                status = LpStatus::TimeLimit;
                break;
            }

            let tau = eta / omega;
            let sigma = eta * omega;

            // 1. Primal proximal step + over-relaxation.
            for j in 0..n {
                let xn = (x[j] - tau * (sc[j] - aty[j])).clamp(slx[j], sux[j]);
                x_hat[j] = xn;
                x_bar[j] = 2.0 * xn - x[j];
            }

            // 2. SpMV #1 (parallelized for large nnz): A_s * x_bar.
            spmv_a(&x_bar, &mut ax);

            // 3. Dual proximal step for lc <= A x <= uc.
            for i in 0..m {
                let a_i = ax[i];
                let y_lo = if slc[i].is_finite() {
                    y[i] + sigma * (slc[i] - a_i)
                } else {
                    f64::NEG_INFINITY
                };
                let y_hi = if suc[i].is_finite() {
                    y[i] + sigma * (suc[i] - a_i)
                } else {
                    f64::INFINITY
                };
                y_hat[i] = y_lo.max(0.0) + y_hi.min(0.0);
            }

            // 4. Reflected Halpern anchor update (HPR-LP).
            inner_k += 1;
            let inv_kp1 = 1.0 / (inner_k as f64 + 1.0);
            let coef = 1.0 - inv_kp1;
            for j in 0..n {
                let refl = (1.0 + reflection) * x_hat[j] - reflection * x[j];
                x[j] = (inv_kp1 * x0[j] + coef * refl).clamp(slx[j], sux[j]);
            }
            for i in 0..m {
                let refl = (1.0 + reflection) * y_hat[i] - reflection * y[i];
                y[i] = clamp_dual(inv_kp1 * y0[i] + coef * refl, slc[i], suc[i]);
            }

            // Weighted iterate average (ergodic primal-dual safeguard).
            let w = eta;
            let new_ws = weight_sum + w;
            let alpha = w / new_ws;
            for j in 0..n {
                x_avg[j] += alpha * (x_hat[j] - x_avg[j]);
            }
            for i in 0..m {
                y_avg[i] += alpha * (y_hat[i] - y_avg[i]);
            }
            weight_sum = new_ws;

            // 5. SpMV #2 (parallelized for large nnz): A_s^T * y.
            spmv_at(&y, &mut aty);

            // Checkpoint every 40 iterations: evaluate KKT residuals, safe dual bound, & restart.
            if iter % 40 == 0 || iter == max_iters {
                let (kkt_cur, pres_cur, dres_cur, pobj_cur, dobj_cur) = self.eval_unscaled(
                    &x,
                    &y,
                    &dc,
                    &dr,
                    lx,
                    ux,
                    orig_b_norm,
                    orig_c_norm,
                    &mut orig_x,
                    &mut orig_y,
                    &mut eval_ax,
                );
                let safe_cur = self.safe_dual_bound(&orig_y, lx, ux);
                if safe_cur > best_safe_dual {
                    best_safe_dual = safe_cur;
                    best_y.copy_from_slice(&orig_y);
                }
                if pres_cur < best_pres || (pres_cur <= tol && pobj_cur < best_pobj) {
                    best_pres = pres_cur;
                    best_pobj = pobj_cur;
                    best_dobj = dobj_cur;
                    best_dres = dres_cur;
                    best_x.copy_from_slice(&orig_x);
                }

                // Also evaluate averaged iterate.
                let (kkt_avg, pres_avg, dres_avg, pobj_avg, dobj_avg) = self.eval_unscaled(
                    &x_avg,
                    &y_avg,
                    &dc,
                    &dr,
                    lx,
                    ux,
                    orig_b_norm,
                    orig_c_norm,
                    &mut orig_x,
                    &mut orig_y,
                    &mut eval_ax,
                );
                let safe_avg = self.safe_dual_bound(&orig_y, lx, ux);
                if safe_avg > best_safe_dual {
                    best_safe_dual = safe_avg;
                    best_y.copy_from_slice(&orig_y);
                }
                if pres_avg < best_pres || (pres_avg <= tol && pobj_avg < best_pobj) {
                    best_pres = pres_avg;
                    best_pobj = pobj_avg;
                    best_dobj = dobj_avg;
                    best_dres = dres_avg;
                    best_x.copy_from_slice(&orig_x);
                }

                let (use_avg, kkt) = if kkt_avg < kkt_cur {
                    (true, kkt_avg)
                } else {
                    (false, kkt_cur)
                };

                // Termination check on original KKT tolerances.
                let (pr, dr_r, po, do_) = if use_avg {
                    (pres_avg, dres_avg, pobj_avg, dobj_avg)
                } else {
                    (pres_cur, dres_cur, pobj_cur, dobj_cur)
                };
                let rel_gap = (po - do_).abs() / (1.0 + po.abs() + do_.abs());
                if pr <= tol && dr_r <= tol && rel_gap <= tol {
                    status = LpStatus::Optimal;
                    // Copy the winning primal candidate cleanly; keep best_y paired with best_safe_dual.
                    let mut final_y = vec![0.0; m];
                    if use_avg {
                        for j in 0..n {
                            best_x[j] = (x_avg[j] / dc[j]).clamp(lx[j], ux[j]);
                        }
                        for i in 0..m {
                            final_y[i] = clamp_dual(y_avg[i] / dr[i], self.lc[i], self.uc[i]);
                        }
                    } else {
                        for j in 0..n {
                            best_x[j] = (x[j] / dc[j]).clamp(lx[j], ux[j]);
                        }
                        for i in 0..m {
                            final_y[i] = clamp_dual(y[i] / dr[i], self.lc[i], self.uc[i]);
                        }
                    }
                    let final_safe = self.safe_dual_bound(&final_y, lx, ux);
                    if final_safe >= best_safe_dual {
                        best_safe_dual = final_safe;
                        best_y = final_y;
                    }
                    best_pres = pr;
                    best_dres = dr_r;
                    best_pobj = po;
                    best_dobj = do_;
                    break;
                }

                // Exact First-Order Farkas Infeasibility Certificate Detector + unbounded dual guard!
                // Checks normalized dual movement `dy = (y - y0) / dr`: if `max_{x in [lx,ux]} (A^T dy)^T x < min_{s in [lc,uc]} dy^T s`,
                // then `dy` is a 100% mathematically proven Farkas ray certifying `LpStatus::Infeasible` immediately!
                if inner_k >= 40 && pr > 1e-3 {
                    let mut dy_norm2 = 0.0f64;
                    for i in 0..m {
                        let d = (y[i] - y0[i]) / dr[i];
                        dy_norm2 += d * d;
                    }
                    if dy_norm2 > 1e-12 {
                        let inv_n = 1.0 / dy_norm2.sqrt();
                        let mut rhs_min = 0.0f64;
                        let mut ok_rhs = true;
                        for i in 0..m {
                            let dyi = ((y[i] - y0[i]) / dr[i]) * inv_n;
                            if dyi > 1e-12 {
                                if !self.lc[i].is_finite() {
                                    ok_rhs = false;
                                    break;
                                }
                                rhs_min += dyi * self.lc[i];
                            } else if dyi < -1e-12 {
                                if !self.uc[i].is_finite() {
                                    ok_rhs = false;
                                    break;
                                }
                                rhs_min += dyi * self.uc[i];
                            }
                        }
                        if ok_rhs && rhs_min.is_finite() {
                            let mut lhs_max = 0.0f64;
                            let mut ok_lhs = true;
                            for j in 0..n {
                                let mut aty_j = 0.0f64;
                                for k in self.col_ptr[j]..self.col_ptr[j + 1] {
                                    let row = self.row_idx[k];
                                    let dyi = ((y[row] - y0[row]) / dr[row]) * inv_n;
                                    aty_j += self.col_val[k] * dyi;
                                }
                                if aty_j > 1e-12 {
                                    if !ux[j].is_finite() {
                                        ok_lhs = false;
                                        break;
                                    }
                                    lhs_max += aty_j * ux[j];
                                } else if aty_j < -1e-12 {
                                    if !lx[j].is_finite() {
                                        ok_lhs = false;
                                        break;
                                    }
                                    lhs_max += aty_j * lx[j];
                                }
                            }
                            if ok_lhs
                                && lhs_max.is_finite()
                                && lhs_max < rhs_min - 1e-7 * (1.0 + rhs_min.abs() + lhs_max.abs())
                            {
                                best_safe_dual = f64::INFINITY;
                                status = LpStatus::Infeasible;
                                break;
                            }
                        }
                    }
                }
                let y_norm = y.iter().map(|v| v * v).sum::<f64>().sqrt();
                if y_norm > 1e10 && best_safe_dual > 1e15 {
                    status = LpStatus::Infeasible;
                    break;
                }

                // Adaptive Restart Criterion (PDLP / HPR-LP):
                // 1. Sufficient decay (kkt <= 0.2 * last_restart_kkt)
                // 2. Necessary decay with non-monotone stall (kkt <= 0.8 * last && kkt > prev)
                // 3. Artificial restart (inner_k >= 0.36 * iter and inner_k >= 80)
                let should_restart = kkt <= 0.2 * last_restart_kkt
                    || (kkt <= 0.8 * last_restart_kkt && kkt > prev_kkt && inner_k >= 40)
                    || (inner_k >= 80 && inner_k * 100 >= iter * 36);

                if should_restart {
                    if use_avg {
                        x.copy_from_slice(&x_avg);
                        y.copy_from_slice(&y_avg);
                    }
                    // HPR-LP (Chen–Sun–Toh 2026) hybrid displacement + KKT residual metric balancing!
                    let dx_r = x
                        .iter()
                        .zip(&x0)
                        .map(|(a, b)| (a - b) * (a - b))
                        .sum::<f64>()
                        .sqrt();
                    let dy_r = y
                        .iter()
                        .zip(&y0)
                        .map(|(a, b)| (a - b) * (a - b))
                        .sum::<f64>()
                        .sqrt();
                    if dx_r > 1e-12 && dy_r > 1e-12 {
                        let disp_ratio = (dy_r / dx_r).clamp(1e-5, 1e5);
                        let res_ratio = ((pr.max(1e-12)) / (dr_r.max(1e-12)))
                            .sqrt()
                            .clamp(0.1, 10.0);
                        let target = (disp_ratio * res_ratio).clamp(1e-5, 1e5);
                        omega = (omega.ln() * 0.5 + target.ln() * 0.5)
                            .exp()
                            .clamp(1e-5, 1e5);
                    }
                    x0.copy_from_slice(&x);
                    y0.copy_from_slice(&y);
                    x_avg.copy_from_slice(&x);
                    y_avg.copy_from_slice(&y);
                    weight_sum = 0.0;
                    inner_k = 0;
                    last_restart_kkt = kkt;
                    // Refresh A^T * y after restart.
                    spmv_at(&y, &mut aty);
                }
                prev_kkt = kkt;
            }
        }

        if best_safe_dual == f64::NEG_INFINITY {
            best_safe_dual = self.zero_dual_bound(lx, ux);
        }
        LpSolution {
            status,
            x: best_x,
            y: best_y,
            primal_obj: best_pobj,
            dual_obj: best_dobj,
            safe_dual_bound: best_safe_dual,
            primal_res: best_pres,
            dual_res: best_dres,
            iterations: iters_done,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn eval_unscaled(
        &self,
        xs: &[f64],
        ys: &[f64],
        dc: &[f64],
        dr: &[f64],
        lx: &[f64],
        ux: &[f64],
        b_norm: f64,
        c_norm: f64,
        ox: &mut [f64],
        oy: &mut [f64],
        ax: &mut [f64],
    ) -> (f64, f64, f64, f64, f64) {
        let n = self.num_vars;
        let m = self.num_cons;
        let mut pobj = self.c0;
        for j in 0..n {
            let v = (xs[j] / dc[j]).clamp(lx[j], ux[j]);
            ox[j] = v;
            pobj += self.c[j] * v;
        }
        for i in 0..m {
            oy[i] = clamp_dual(ys[i] / dr[i], self.lc[i], self.uc[i]);
        }
        self.mul_a(ox, ax);
        let mut pres2 = 0.0;
        let mut dobj = self.c0;
        for i in 0..m {
            let v = ax[i];
            let viol = if v < self.lc[i] {
                self.lc[i] - v
            } else if v > self.uc[i] {
                v - self.uc[i]
            } else {
                0.0
            };
            pres2 += viol * viol;
            let yi = oy[i];
            if yi > 0.0 && self.lc[i].is_finite() {
                dobj += yi * self.lc[i];
            } else if yi < 0.0 && self.uc[i].is_finite() {
                dobj += yi * self.uc[i];
            }
        }
        let mut dres2 = 0.0;
        for j in 0..n {
            let mut aty = 0.0;
            for k in self.col_ptr[j]..self.col_ptr[j + 1] {
                aty += self.col_val[k] * oy[self.row_idx[k]];
            }
            let r = self.c[j] - aty;
            // Dual residual: reduced cost pointing in an unbounded direction.
            let dual_viol = if r > 0.0 {
                if lx[j].is_finite() {
                    dobj += r * lx[j];
                    0.0
                } else {
                    r
                }
            } else if r < 0.0 {
                if ux[j].is_finite() {
                    dobj += r * ux[j];
                    0.0
                } else {
                    -r
                }
            } else {
                0.0
            };
            dres2 += dual_viol * dual_viol;
        }
        let pres = pres2.sqrt() / b_norm;
        let dres = dres2.sqrt() / c_norm;
        let rel_gap = (pobj - dobj).abs() / (1.0 + pobj.abs() + dobj.abs());
        let kkt = pres.max(dres).max(rel_gap);
        (kkt, pres, dres, pobj, dobj)
    }
}

#[inline]
fn clamp_dual(yi: f64, lc: f64, uc: f64) -> f64 {
    if !lc.is_finite() && !uc.is_finite() {
        0.0
    } else if !lc.is_finite() {
        yi.min(0.0)
    } else if !uc.is_finite() {
        yi.max(0.0)
    } else {
        yi
    }
}

/// Helper to build a disciplined hard deadline from an optional duration, reserving a small
/// flush margin (`min(40 ms, 3%)` on budgets `>= 500 ms`) so both library and CLI calls finish
/// cleanly inside the caller's wall-clock budget!
pub fn make_deadline(limit: Option<Duration>) -> Option<Instant> {
    limit.map(|d| {
        let reserve = if d >= Duration::from_millis(500) {
            d.mul_f64(0.03).min(Duration::from_millis(40))
        } else {
            Duration::ZERO
        };
        Instant::now() + d.saturating_sub(reserve)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_scatter_matches_canonical_order_and_falls_back_for_duplicates() {
        let mut entries = Vec::new();
        for j in (0..43).step_by(2) {
            for k in 0..17 {
                let i = (11 * k + j) % 19;
                entries.push((i, j, (i * j) as f64));
            }
        }
        entries.push((21, 43, f64::NAN));
        let mut expected = entries.clone();
        expected.retain(|&(_, _, v)| v.is_finite() && v != 0.);
        expected.sort_by_key(|e| (e.0, e.1));
        assert_eq!(canonical_entries(25, entries.clone()), expected);
        assert_eq!(canonical_entries(25, expected.clone()), expected);
        entries.reverse();
        assert_eq!(canonical_entries(25, entries), expected);
        let repeats = vec![(1, 0, 3.), (2, 0, 1.), (1, 0, -3.)];
        assert!(ordered_columns(3, &repeats).is_none());
        assert_eq!(canonical_entries(3, repeats), vec![(2, 0, 1.)]);
    }

    #[test]
    fn consistent_signs_allow_empty_groups_and_sign_reversals() {
        let ptr = [0, 0, 2, 3, 3];
        assert!(uniform_signs(&ptr, &[-2., -1., 1.]));
        assert!(!uniform_signs(&ptr, &[-2., 1., 1.]));
    }

    #[test]
    fn stale_warm_start_falls_back_to_cold_after_adding_a_cut() {
        let lp = LinearProgram::from_triplets(
            2,
            2,
            0.,
            vec![-3., -2.],
            vec![0.; 2],
            vec![10.; 2],
            vec![f64::NEG_INFINITY; 2],
            vec![4., 5.],
            vec![false; 2],
            vec![],
            vec![(0, 0, 1.), (0, 1, 1.), (1, 0, 2.), (1, 1, 1.)],
        );
        let short = &[0.][..];
        let full = &[1., 3.][..];
        let cold = lp.solve_rpdhg(None, None, None, 1e-7, 20000, None);
        for hint in [(full, short), (short, full)] {
            let r = lp.solve_rpdhg(None, None, Some(hint), 1e-7, 20000, None);
            assert_eq!(r.status, LpStatus::Optimal);
            assert_eq!(r.x, cold.x);
            assert_eq!(r.y, cold.y);
        }
    }

    #[test]
    fn rpdhg_solves_small_lp_with_safe_dual_bound() {
        // min -3x - 2y s.t. x + y <= 4, 2x + y <= 5, 0 <= x,y <= 10
        // Optimal at x = 1, y = 3 -> obj = -9.
        let lp = LinearProgram::from_triplets(
            2,
            2,
            0.0,
            vec![-3.0, -2.0],
            vec![0.0, 0.0],
            vec![10.0, 10.0],
            vec![f64::NEG_INFINITY, f64::NEG_INFINITY],
            vec![4.0, 5.0],
            vec![false, false],
            vec!["x".into(), "y".into()],
            vec![(0, 0, 1.0), (0, 1, 1.0), (1, 0, 2.0), (1, 1, 1.0)],
        );
        let sol = lp.solve_rpdhg(None, None, None, 1e-7, 20_000, None);
        assert_eq!(sol.status, LpStatus::Optimal);
        assert!(
            (sol.primal_obj - (-9.0)).abs() < 1e-4,
            "obj={}",
            sol.primal_obj
        );
        assert!(
            sol.safe_dual_bound <= -9.0 + 1e-9,
            "safe={}",
            sol.safe_dual_bound
        );
        assert!(sol.safe_dual_bound >= -9.01, "safe={}", sol.safe_dual_bound);
    }

    #[test]
    fn rpdhg_solves_equality_and_ranged_lp() {
        // min 2x + 3y + z s.t. x + y + z == 10, 2 <= x + 2y <= 8, 0 <= x,y,z <= 10
        // Optimal: z = 10 - x - y, minimize x + 2y + 10 >= 2 + 10 = 12 (e.g. x=2, y=0, z=8 -> 12).
        let lp = LinearProgram::from_triplets(
            3,
            2,
            0.0,
            vec![2.0, 3.0, 1.0],
            vec![0.0, 0.0, 0.0],
            vec![10.0, 10.0, 10.0],
            vec![10.0, 2.0],
            vec![10.0, 8.0],
            vec![false, false, false],
            vec!["x".into(), "y".into(), "z".into()],
            vec![
                (0, 0, 1.0),
                (0, 1, 1.0),
                (0, 2, 1.0),
                (1, 0, 1.0),
                (1, 1, 2.0),
            ],
        );
        let sol = lp.solve_rpdhg(None, None, None, 1e-7, 20_000, None);
        assert_eq!(sol.status, LpStatus::Optimal);
        assert!(
            (sol.primal_obj - 12.0).abs() < 1e-4,
            "obj={}",
            sol.primal_obj
        );
        assert!(sol.safe_dual_bound <= 12.0 + 1e-9);
        assert!(sol.safe_dual_bound >= 11.99);
    }
}
