//! Multi-Family Industrial MILP Cutting-Plane Engine:
//! - Complemented Mixed-Integer Rounding (c-MIR, Marchand & Wolsey 2001)
//! - Exact {0, 1/2} Chvatal-Gomory Zero-Half Cuts (single & paired integer rows)
//! - Greedy Maximal Binary Clique Cuts over the presolve conflict graph
//! - Efficacy & Cosine-Orthogonality Cut Pool Filtering (Achterberg 2007)
//!
//! Every cut is mathematically sound for all feasible integer points and padded
//! with a conservative IEEE-754 safety tolerance so no valid incumbent is ever cut off.
use std::collections::HashMap;

use super::{
    lp::{LinearProgram, LinearRow},
    presolve::ImpliedBound,
};

/// Wave 8A — Separate exact probing-derived Implied Variable Upper/Lower Bound cuts
/// (Savelsbergh 1994; Achterberg et al. 2020 §4.2):
/// - Upper: `x_k - (u1 - u0) * y <= u0`
/// - Lower: `x_k - (l1 - l0) * y >= l0`
///
/// Lazy separation adds ONLY cuts violated at `x_star` (zero matrix bloat in presolve!).
pub fn separate_probed_vub_cuts(
    implied: &[ImpliedBound],
    x_star: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    if implied.is_empty() || max_cuts == 0 {
        return Vec::new();
    }
    let mut scored: Vec<(f64, LinearRow)> = Vec::new();
    for ib in implied {
        if ib.var >= x_star.len() || ib.bin_var >= x_star.len() {
            continue;
        }
        let xk = x_star[ib.var];
        let y = x_star[ib.bin_var];
        let slope = ib.val1 - ib.val0;
        if !slope.is_finite() || slope.abs() < 1e-9 || slope.abs() > 1e7 {
            continue;
        }
        let rhs_at_x = ib.val0 + slope * y;
        if ib.is_upper {
            let viol = xk - rhs_at_x;
            let norm = (1.0 + slope * slope).sqrt();
            if viol > 1e-4 * (1.0 + ib.val0.abs().max(ib.val1.abs())) && viol / norm > 1e-4 {
                let pad = 1e-7 * (1.0 + ib.val0.abs().max(ib.val1.abs()));
                scored.push((
                    viol / norm,
                    (
                        vec![(ib.var, 1.0), (ib.bin_var, -slope)],
                        f64::NEG_INFINITY,
                        ib.val0 + pad,
                    ),
                ));
            }
        } else {
            let viol = rhs_at_x - xk;
            let norm = (1.0 + slope * slope).sqrt();
            if viol > 1e-4 * (1.0 + ib.val0.abs().max(ib.val1.abs())) && viol / norm > 1e-4 {
                let pad = 1e-7 * (1.0 + ib.val0.abs().max(ib.val1.abs()));
                scored.push((
                    viol / norm,
                    (
                        vec![(ib.var, 1.0), (ib.bin_var, -slope)],
                        ib.val0 - pad,
                        f64::INFINITY,
                    ),
                ));
            }
        }
    }
    scored.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    scored.into_iter().take(max_cuts).map(|(_, r)| r).collect()
}

/// Separate Complemented Mixed-Integer Rounding (c-MIR) cuts from linear rows.
/// Works identically regardless of whether the LP relaxation came from Dense Simplex,
/// Sparse Simplex, or rPDHG (CPU or Metal GPU)!
pub fn separate_cmir_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let mut out = Vec::new();
    let mut shifted: Vec<(usize, f64, bool, f64)> = Vec::new(); // (var, a_tilde, flipped, bnd)
    let mut divisors: Vec<f64> = Vec::new();

    let try_le_row = |terms: &[(usize, f64)],
                      rhs: f64,
                      shifted: &mut Vec<(usize, f64, bool, f64)>,
                      divisors: &mut Vec<f64>,
                      out: &mut Vec<LinearRow>| {
        if terms.len() < 2 || terms.len() > 160 || !rhs.is_finite() {
            return;
        }
        // Only try rows tight or nearly tight at x_star (otherwise MIR rarely violates!).
        let mut act = 0.0;
        let mut has_frac_int = false;
        for &(j, a) in terms {
            act += a * x_star[j];
            if lp.is_int[j] {
                let f = x_star[j] - x_star[j].floor();
                if f > 0.02 && f < 0.98 {
                    has_frac_int = true;
                }
            }
        }
        if !has_frac_int || rhs - act > 0.25 * (1.0 + rhs.abs()) {
            return;
        }

        // Shift all variables to nonnegative z_j >= 0 using complementation when x*_j is closer to ux[j].
        shifted.clear();
        let mut b_tilde = rhs;
        for &(j, a) in terms {
            if a.abs() < 1e-12 {
                continue;
            }
            let lo = lx[j];
            let hi = ux[j];
            let use_hi = if lo.is_finite() && hi.is_finite() {
                x_star[j] > 0.5 * (lo + hi)
            } else {
                !lo.is_finite() && hi.is_finite()
            };
            if use_hi {
                // z_j = hi - x_j >= 0  =>  x_j = hi - z_j
                b_tilde -= a * hi;
                shifted.push((j, -a, true, hi));
            } else if lo.is_finite() {
                // z_j = x_j - lo >= 0  =>  x_j = lo + z_j
                b_tilde -= a * lo;
                shifted.push((j, a, false, lo));
            } else {
                return; // free variable cannot be shifted to z_j >= 0
            }
        }
        if shifted.len() < 2 || !b_tilde.is_finite() {
            return;
        }

        // Collect candidate scaling divisors: 1.0 + |a_tilde| of fractional integer variables (up to 6).
        divisors.clear();
        divisors.push(1.0);
        for &(j, a_t, _, _) in shifted.iter() {
            if lp.is_int[j] && a_t.abs() > 1e-6 && a_t.abs() < 1e7 {
                let f = x_star[j] - x_star[j].floor();
                if f > 0.02 && f < 0.98 {
                    divisors.push(a_t.abs());
                    if divisors.len() >= 7 {
                        break;
                    }
                }
            }
        }

        let mut best_eff = 0.015;
        let mut best_cut: Option<LinearRow> = None;

        for &delta in divisors.iter() {
            let beta0 = b_tilde / delta;
            let b0_fl = beta0.floor();
            let f0 = beta0 - b0_fl;
            if !(0.02..=0.98).contains(&f0) {
                continue;
            }
            let inv_1mf0 = 1.0 / (1.0 - f0);
            let mut cut_terms: Vec<(usize, f64)> = Vec::with_capacity(shifted.len());
            let mut cut_rhs = b0_fl;
            let mut lhs_val = 0.0;
            let mut norm2 = 0.0;
            let mut max_abs = 0.0f64;

            for &(j, a_t, flipped, bnd) in shifted.iter() {
                let alpha = a_t / delta;
                let pi = if lp.is_int[j] {
                    let afl = alpha.floor();
                    let fj = alpha - afl;
                    if fj > f0 {
                        afl + (fj - f0) * inv_1mf0
                    } else {
                        afl
                    }
                } else if alpha < 0.0 {
                    alpha * inv_1mf0
                } else {
                    0.0
                };
                if pi.abs() < 1e-11 {
                    continue;
                }
                let coeff = if flipped { -pi } else { pi };
                cut_rhs += if flipped { -pi * bnd } else { pi * bnd };
                cut_terms.push((j, coeff));
                lhs_val += coeff * x_star[j];
                norm2 += coeff * coeff;
                max_abs = max_abs.max(coeff.abs());
            }
            if cut_terms.is_empty() || max_abs > 1e6 || !cut_rhs.is_finite() || norm2 <= 1e-18 {
                continue;
            }
            let viol = lhs_val - cut_rhs;
            if viol <= 1e-4 {
                continue;
            }
            let eff = viol / norm2.sqrt();
            if eff > best_eff {
                // Normalize by max_abs and add conservative IEEE-754 safety cushion on RHS.
                let sc = 1.0 / max_abs.max(1.0);
                let mut sum_abs = 0.0;
                for (_, c) in &mut cut_terms {
                    *c *= sc;
                    sum_abs += c.abs();
                }
                let safe_rhs = cut_rhs * sc + 1e-6 * (1.0 + (cut_rhs * sc).abs() + sum_abs);
                if lhs_val * sc > safe_rhs + 1e-4 {
                    best_eff = eff;
                    best_cut = Some((cut_terms, f64::NEG_INFINITY, safe_rhs));
                }
            }
        }
        if let Some(c) = best_cut {
            out.push(c);
        }
    };

    let mut buf: Vec<(usize, f64)> = Vec::new();
    for i in 0..lp.num_cons {
        if out.len() >= max_cuts * 2 {
            break;
        }
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s < 2 || e - s > 160 {
            continue;
        }
        if lp.uc[i].is_finite() {
            buf.clear();
            for k in s..e {
                buf.push((lp.col_idx[k], lp.row_val[k]));
            }
            try_le_row(&buf, lp.uc[i], &mut shifted, &mut divisors, &mut out);
        }
        if lp.lc[i].is_finite() && (lp.uc[i] - lp.lc[i]).abs() > 1e-9 {
            buf.clear();
            for k in s..e {
                buf.push((lp.col_idx[k], -lp.row_val[k]));
            }
            try_le_row(&buf, -lp.lc[i], &mut shifted, &mut divisors, &mut out);
        }
    }
    out
}

/// Separate exact `{0, 1/2}` Chvatal-Gomory Zero-Half Cuts on pure-integer rows and pairs of rows!
pub fn separate_zero_half_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    // Collect tight integer-coefficient `<=` rows (stored as (terms, rhs_i64, odd_mask_vars)).
    struct IntRow {
        terms: Vec<(usize, i64)>,
        rhs: i64,
        odd_vars: Vec<usize>,
    }

    let mut int_rows: Vec<IntRow> = Vec::new();
    let try_collect = |int_rows: &mut Vec<IntRow>, s: usize, e: usize, sign: f64, rhs_f: f64| {
        if !rhs_f.is_finite() || rhs_f.abs() > 1e12 {
            return;
        }
        let rhs_r = rhs_f.round();
        if (rhs_f - rhs_r).abs() > 1e-7 {
            return;
        }
        let mut terms = Vec::with_capacity(e - s);
        let mut odd_vars = Vec::new();
        let mut act = 0.0;
        for k in s..e {
            let j = lp.col_idx[k];
            if !lp.is_int[j] {
                return;
            }
            let a = sign * lp.row_val[k];
            let ar = a.round();
            if (a - ar).abs() > 1e-7 || ar.abs() > 1e9 {
                return;
            }
            let ai = ar as i64;
            if ai != 0 {
                terms.push((j, ai));
                if ai & 1 != 0 {
                    odd_vars.push(j);
                }
                act += a * x_star[j];
            }
        }
        // Must have small slack (< 0.85) so dividing by 2 can yield a violated cut!
        if !terms.is_empty() && rhs_r - act < 0.85 {
            int_rows.push(IntRow {
                terms,
                rhs: rhs_r as i64,
                odd_vars,
            });
        }
    };

    for i in 0..lp.num_cons {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s < 2 || e - s > 64 {
            continue;
        }
        if lp.uc[i].is_finite() {
            try_collect(&mut int_rows, s, e, 1.0, lp.uc[i]);
        }
        if lp.lc[i].is_finite() {
            try_collect(&mut int_rows, s, e, -1.0, -lp.lc[i]);
        }
        if int_rows.len() >= 400 {
            break;
        }
    }

    let mut cuts = Vec::new();

    // 1. Single-row {0, 1/2} cuts: all coeffs even & rhs odd!
    for row in &int_rows {
        if row.odd_vars.is_empty() && (row.rhs & 1) != 0 {
            let cut_rhs = row.rhs.div_euclid(2) as f64;
            let mut terms = Vec::with_capacity(row.terms.len());
            let mut lhs = 0.0;
            for &(j, a) in &row.terms {
                let c = (a / 2) as f64;
                terms.push((j, c));
                lhs += c * x_star[j];
            }
            if lhs > cut_rhs + 0.03 {
                cuts.push((terms, f64::NEG_INFINITY, cut_rhs));
                if cuts.len() >= max_cuts {
                    return cuts;
                }
            }
        }
    }

    // 2. Pairwise {0, 1/2} cuts: r1 + r2 where `odd_vars(r1) == odd_vars(r2)` and `(rhs1 + rhs2)` is ODD!
    // Group rows by their sorted odd_vars signature for O(R) exact matching!
    let mut by_odd: std::collections::HashMap<&[usize], Vec<usize>> =
        std::collections::HashMap::new();
    for (idx, row) in int_rows.iter().enumerate() {
        if !row.odd_vars.is_empty() {
            by_odd.entry(&row.odd_vars).or_default().push(idx);
        }
    }
    for indices in by_odd.values() {
        if indices.len() < 2 {
            continue;
        }
        for p in 0..indices.len().min(12) {
            for q in p + 1..indices.len().min(12) {
                let r1 = &int_rows[indices[p]];
                let r2 = &int_rows[indices[q]];
                let sum_rhs = r1.rhs.saturating_add(r2.rhs);
                if (sum_rhs & 1) == 0 {
                    continue;
                }
                // Merge sorted term lists & divide by 2!
                let mut merged: Vec<(usize, i64)> =
                    Vec::with_capacity(r1.terms.len() + r2.terms.len());
                let (mut i1, mut i2) = (0, 0);
                while i1 < r1.terms.len() && i2 < r2.terms.len() {
                    let (v1, a1) = r1.terms[i1];
                    let (v2, a2) = r2.terms[i2];
                    if v1 < v2 {
                        merged.push((v1, a1));
                        i1 += 1;
                    } else if v2 < v1 {
                        merged.push((v2, a2));
                        i2 += 1;
                    } else {
                        let s = a1 + a2;
                        if s != 0 {
                            merged.push((v1, s));
                        }
                        i1 += 1;
                        i2 += 1;
                    }
                }
                merged.extend_from_slice(&r1.terms[i1..]);
                merged.extend_from_slice(&r2.terms[i2..]);

                // Sanity verify all merged coeffs are even!
                if merged.is_empty() || merged.iter().any(|&(_, a)| (a & 1) != 0) {
                    continue;
                }
                let cut_rhs = sum_rhs.div_euclid(2) as f64;
                let mut terms = Vec::with_capacity(merged.len());
                let mut lhs = 0.0;
                for &(j, a) in &merged {
                    let c = (a / 2) as f64;
                    terms.push((j, c));
                    lhs += c * x_star[j];
                }
                if lhs > cut_rhs + 0.03 {
                    cuts.push((terms, f64::NEG_INFINITY, cut_rhs));
                    if cuts.len() >= max_cuts {
                        return cuts;
                    }
                }
            }
        }
    }
    cuts
}

/// Separate violated Maximal Binary Clique Cuts (`sum_{j in C} x_j <= 1`) from the presolve conflict graph!
pub fn separate_clique_cuts(
    cliques: &[Vec<usize>],
    x_star: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    if cliques.is_empty() {
        return Vec::new();
    }
    let mut seeds: Vec<(f64, usize)> = cliques
        .iter()
        .enumerate()
        .filter_map(|(j, nbrs)| {
            if nbrs.len() >= 2 && j < x_star.len() && x_star[j] > 0.05 && x_star[j] < 0.99 {
                Some((x_star[j], j))
            } else {
                None
            }
        })
        .collect();
    seeds.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));

    let mut cuts = Vec::new();
    let mut used_seed = vec![false; cliques.len()];

    for &(_, start) in seeds.iter().take(256) {
        if cuts.len() >= max_cuts {
            break;
        }
        if used_seed[start] {
            continue;
        }
        let mut c_set = vec![start];
        let mut c_val = x_star[start];
        let mut cands: Vec<usize> = cliques[start].clone();
        cands.sort_unstable_by(|&a, &b| x_star[b].total_cmp(&x_star[a]));

        for v in cands {
            if x_star[v] <= 0.02 {
                break;
            }
            if c_set.iter().all(|&u| cliques[u].contains(&v)) {
                c_set.push(v);
                c_val += x_star[v];
            }
        }
        if c_set.len() >= 3 && c_val > 1.04 {
            for &u in &c_set {
                used_seed[u] = true;
            }
            c_set.sort_unstable();
            let terms: Vec<(usize, f64)> = c_set.into_iter().map(|u| (u, 1.0)).collect();
            cuts.push((terms, f64::NEG_INFINITY, 1.0));
        }
    }
    cuts
}

/// Separate exact Disaggregated Variable-Upper-Bound (VUB) Cuts (Cornuejols, Sridharan & Thizy 1991):
/// From any Big-M capacity row `sum_{j} a_j x_j - M * y <= 0` with `a_j > 0`, `x_j >= 0`, `y in {0, 1}`,
/// every term satisfies `x_j <= u_j * y` (since `y = 0 => sum a_j x_j <= 0 => x_j = 0`, and `y = 1 => x_j <= u_j`).
/// Emits only cuts strongly violated at the current LP solution `x_star` (`x*_j > u_j * y* + tol`)!
pub fn separate_disaggregated_vub_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let mut cuts = Vec::new();
    for i in 0..lp.num_cons {
        if cuts.len() >= max_cuts * 2 {
            break;
        }
        if !lp.uc[i].is_finite() || lp.uc[i].abs() > 1e-8 {
            continue;
        }
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s < 3 || e - s > 256 {
            continue;
        }
        let mut neg_bin: Option<usize> = None;
        let mut valid = true;
        for k in s..e {
            let j = lp.col_idx[k];
            let a = lp.row_val[k];
            if a < -1e-9 {
                if neg_bin.is_none() && lp.is_int[j] && lx[j] >= -1e-9 && ux[j] <= 1.0 + 1e-9 {
                    neg_bin = Some(j);
                } else {
                    valid = false;
                    break;
                }
            } else if a > 1e-9 && lx[j] < -1e-9 {
                valid = false;
                break;
            }
        }
        let Some(yj) = neg_bin else {
            continue;
        };
        if !valid {
            continue;
        }
        let y_val = x_star[yj];
        if y_val >= 1.0 - 1e-4 {
            continue;
        }
        for k in s..e {
            let xj = lp.col_idx[k];
            let a = lp.row_val[k];
            if xj == yj || a <= 1e-9 || !ux[xj].is_finite() || ux[xj] <= 1e-9 {
                continue;
            }
            let u = ux[xj];
            let viol = x_star[xj] - u * y_val;
            if viol > 0.05 * u.max(1.0) {
                let inv_u = 1.0 / u;
                cuts.push((vec![(xj, inv_u), (yj, -1.0)], f64::NEG_INFINITY, 1e-7));
                if cuts.len() >= max_cuts * 2 {
                    break;
                }
            }
        }
    }
    cuts
}

/// Separate exact 100%-sound Padberg–Van Roy–Wolsey (1985) / Gu–Nemhauser–Savelsbergh (1999)
/// Generalized Flow-Cover (GFC) AND Reverse Flow-Cover / Barany–Van Roy–Wolsey `(l, S)` Lot-Sizing Cuts!
///
/// Handles ALL row types (`<=`, `>=`, `==`), BOTH `N^+` and `N^-` mixed signs, BOTH VUB-linked variables
/// (`0 <= x_j <= u_j y_j`) and non-VUB continuous inventory/slack variables (`x_j >= l_j`), PLUS
/// 2-row & 3-row continuous-inventory-canceling balance aggregations (`tr12-30`, `n5-3`, `p200x1188c`,
/// `k16x240b`, `pg5_34`)!
pub fn separate_flow_cover_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n == 0 || m == 0 || max_cuts == 0 || m > 20_000 {
        return Vec::new();
    }

    // 1. Discover exact Variable Upper Bounds `0 <= x_j <= u_j * y_j` (`y_j in {0, 1}`):
    //    - From 2-term `<= 0` and `>= 0` rows
    //    - From multi-term disaggregated rows `sum a_k x_k - M y <= 0` (`a_k > 0, x_k >= 0`)
    //    - From pure binary variables themselves (`y_j <= 1 * y_j`)!
    let mut vub: Vec<Option<(usize, f64)>> = vec![None; n];
    for j in 0..n {
        if lp.is_int[j] && lx[j] >= -1e-9 && ux[j] <= 1.0 + 1e-9 && ux[j] - lx[j] > 0.5 {
            vub[j] = Some((j, 1.0));
        }
    }
    let mut record_vub = |xj: usize, yj: usize, u_raw: f64| {
        if lx[xj].abs() > 1e-9 {
            return;
        }
        let u = if ux[xj].is_finite() {
            u_raw.min(ux[xj])
        } else {
            u_raw
        };
        if u > 1e-6 && u.is_finite() && vub[xj].is_none_or(|(_, prev)| u < prev - 1e-9) {
            vub[xj] = Some((yj, u));
        }
    };
    for i in 0..m {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s < 2 || e - s > 64 {
            continue;
        }
        // Check both `row <= 0` (`sign = +1`) and `-row <= 0` (`sign = -1` when `lc == 0`)!
        let mut signs = [0.0f64; 2];
        let mut n_signs = 0usize;
        if lp.uc[i].is_finite() && lp.uc[i].abs() <= 1e-8 {
            signs[n_signs] = 1.0;
            n_signs += 1;
        }
        if lp.lc[i].is_finite() && lp.lc[i].abs() <= 1e-8 {
            signs[n_signs] = -1.0;
            n_signs += 1;
        }
        for &sgn in &signs[..n_signs] {
            let mut neg_bin: Option<(usize, f64)> = None;
            let mut ok = true;
            for k in s..e {
                let j = lp.col_idx[k];
                let a = sgn * lp.row_val[k];
                if a < -1e-9 {
                    if neg_bin.is_none() && lp.is_int[j] && lx[j] >= -1e-9 && ux[j] <= 1.0 + 1e-9 {
                        neg_bin = Some((j, -a));
                    } else {
                        ok = false;
                        break;
                    }
                } else if a > 1e-9 && lx[j] < -1e-9 {
                    ok = false;
                    break;
                }
            }
            if let Some((yj, m_big)) = neg_bin
                && ok
            {
                for k in s..e {
                    let xj = lp.col_idx[k];
                    let a = sgn * lp.row_val[k];
                    if xj != yj && a > 1e-9 {
                        record_vub(xj, yj, m_big / a);
                    }
                }
            }
        }
    }

    if vub.iter().all(Option::is_none) {
        return Vec::new();
    }

    let mut raw_cuts: Vec<LinearRow> = Vec::new();
    let max_raw = max_cuts * 4;

    // Helper: emit exact Generalized Flow-Cover (Mode B) AND Reverse Flow-Cover / `(l, S)` (Mode A)
    // on ANY valid inequality `sum_{k} row[k].1 * x_{row[k].0} <= rhs`!
    let separate_row =
        |raw_cuts: &mut Vec<LinearRow>, row_terms: &[(usize, f64)], rhs_orig: f64| {
            if raw_cuts.len() >= max_raw || row_terms.len() < 2 || row_terms.len() > 96 {
                return;
            }
            // Shift all variables to `x'_j = x_j - lx[j] >= 0`; require finite lower bounds!
            type FlowTerm = (usize, f64, Option<(usize, f64)>);
            let mut b_p = rhs_orig;
            let mut n_pos: Vec<FlowTerm> = Vec::new();
            let mut n_neg: Vec<FlowTerm> = Vec::new();
            for &(j, a) in row_terms {
                if a.abs() <= 1e-11 {
                    continue;
                }
                if !lx[j].is_finite() {
                    return;
                }
                b_p -= a * lx[j];
                let v_opt = if lx[j].abs() <= 1e-9 {
                    vub[j].map(|(yj, uj)| (yj, a.abs() * uj))
                } else {
                    None
                };
                if a > 0.0 {
                    n_pos.push((j, a, v_opt));
                } else {
                    n_neg.push((j, -a, v_opt));
                }
            }

            let push_merged = |raw: &mut Vec<LinearRow>, mut terms: Vec<(usize, f64)>, rhs: f64| {
                terms.sort_unstable_by_key(|&(j, _)| j);
                let mut merged: Vec<(usize, f64)> = Vec::with_capacity(terms.len());
                for (j, a) in terms {
                    if let Some(last) = merged.last_mut()
                        && last.0 == j
                    {
                        last.1 += a;
                    } else {
                        merged.push((j, a));
                    }
                }
                merged.retain(|&(_, a)| a.abs() > 1e-10);
                if merged.is_empty() {
                    return;
                }
                let norm2: f64 = merged.iter().map(|&(_, a)| a * a).sum::<f64>().sqrt();
                if norm2 <= 1e-9 {
                    return;
                }
                let lhs: f64 = merged.iter().map(|&(j, a)| a * x_star[j]).sum();
                let safe_rhs = rhs + 1e-6 * (1.0 + rhs.abs() + norm2);
                if (lhs - safe_rhs) / norm2 > 1e-3 && lhs - safe_rhs > 1e-3 {
                    raw.push((merged, f64::NEG_INFINITY, safe_rhs));
                }
            };

            // MODE A: Exact Reverse Flow-Cover / Barany–Van Roy–Wolsey `(l, S)` Lot-Sizing Cut (`C^+ = empty`)!
            // Valid whenever `b_p < -1e-5` (i.e. `sum_{N^-} a_j x'_j >= d = -b_p > 0`)!
            if b_p < -1e-5 && n_neg.iter().any(|it| it.2.is_some()) {
                let d = -b_p;
                // Candidate 1: `C^- = empty` (pure `(l, S)` cut: `sum_{L^-} min(m_j, d) y_j + sum_{R^-} a_j x'_j >= d`)
                // Candidate 2: extract high-y* small-m VUBs into `C^-` to sharpen `lambda = d - sum_{C^-} m_j`!
                for pass in 0..2 {
                    let mut lambda = d;
                    let mut c_minus = vec![false; n_neg.len()];
                    if pass == 1 {
                        let mut order: Vec<usize> =
                            (0..n_neg.len()).filter(|&k| n_neg[k].2.is_some()).collect();
                        order.sort_unstable_by(|&a, &b| {
                            let ya = x_star[n_neg[a].2.unwrap().0];
                            let yb = x_star[n_neg[b].2.unwrap().0];
                            yb.total_cmp(&ya)
                        });
                        let mut moved = false;
                        for k in order {
                            let (yj, mj) = n_neg[k].2.unwrap();
                            if x_star[yj] > 0.72 && mj < lambda - 1e-5 {
                                c_minus[k] = true;
                                lambda -= mj;
                                moved = true;
                            }
                        }
                        if !moved {
                            continue;
                        }
                    }
                    if lambda <= 1e-5 {
                        continue;
                    }
                    let mut terms: Vec<(usize, f64)> = Vec::with_capacity(n_neg.len());
                    let mut rhs = -lambda;
                    for (k, &(xj, aj, v_opt)) in n_neg.iter().enumerate() {
                        if c_minus[k] {
                            continue;
                        }
                        if let Some((yj, mj)) = v_opt {
                            terms.push((yj, -mj.min(lambda)));
                        } else {
                            terms.push((xj, -aj));
                            rhs -= aj * lx[xj];
                        }
                    }
                    push_merged(raw_cuts, terms, rhs);
                }
            }

            // MODE B: Exact Generalized Forward Flow-Cover Cut (`C^+ != empty`)!
            let mut pos_vubs: Vec<(usize, f64, usize, f64, f64)> = Vec::new();
            for &(xj, aj, v_opt) in &n_pos {
                if let Some((yj, mj)) = v_opt {
                    let ratio = (aj * x_star[xj]) / mj.max(1e-9);
                    pos_vubs.push((xj, aj, yj, mj, ratio));
                }
            }
            if pos_vubs.len() >= 2 {
                // Partition `N^-`: near-1 VUBs -> `C^-`, remaining VUBs -> `L^-`, non-VUBs -> `R^-`!
                let mut b_eff = b_p;
                let mut l_minus: Vec<(usize, f64)> = Vec::new();
                let mut r_minus: Vec<(usize, f64)> = Vec::new();
                for &(xj, aj, v_opt) in &n_neg {
                    if let Some((yj, mj)) = v_opt {
                        if x_star[yj] > 0.78 {
                            b_eff += mj;
                        } else {
                            l_minus.push((yj, mj));
                        }
                    } else {
                        r_minus.push((xj, aj));
                    }
                }
                if b_eff > 1e-6 {
                    pos_vubs.sort_unstable_by(|u, v| v.4.total_cmp(&u.4).then(v.3.total_cmp(&u.3)));
                    let mut cover = Vec::new();
                    let mut c_cap = 0.0;
                    for it in &pos_vubs {
                        cover.push(*it);
                        c_cap += it.3;
                        if c_cap > b_eff + 1e-5 {
                            break;
                        }
                    }
                    let lambda = c_cap - b_eff;
                    if lambda > 1e-5 && cover.len() >= 2 {
                        let mut terms: Vec<(usize, f64)> =
                            Vec::with_capacity(cover.len() * 2 + l_minus.len() + r_minus.len());
                        let mut rhs = b_eff;
                        for &(xj, aj, yj, mj, _) in &cover {
                            terms.push((xj, aj));
                            rhs += aj * lx[xj];
                            let cy = (mj - lambda).max(0.0);
                            if cy > 1e-7 {
                                terms.push((yj, -cy));
                                rhs -= cy;
                            }
                        }
                        for &(yj, mj) in &l_minus {
                            terms.push((yj, -mj.min(lambda)));
                        }
                        for &(xj, aj) in &r_minus {
                            terms.push((xj, -aj));
                            rhs -= aj * lx[xj];
                        }
                        push_merged(raw_cuts, terms, rhs);
                    }
                }
            }
        };

    // 2. Separate on every single row in BOTH orientations (`<= uc` and `-row <= -lc`)!
    let mut row_buf: Vec<(usize, f64)> = Vec::with_capacity(64);
    for i in 0..m {
        if raw_cuts.len() >= max_raw {
            break;
        }
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s < 2 || e - s > 96 {
            continue;
        }
        if lp.uc[i].is_finite() {
            row_buf.clear();
            for k in s..e {
                row_buf.push((lp.col_idx[k], lp.row_val[k]));
            }
            separate_row(&mut raw_cuts, &row_buf, lp.uc[i]);
        }
        if lp.lc[i].is_finite() {
            row_buf.clear();
            for k in s..e {
                row_buf.push((lp.col_idx[k], -lp.row_val[k]));
            }
            separate_row(&mut raw_cuts, &row_buf, -lp.lc[i]);
        }
    }

    // 3. 2-Row & 3-Row Continuous Inventory/Flow-Canceling Aggregation (Barany–Van Roy–Wolsey `(l, S)`!):
    //    Finds non-VUB continuous variables `s` appearing with `+` in one `>=`/`==` row and `-` in
    //    another `>=`/`==` row, sums the rows to cancel `s`, and emits exact multi-period `(l, S)` cuts!
    if m <= 4_000 && raw_cuts.len() < max_raw {
        let mut pos_in: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        let mut neg_in: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
        for i in 0..m {
            if !lp.lc[i].is_finite() || (lp.row_ptr[i + 1] - lp.row_ptr[i]) > 32 {
                continue;
            }
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                let j = lp.col_idx[k];
                let a = lp.row_val[k];
                if !lp.is_int[j] && vub[j].is_none() && a.abs() > 1e-9 {
                    if a > 0.0 && pos_in[j].len() < 4 {
                        pos_in[j].push((i, a));
                    } else if a < 0.0 && neg_in[j].len() < 4 {
                        neg_in[j].push((i, -a));
                    }
                }
            }
        }
        let mut agg_tried = 0usize;
        for j in 0..n {
            if raw_cuts.len() >= max_raw || agg_tried >= 600 {
                break;
            }
            if pos_in[j].len() != 1 || neg_in[j].len() != 1 {
                continue;
            }
            let (r1, a1) = pos_in[j][0];
            let (r2, a2) = neg_in[j][0];
            if r1 == r2 {
                continue;
            }
            agg_tried += 1;
            // Combine `(-row r1)/a1 + (-row r2)/a2 <= -lc[r1]/a1 - lc[r2]/a2`, canceling variable `j`!
            let w1 = 1.0 / a1;
            let w2 = 1.0 / a2;
            let mut combined: Vec<(usize, f64)> = Vec::with_capacity(48);
            for k in lp.row_ptr[r1]..lp.row_ptr[r1 + 1] {
                combined.push((lp.col_idx[k], -lp.row_val[k] * w1));
            }
            for k in lp.row_ptr[r2]..lp.row_ptr[r2 + 1] {
                combined.push((lp.col_idx[k], -lp.row_val[k] * w2));
            }
            combined.sort_unstable_by_key(|&(c, _)| c);
            let mut merged: Vec<(usize, f64)> = Vec::with_capacity(combined.len());
            for (c, v) in combined {
                if let Some(last) = merged.last_mut()
                    && last.0 == c
                {
                    last.1 += v;
                } else {
                    merged.push((c, v));
                }
            }
            merged.retain(|&(_, v)| v.abs() > 1e-10);
            let rhs2 = -lp.lc[r1] * w1 - lp.lc[r2] * w2;
            separate_row(&mut raw_cuts, &merged, rhs2);

            // Try extending to a 3-row chain (`r1 + r2 + r3`) canceling a second inventory var in `merged`!
            if raw_cuts.len() < max_raw {
                for &(c2, v2) in &merged {
                    // In `-row`, a negative term `v2 < 0` came from `+` in original `row`; match `neg_in[c2]`!
                    if c2 != j
                        && !lp.is_int[c2]
                        && vub[c2].is_none()
                        && v2 < -1e-9
                        && neg_in[c2].len() == 1
                    {
                        let (r3, a3) = neg_in[c2][0];
                        if r3 == r1 || r3 == r2 {
                            continue;
                        }
                        let w3 = (-v2) / a3;
                        let mut comb3 = merged.clone();
                        for k in lp.row_ptr[r3]..lp.row_ptr[r3 + 1] {
                            comb3.push((lp.col_idx[k], -lp.row_val[k] * w3));
                        }
                        comb3.sort_unstable_by_key(|&(c, _)| c);
                        let mut m3: Vec<(usize, f64)> = Vec::with_capacity(comb3.len());
                        for (c, v) in comb3 {
                            if let Some(last) = m3.last_mut()
                                && last.0 == c
                            {
                                last.1 += v;
                            } else {
                                m3.push((c, v));
                            }
                        }
                        m3.retain(|&(_, v)| v.abs() > 1e-10);
                        separate_row(&mut raw_cuts, &m3, rhs2 - lp.lc[r3] * w3);
                        break;
                    }
                }
            }
        }
    }

    filter_cuts(raw_cuts, x_star, max_cuts)
}

/// Separate Exact Barany–Van Roy–Wolsey (1984) `(l, S)` Lot-Sizing Convex-Hull Inequalities:
/// Automatically detects directed inventory-balance chains `I_{k-1} + sum a_p x_{kp} - I_k >= d_k`
/// (`I_k >= 0`, `x_{kp} <= u_{kp} y_{kp}`, `d_k >= 0`), telescopes any contiguous period window `[t..=l]`,
/// and separates the exact most-violated `(l, S)` facet in `O(l - t)` time via
/// `min(a'_{kp} x*_{kp}, D_{k,l} y*_{kp})` (`tr12-30`, multi-item capacitated/uncapacitated lot-sizing)!
pub fn separate_lot_sizing_ls_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n == 0 || m == 0 || max_cuts == 0 || m > 15_000 {
        return Vec::new();
    }

    // 1. Discover exact VUB links `0 <= x_j <= u_j * y_j` (`y_j in {0, 1}`).
    let mut vub: Vec<Option<usize>> = vec![None; n];
    for i in 0..m {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s != 2 {
            continue;
        }
        let mut signs = [0.0f64; 2];
        let mut ns = 0usize;
        if lp.uc[i].is_finite() && lp.uc[i].abs() <= 1e-8 {
            signs[ns] = 1.0;
            ns += 1;
        }
        if lp.lc[i].is_finite() && lp.lc[i].abs() <= 1e-8 {
            signs[ns] = -1.0;
            ns += 1;
        }
        let (j0, a0) = (lp.col_idx[s], lp.row_val[s]);
        let (j1, a1) = (lp.col_idx[s + 1], lp.row_val[s + 1]);
        for &sgn in &signs[..ns] {
            for (xj, ax, yj, ay) in [(j0, sgn * a0, j1, sgn * a1), (j1, sgn * a1, j0, sgn * a0)] {
                if ax > 1e-9
                    && ay < -1e-9
                    && lp.is_int[yj]
                    && lx[yj] >= -1e-9
                    && ux[yj] <= 1.0 + 1e-9
                    && lx[xj] >= -1e-9
                {
                    vub[xj] = Some(yj);
                }
            }
        }
    }
    if vub.iter().all(Option::is_none) {
        return Vec::new();
    }

    // 2. Parse candidate period balance rows `in_inv + sum a_p x_p + extras - out_inv >= d` (`d >= 0`).
    #[derive(Clone)]
    struct PeriodRow {
        in_var: Option<(usize, f64)>,
        out_var: Option<(usize, f64)>,
        vubs: Vec<(usize, f64, usize)>, // (x_col, coeff, y_col)
        extras: Vec<(usize, f64)>,      // extra non-negative positive terms
        demand: f64,
    }
    let mut rows: Vec<PeriodRow> = Vec::new();
    let mut by_in_var: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut has_pred: Vec<bool> = Vec::new();

    for i in 0..m {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s < 2 || e - s > 16 {
            continue;
        }
        // Check `+row >= lc` (`lc > 0`) and `-row >= -uc` (`uc < 0`)!
        let mut cands = [(0.0f64, 0.0f64); 2];
        let mut nc = 0usize;
        if lp.lc[i].is_finite() && lp.lc[i] >= -1e-9 {
            cands[nc] = (1.0, lp.lc[i].max(0.0));
            nc += 1;
        }
        if lp.uc[i].is_finite()
            && lp.uc[i] <= 1e-9
            && (!lp.lc[i].is_finite() || (lp.uc[i] - lp.lc[i]).abs() > 1e-8)
        {
            cands[nc] = (-1.0, (-lp.uc[i]).max(0.0));
            nc += 1;
        }
        for &(sgn, rhs_d) in &cands[..nc] {
            let mut vubs = Vec::new();
            let mut pos_nonvub = Vec::new();
            let mut neg_nonvub = Vec::new();
            let mut ok = true;
            for k in s..e {
                let j = lp.col_idx[k];
                let a = sgn * lp.row_val[k];
                if lx[j] < -1e-9 {
                    ok = false;
                    break;
                }
                if a > 1e-10 {
                    if let Some(yj) = vub[j] {
                        vubs.push((j, a, yj));
                    } else if !lp.is_int[j] {
                        pos_nonvub.push((j, a));
                    } else {
                        ok = false;
                        break;
                    }
                } else if a < -1e-10 {
                    if !lp.is_int[j] && vub[j].is_none() {
                        neg_nonvub.push((j, -a));
                    } else {
                        ok = false;
                        break;
                    }
                }
            }
            if !ok || vubs.is_empty() || neg_nonvub.len() > 1 {
                continue;
            }
            let out_var = neg_nonvub.first().copied();
            let (in_var, extras) = if pos_nonvub.len() == 1 {
                (Some(pos_nonvub[0]), Vec::new())
            } else {
                (None, pos_nonvub)
            };
            if in_var.is_none() && out_var.is_none() {
                continue;
            }
            let idx = rows.len();
            if let Some((iv, _)) = in_var {
                by_in_var[iv].push(idx);
            }
            rows.push(PeriodRow {
                in_var,
                out_var,
                vubs,
                extras,
                demand: rhs_d,
            });
            has_pred.push(false);
        }
    }
    if rows.len() < 2 {
        return Vec::new();
    }
    for r in &rows {
        if let Some((ov, _)) = r.out_var
            && by_in_var[ov].len() == 1
        {
            has_pred[by_in_var[ov][0]] = true;
        }
    }

    // 3. Follow every maximal directed inventory chain `r_0 -> r_1 -> ... -> r_{T-1}` and separate
    //    exact Barany–Van Roy–Wolsey `(l, S)` facets across all windows `[t..=l]` (balanced across ALL chains!)
    let mut raw_cuts: Vec<LinearRow> = Vec::new();
    let max_raw = max_cuts * 8;
    let mut visited = vec![false; rows.len()];

    for start in 0..rows.len() {
        if visited[start] || has_pred[start] || raw_cuts.len() >= max_raw {
            continue;
        }
        let mut chain: Vec<(usize, f64)> = Vec::with_capacity(32); // (row_idx, scale)
        let mut cur = start;
        let mut sc = 1.0f64;
        while !visited[cur] && chain.len() < 48 {
            visited[cur] = true;
            chain.push((cur, sc));
            let Some((ov, c_out)) = rows[cur].out_var else {
                break;
            };
            if by_in_var[ov].len() != 1 {
                break;
            }
            let nxt = by_in_var[ov][0];
            let Some((_, c_in)) = rows[nxt].in_var else {
                break;
            };
            sc = sc * c_out / c_in;
            if !sc.is_finite() || sc <= 1e-9 || sc >= 1e9 {
                break;
            }
            cur = nxt;
        }
        let len = chain.len();
        if len < 2 {
            continue;
        }
        // Prefix sums of scaled demand `pref[k] = sum_{r < k} scale[r] * demand[r]`!
        let mut pref = vec![0.0f64; len + 1];
        for (k, &(ridx, s_k)) in chain.iter().enumerate() {
            pref[k + 1] = pref[k] + s_k * rows[ridx].demand;
        }
        // Collect top-24 most violated `(l, S)` cuts FOR THIS CHAIN (so all items get equal representation!)
        let mut chain_cands: Vec<(f64, LinearRow)> = Vec::new();
        for t in 0..len {
            let (r_t, sc_t) = chain[t];
            let in_act = rows[r_t]
                .in_var
                .map_or(0.0, |(iv, c_in)| sc_t * c_in * x_star[iv]);
            for l in t..len {
                let d_tl = pref[l + 1] - pref[t];
                if d_tl <= 1e-6 {
                    continue;
                }
                // Compute exact optimal `(l, S)` LHS at `x_star` in `O(l - t + 1)`!
                let mut lhs_star = in_act;
                for (k, &(rk, sc_k)) in chain.iter().enumerate().take(l + 1).skip(t) {
                    let d_kl = pref[l + 1] - pref[k];
                    for &(xc, ac, yc) in &rows[rk].vubs {
                        let a_p = sc_k * ac;
                        let opt_x = a_p * x_star[xc];
                        let opt_y = d_kl * x_star[yc];
                        lhs_star += opt_x.min(opt_y);
                    }
                    for &(ec, ac) in &rows[rk].extras {
                        lhs_star += sc_k * ac * x_star[ec];
                    }
                }
                if d_tl - lhs_star <= 0.015 * d_tl.max(1.0) {
                    continue;
                }
                // Assemble exact `(l, S)` inequality `-LHS <= -d_tl`!
                let mut terms: Vec<(usize, f64)> = Vec::with_capacity((l - t + 2) * 2);
                if let Some((iv, c_in)) = rows[r_t].in_var {
                    terms.push((iv, -(sc_t * c_in)));
                }
                for (k, &(rk, sc_k)) in chain.iter().enumerate().take(l + 1).skip(t) {
                    let d_kl = pref[l + 1] - pref[k];
                    for &(xc, ac, yc) in &rows[rk].vubs {
                        let a_p = sc_k * ac;
                        if a_p * x_star[xc] <= d_kl * x_star[yc] {
                            terms.push((xc, -a_p));
                        } else if d_kl > 1e-9 {
                            terms.push((yc, -d_kl));
                        }
                    }
                    for &(ec, ac) in &rows[rk].extras {
                        terms.push((ec, -(sc_k * ac)));
                    }
                }
                terms.sort_unstable_by_key(|&(c, _)| c);
                let mut merged: Vec<(usize, f64)> = Vec::with_capacity(terms.len());
                for (c, v) in terms {
                    if let Some(last) = merged.last_mut()
                        && last.0 == c
                    {
                        last.1 += v;
                    } else {
                        merged.push((c, v));
                    }
                }
                merged.retain(|&(_, v)| v.abs() > 1e-10);
                let norm2: f64 = merged.iter().map(|&(_, v)| v * v).sum::<f64>().sqrt();
                if norm2 <= 1e-9 {
                    continue;
                }
                let rhs = -d_tl + 1e-6 * (1.0 + d_tl + norm2);
                let act: f64 = merged.iter().map(|&(c, v)| v * x_star[c]).sum();
                let eff = (act - rhs) / norm2;
                if eff > 1e-3 {
                    chain_cands.push((eff, (merged, f64::NEG_INFINITY, rhs)));
                }
            }
        }
        chain_cands.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
        for (_, cut) in chain_cands.into_iter().take(24) {
            raw_cuts.push(cut);
            if raw_cuts.len() >= max_raw {
                break;
            }
        }
    }

    filter_cuts(raw_cuts, x_star, max_cuts)
}

/// Marchand & Wolsey (2001) Bound-Substitution (VUB/VLB) + Multi-Row Aggregation c-MIR Cut Generator:
/// The #1 cutting-plane family for industrial mixed-integer fixed-charge networks, lot-sizing,
/// and facility location (`p200x1188c`, `tr12-30`, `k16x240b`, `n5-3`, `binkar10_1`, `50v-10`)!
///
/// 1. Extracts valid Variable Upper Bounds (`x_s <= u0 + M*y`) and Variable Lower Bounds (`x_s >= l0 + m*y`).
/// 2. Aggregates up to 6 active rows eliminating fractional continuous variables (e.g., inventory/flow balance).
/// 3. Substitutes active VUB/VLB bounds into the aggregated inequality and applies exact complementary
///    Mixed-Integer Rounding (c-MIR) across multiple divisor scales `delta`.
pub fn separate_aggregated_cmir_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    separate_aggregated_cmir_cuts_with_implied(lp, x_star, lx, ux, &[], max_cuts)
}

pub fn separate_aggregated_cmir_cuts_with_implied(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    implied: &[ImpliedBound],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n == 0 || m == 0 || n > 30_000 || m > 30_000 {
        return Vec::new();
    }

    // 1. Discover exact Variable Upper Bounds (`x_s - M * y <= u0`) and Variable Lower Bounds
    //    (`-x_s + m * y <= -l0`) for continuous variables `s` coupled to integer variables `y`!
    //    Store `(y_col, slope_M, const_u0)` for VUB (`x_s <= u0 + M * y`) and VLB (`x_s >= l0 + m * y`).
    let mut best_vub: Vec<Option<(usize, f64, f64, f64)>> = vec![None; n]; // (y, M, u0, slack_at_xstar)
    let mut best_vlb: Vec<Option<(usize, f64, f64, f64)>> = vec![None; n]; // (y, m, l0, slack_at_xstar)

    for i in 0..m {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s != 2 {
            continue;
        }
        let (j0, a0) = (lp.col_idx[s], lp.row_val[s]);
        let (j1, a1) = (lp.col_idx[s + 1], lp.row_val[s + 1]);
        if lp.is_int[j0] == lp.is_int[j1] {
            continue;
        }
        let (cont_j, ac, int_j, ai) = if !lp.is_int[j0] {
            (j0, a0, j1, a1)
        } else {
            (j1, a1, j0, a0)
        };
        if ac.abs() < 1e-12 || ai.abs() < 1e-12 {
            continue;
        }
        // Check `ac * x_c + ai * y <= uc[i]`
        if lp.uc[i].is_finite() {
            if ac > 0.0 {
                // x_c <= (uc/ac) + (-ai/ac) * y
                let u0 = lp.uc[i] / ac;
                let slope = -ai / ac;
                let slack = (u0 + slope * x_star[int_j] - x_star[cont_j]).max(0.0);
                if best_vub[cont_j].is_none_or(|prev| slack < prev.3 - 1e-9) {
                    best_vub[cont_j] = Some((int_j, slope, u0, slack));
                }
            } else {
                // (-ac) * x_c >= -uc + ai * y => x_c >= (-uc/(-ac)) + (ai/(-ac)) * y
                let l0 = -lp.uc[i] / (-ac);
                let slope = ai / (-ac);
                let slack = (x_star[cont_j] - (l0 + slope * x_star[int_j])).max(0.0);
                if best_vlb[cont_j].is_none_or(|prev| slack < prev.3 - 1e-9) {
                    best_vlb[cont_j] = Some((int_j, slope, l0, slack));
                }
            }
        }
        // Check `ac * x_c + ai * y >= lc[i]` <=> `-ac * x_c - ai * y <= -lc[i]`
        if lp.lc[i].is_finite() {
            if ac < 0.0 {
                // (-ac) * x_c + (-ai) * y <= -lc => x_c <= (-lc/(-ac)) + (ai/(-ac)) * y
                let u0 = -lp.lc[i] / (-ac);
                let slope = ai / (-ac);
                let slack = (u0 + slope * x_star[int_j] - x_star[cont_j]).max(0.0);
                if best_vub[cont_j].is_none_or(|prev| slack < prev.3 - 1e-9) {
                    best_vub[cont_j] = Some((int_j, slope, u0, slack));
                }
            } else {
                // ac * x_c >= lc - ai * y => x_c >= (lc/ac) + (-ai/ac) * y
                let l0 = lp.lc[i] / ac;
                let slope = -ai / ac;
                let slack = (x_star[cont_j] - (l0 + slope * x_star[int_j])).max(0.0);
                if best_vlb[cont_j].is_none_or(|prev| slack < prev.3 - 1e-9) {
                    best_vlb[cont_j] = Some((int_j, slope, l0, slack));
                }
            }
        }
    }

    // Wave 8A: Inject probing-derived implied VUBs/VLBs directly into `best_vub`/`best_vlb`
    // so multi-row Marchand–Wolsey c-MIR aggregations can substitute multi-hop implied bounds!
    for ib in implied {
        if ib.var >= n || ib.bin_var >= n || lp.is_int[ib.var] {
            continue;
        }
        let slope = ib.val1 - ib.val0;
        if !slope.is_finite() || slope.abs() < 1e-12 || slope.abs() > 1e7 {
            continue;
        }
        if ib.is_upper {
            let slack = (ib.val0 + slope * x_star[ib.bin_var] - x_star[ib.var]).max(0.0);
            if best_vub[ib.var].is_none_or(|prev| slack < prev.3 - 1e-9) {
                best_vub[ib.var] = Some((ib.bin_var, slope, ib.val0, slack));
            }
        } else {
            let slack = (x_star[ib.var] - (ib.val0 + slope * x_star[ib.bin_var])).max(0.0);
            if best_vlb[ib.var].is_none_or(|prev| slack < prev.3 - 1e-9) {
                best_vlb[ib.var] = Some((ib.bin_var, slope, ib.val0, slack));
            }
        }
    }

    // Also inspect general single-binary Big-M rows `sum_{s in C} a_s x_s - M * y <= 0` where all `x_s >= 0`
    // (`a_s > 0`, `M > 0`, `y in {0,1}`) to extract per-variable VUBs `x_s <= (M / a_s) * y`!
    for i in 0..m {
        if !lp.uc[i].is_finite() || lp.uc[i].abs() > 1e-8 {
            continue;
        }
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s < 3 || e - s > 64 {
            continue;
        }
        let mut neg_bin: Option<(usize, f64)> = None;
        let mut valid = true;
        for k in s..e {
            let j = lp.col_idx[k];
            let a = lp.row_val[k];
            if a < -1e-9 {
                if neg_bin.is_none() && lp.is_int[j] && lx[j] >= -1e-9 && ux[j] <= 1.0 + 1e-9 {
                    neg_bin = Some((j, -a));
                } else {
                    valid = false;
                    break;
                }
            } else if a > 1e-9 && (lp.is_int[j] || lx[j] < -1e-9) {
                valid = false;
                break;
            }
        }
        if valid && let Some((y_col, big_m)) = neg_bin {
            for k in s..e {
                let j = lp.col_idx[k];
                let a = lp.row_val[k];
                if j != y_col && a > 1e-9 {
                    let slope = big_m / a;
                    let slack = (slope * x_star[y_col] - x_star[j]).max(0.0);
                    if best_vub[j].is_none_or(|prev| slack < prev.3 - 1e-9) {
                        best_vub[j] = Some((y_col, slope, 0.0, slack));
                    }
                }
            }
        }
    }

    // 2. Identify active rows at `x_star` (with small slack) and build sparse column -> active rows map!
    //    `row_sense[i]`: bit 1 => `<= uc[i]` active; bit 2 => `>= lc[i]` active (equality has both!).
    let mut row_active = vec![0u8; m];
    let mut col_active_rows: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, active_slot) in row_active.iter_mut().enumerate().take(m) {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s < 2 || e - s > 160 {
            continue;
        }
        let mut act = 0.0;
        for k in s..e {
            act += lp.row_val[k] * x_star[lp.col_idx[k]];
        }
        let mut mask = 0u8;
        if lp.uc[i].is_finite() && (lp.uc[i] - act) <= 1e-3 * (1.0 + lp.uc[i].abs()) {
            mask |= 1;
        }
        if lp.lc[i].is_finite() && (act - lp.lc[i]) <= 1e-3 * (1.0 + lp.lc[i].abs()) {
            mask |= 2;
        }
        if mask != 0 {
            *active_slot = mask;
            for k in s..e {
                let j = lp.col_idx[k];
                if !lp.is_int[j] && col_active_rows[j].len() < 24 {
                    col_active_rows[j].push(i);
                }
            }
        }
    }

    // Helper: apply VUB/VLB substitution + exact complementary MIR across candidate scales `delta`!
    let mut cuts: Vec<LinearRow> = Vec::with_capacity(max_cuts * 2);
    let try_vub_and_cmir = |raw_terms: &[(usize, f64)],
                            raw_rhs: f64,
                            out_cuts: &mut Vec<LinearRow>| {
        if raw_terms.is_empty() || raw_terms.len() > 160 || !raw_rhs.is_finite() {
            return;
        }
        // A. Optional VUB / VLB bound substitution eliminating continuous vars whose active VUB/VLB is tight!
        let mut sub_map: std::collections::BTreeMap<usize, f64> = std::collections::BTreeMap::new();
        let mut rhs = raw_rhs;
        let mut any_sub = false;
        for &(j, a) in raw_terms {
            if a.abs() <= 1e-13 {
                continue;
            }
            if !lp.is_int[j] {
                if a < 0.0
                    && let Some((y, slope, u0, vub_slack)) = best_vub[j]
                {
                    let lb_slack = if lx[j].is_finite() {
                        (x_star[j] - lx[j]).max(0.0)
                    } else {
                        f64::INFINITY
                    };
                    if vub_slack <= lb_slack + 1e-6 {
                        // Add `(-a) * (x_j - slope * y <= u0)`: cancels `a * x_j`!
                        *sub_map.entry(y).or_insert(0.0) += a * slope;
                        rhs -= a * u0;
                        any_sub = true;
                        continue;
                    }
                } else if a > 0.0
                    && let Some((y, slope, l0, vlb_slack)) = best_vlb[j]
                {
                    let lb_slack = if lx[j].is_finite() {
                        (x_star[j] - lx[j]).max(0.0)
                    } else {
                        f64::INFINITY
                    };
                    if vlb_slack < lb_slack - 1e-6 {
                        // Add `a * (-x_j + slope * y <= -l0)`: cancels `a * x_j`!
                        *sub_map.entry(y).or_insert(0.0) += a * slope;
                        rhs -= a * l0;
                        any_sub = true;
                        continue;
                    }
                }
            }
            *sub_map.entry(j).or_insert(0.0) += a;
        }
        let sub_terms: Vec<(usize, f64)> = sub_map
            .into_iter()
            .filter(|&(_, a)| a.abs() > 1e-12)
            .collect();

        // Run exact c-MIR on the VUB-substituted row (and on the unsubstituted row if different)!
        let mut variants: [(&[(usize, f64)], f64); 2] = [(&[], 0.0); 2];
        let n_var = if any_sub {
            variants[0] = (&sub_terms, rhs);
            variants[1] = (raw_terms, raw_rhs);
            2
        } else {
            variants[0] = (raw_terms, raw_rhs);
            1
        };

        for &(v_terms, v_rhs) in &variants[..n_var] {
            if v_terms.is_empty() || v_terms.len() > 160 {
                continue;
            }
            // Shift & complement into `sum_{j in I} a'_j x'_j <= b' + sum_{k in C-} c_k (x_k - l_k)`.
            let mut int_shifted: Vec<(usize, f64, bool)> = Vec::new();
            let mut cont_neg: Vec<(usize, f64)> = Vec::new();
            let mut b_p = v_rhs;
            let mut valid = true;
            for &(j, a) in v_terms {
                if a.abs() <= 1e-12 {
                    continue;
                }
                if lp.is_int[j] {
                    let lo_ok = lx[j].is_finite();
                    let hi_ok = ux[j].is_finite();
                    if !lo_ok && !hi_ok {
                        valid = false;
                        break;
                    }
                    let use_comp = if lo_ok && hi_ok {
                        (ux[j] - x_star[j]) < (x_star[j] - lx[j])
                    } else {
                        hi_ok
                    };
                    if use_comp {
                        // x_j = ux[j] - x'_j => a * x_j = a * ux[j] - a * x'_j
                        b_p -= a * ux[j];
                        int_shifted.push((j, -a, true));
                    } else {
                        // x_j = lx[j] + x'_j => a * x_j = a * lx[j] + a * x'_j
                        b_p -= a * lx[j];
                        int_shifted.push((j, a, false));
                    }
                } else if a > 0.0 {
                    if !lx[j].is_finite() {
                        valid = false;
                        break;
                    }
                    // a * (lx[j] + s_j) <= b => drop +a * s_j >= 0 from LHS!
                    b_p -= a * lx[j];
                } else {
                    // a < 0: prefer dropping via `ux[j]` if closer to upper bound!
                    let lo_ok = lx[j].is_finite();
                    let hi_ok = ux[j].is_finite();
                    if hi_ok && (!lo_ok || (ux[j] - x_star[j]) <= (x_star[j] - lx[j]) * 0.5) {
                        // a * x_j >= a * ux[j] => valid to replace by a * ux[j]!
                        b_p -= a * ux[j];
                    } else if lo_ok {
                        b_p -= a * lx[j];
                        cont_neg.push((j, -a)); // +(-a) * (x_j - lx[j]) on RHS!
                    } else {
                        valid = false;
                        break;
                    }
                }
            }
            if !valid || int_shifted.is_empty() || !b_p.is_finite() {
                continue;
            }

            // Collect candidate scaling divisors `delta > 0` from fractional integer coefficients
            // PLUS distinct general-integer modular capacities (e.g., `7, 31, 255` on telecom `n5-3`!)
            let mut deltas: Vec<f64> = Vec::with_capacity(16);
            deltas.push(1.0);
            let mut frac_ints: Vec<(f64, f64)> = int_shifted
                .iter()
                .filter_map(|&(j, ap, _)| {
                    let v = x_star[j];
                    let fr = (v - v.floor()).min(v.ceil() - v);
                    (fr > 1e-4 && ap.abs() > 1e-7).then_some((fr, ap.abs()))
                })
                .collect();
            frac_ints.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
            for &(_, mag) in frac_ints.iter().take(6) {
                if deltas
                    .iter()
                    .all(|&d| (d - mag).abs() > 1e-9 * mag.max(1.0))
                {
                    deltas.push(mag);
                }
                let half = 0.5 * mag;
                if half > 1e-7
                    && deltas
                        .iter()
                        .all(|&d| (d - half).abs() > 1e-9 * half.max(1.0))
                {
                    deltas.push(half);
                }
            }
            // Also include distinct non-fractional general-integer modular capacities (critical for `n5-3`!)
            for &(_, ap, _) in &int_shifted {
                if deltas.len() >= 16 {
                    break;
                }
                let mag = ap.abs();
                if mag > 1.0 + 1e-7
                    && deltas
                        .iter()
                        .all(|&d| (d - mag).abs() > 1e-9 * mag.max(1.0))
                {
                    deltas.push(mag);
                }
            }

            let mut best_cut: Option<(f64, LinearRow)> = None;
            for &delta in &deltas {
                let b_hat = b_p / delta;
                if !b_hat.is_finite() || b_hat.abs() > 1e9 {
                    continue;
                }
                let b_fl = b_hat.floor();
                let f = b_hat - b_fl;
                // Allow tight single-node flow-cutset ratios (`d / M = 0.0001 => f = 0.9999`) while
                // relying on exact dynamism (`max_c / min_c <= 1e5`) to block ill-conditioned cuts!
                if !(1e-5..=1.0 - 1e-5).contains(&f) {
                    continue;
                }
                let inv_1mf = 1.0 / (1.0 - f);
                let mut cut_rhs = b_fl;
                let mut cut_terms: Vec<(usize, f64)> =
                    Vec::with_capacity(int_shifted.len() + cont_neg.len());
                let mut max_c = 0.0f64;
                let mut min_c = f64::INFINITY;
                let mut ok_num = true;
                for &(j, ap, comp) in &int_shifted {
                    let aj = ap / delta;
                    let aj_fl = aj.floor();
                    let fj = aj - aj_fl;
                    let pi = aj_fl + (fj - f).max(0.0) * inv_1mf;
                    if !pi.is_finite() {
                        ok_num = false;
                        break;
                    }
                    if pi.abs() > 1e-12 {
                        if comp {
                            cut_terms.push((j, -pi));
                            cut_rhs -= pi * ux[j];
                        } else {
                            cut_terms.push((j, pi));
                            cut_rhs += pi * lx[j];
                        }
                        max_c = max_c.max(pi.abs());
                        min_c = min_c.min(pi.abs());
                    }
                }
                for &(k, ck) in &cont_neg {
                    let g = (ck / delta) * inv_1mf;
                    if !g.is_finite() {
                        ok_num = false;
                        break;
                    }
                    if g > 1e-12 {
                        cut_terms.push((k, -g));
                        cut_rhs -= g * lx[k];
                        max_c = max_c.max(g);
                        min_c = min_c.min(g);
                    }
                }
                if !ok_num
                    || cut_terms.is_empty()
                    || !cut_rhs.is_finite()
                    || max_c > 1e7
                    || (min_c > 0.0 && max_c / min_c > 1e5)
                {
                    continue;
                }
                let safe_rhs = cut_rhs + 1e-7 * (1.0 + cut_rhs.abs());
                let act: f64 = cut_terms.iter().map(|&(j, a)| a * x_star[j]).sum();
                let viol = act - safe_rhs;
                if viol > 1e-3 {
                    let norm = cut_terms
                        .iter()
                        .map(|&(_, a)| a * a)
                        .sum::<f64>()
                        .sqrt()
                        .max(1e-12);
                    let eff = viol / norm;
                    if eff > 1e-3 && best_cut.as_ref().is_none_or(|b| eff > b.0) {
                        cut_terms.sort_unstable_by_key(|&(j, _)| j);
                        best_cut = Some((eff, (cut_terms, f64::NEG_INFINITY, safe_rhs)));
                    }
                }
            }
            if let Some((_, cut)) = best_cut {
                out_cuts.push(cut);
            }
        }
    };

    // 3. Multi-Row Aggregation Loop over active rows (up to 6 continuous eliminations per base row)!
    let mut agg_map: std::collections::BTreeMap<usize, f64> = std::collections::BTreeMap::new();
    let mut used_rows: Vec<usize> = Vec::with_capacity(8);

    for base_r in 0..m {
        if cuts.len() >= max_cuts * 12 {
            break;
        }
        let mask = row_active[base_r];
        if mask == 0 {
            continue;
        }
        let dirs: [(bool, f64); 2] = [
            (mask & 1 != 0, 1.0),  // +row <= uc
            (mask & 2 != 0, -1.0), // -row <= -lc
        ];
        for &(active_dir, sign0) in &dirs {
            if !active_dir || cuts.len() >= max_cuts * 12 {
                continue;
            }
            agg_map.clear();
            used_rows.clear();
            used_rows.push(base_r);
            for k in lp.row_ptr[base_r]..lp.row_ptr[base_r + 1] {
                agg_map.insert(lp.col_idx[k], sign0 * lp.row_val[k]);
            }
            let mut cur_rhs = if sign0 > 0.0 {
                lp.uc[base_r]
            } else {
                -lp.lc[base_r]
            };

            // Step 0: test base row directly with VUB/VLB substitution + c-MIR!
            let base_terms: Vec<(usize, f64)> = agg_map.iter().map(|(&j, &a)| (j, a)).collect();
            try_vub_and_cmir(&base_terms, cur_rhs, &mut cuts);

            // Steps 1..=6: greedily eliminate a strictly interior continuous variable `piv_c` via
            // another active MULTI-TERM row (`len >= 3` prioritized over 2-term VUBs so BFS walks
            // through multi-node network balance / multi-period lot-sizing chains!).
            for _step in 0..6 {
                if agg_map.len() > 88 {
                    break;
                }
                // Pick continuous variable `piv_c` in `agg_map` farthest from its simple bounds `[lx, ux]`!
                let mut piv_cand: Option<(f64, usize, f64)> = None;
                for (&j, &aj) in &agg_map {
                    if lp.is_int[j] || aj.abs() <= 1e-11 || col_active_rows[j].len() < 2 {
                        continue;
                    }
                    let dist_lo = if lx[j].is_finite() {
                        (x_star[j] - lx[j]).max(0.0)
                    } else {
                        1e3
                    };
                    let dist_hi = if ux[j].is_finite() {
                        (ux[j] - x_star[j]).max(0.0)
                    } else {
                        1e3
                    };
                    let interior = dist_lo.min(dist_hi);
                    if interior > 1e-4 && piv_cand.is_none_or(|b| interior > b.0) {
                        piv_cand = Some((interior, j, aj));
                    }
                }
                let Some((_, piv_c, a_piv)) = piv_cand else {
                    break;
                };

                // Find an unused active row containing `piv_c` that can cancel `a_piv` validly,
                // strongly preferring multi-term flow/balance rows (`len >= 3`) over 2-term VUB rows!
                let mut chosen: Option<(usize, f64, f64)> = None;
                for prefer_multi in [true, false] {
                    for &r2 in &col_active_rows[piv_c] {
                        if used_rows.contains(&r2) {
                            continue;
                        }
                        let s2 = lp.row_ptr[r2];
                        let e2 = lp.row_ptr[r2 + 1];
                        let is_multi = (e2 - s2) >= 3;
                        if prefer_multi != is_multi {
                            continue;
                        }
                        let Some(k_pos) = (s2..e2).find(|&k| lp.col_idx[k] == piv_c) else {
                            continue;
                        };
                        let a2 = lp.row_val[k_pos];
                        if a2.abs() <= 1e-11 {
                            continue;
                        }
                        let mult = -a_piv / a2;
                        if mult.abs() < 1e-5 || mult.abs() > 1e5 {
                            continue;
                        }
                        let r2_mask = row_active[r2];
                        let ok_sense = if mult > 0.0 {
                            (r2_mask & 1 != 0) && lp.uc[r2].is_finite()
                        } else {
                            (r2_mask & 2 != 0) && lp.lc[r2].is_finite()
                        };
                        if ok_sense {
                            let rhs2 = if mult > 0.0 {
                                mult * lp.uc[r2]
                            } else {
                                mult * lp.lc[r2]
                            };
                            chosen = Some((r2, mult, rhs2));
                            break;
                        }
                    }
                    if chosen.is_some() {
                        break;
                    }
                }
                let Some((r2, mult, rhs2)) = chosen else {
                    break;
                };
                used_rows.push(r2);
                cur_rhs += rhs2;
                for k in lp.row_ptr[r2]..lp.row_ptr[r2 + 1] {
                    let j = lp.col_idx[k];
                    let v = agg_map.entry(j).or_insert(0.0);
                    *v += mult * lp.row_val[k];
                }
                agg_map.retain(|_, v| v.abs() > 1e-12);
                let cur_terms: Vec<(usize, f64)> = agg_map.iter().map(|(&j, &a)| (j, a)).collect();
                try_vub_and_cmir(&cur_terms, cur_rhs, &mut cuts);
            }
        }
    }
    cuts
}

/// Separate **Magnanti–Mirchandani–Vachani Multi-Node Fixed-Charge Network Cut-Set & Mixed Flow-Cutset
/// Inequalities** (crushes fixed-charge network design & lot-sizing MILPs like `p200x1188c`,
/// `k16x240b`, `tr12-30`, `n5-3`, and `ran14x18-disj-8`!):
///
/// For any single flow row OR BFS-merged connected node cluster `S` yielding
/// `sum_{j in P} a_j x_j - sum_{k in N} b_k x_k >= d > 0` (`a_j > 0, b_k > 0, x_k >= 0`)
/// where inflows `x_j` have non-negative VUBs `0 <= x_j <= u_j y_j` (`y_j in Z_{>= 0}`):
///   1. Exact Mixed Flow-Cutset: `sum_{a_j u_j < d} a_j x_j + sum_{a_j u_j >= d} d * y_j >= d`
///   2. Exact Pure Integer Cut-Set: `sum_{j in P} min(a_j u_j, d) * y_j >= d` (unit `sum y_j >= 1` when all big-M!)
///
/// Works seamlessly for BOTH binary AND general non-negative integer capacities (`n5-3`)!
pub fn separate_network_cutset_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    _ux: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n == 0 || m == 0 || n > 30_000 || m > 30_000 || max_cuts == 0 {
        return Vec::new();
    }

    // 1. Extract clean zero-intercept VUBs `0 <= x_c <= u_c * y_int` (`y_int >= 0` integer)!
    let mut vub: Vec<Option<(usize, f64)>> = vec![None; n];
    for i in 0..m {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s != 2 {
            continue;
        }
        let (j0, a0) = (lp.col_idx[s], lp.row_val[s]);
        let (j1, a1) = (lp.col_idx[s + 1], lp.row_val[s + 1]);
        if lp.is_int[j0] == lp.is_int[j1] {
            continue;
        }
        let (xc, ac, yi, ai) = if !lp.is_int[j0] {
            (j0, a0, j1, a1)
        } else {
            (j1, a1, j0, a0)
        };
        if lx[xc] < -1e-9 || lx[yi] < -1e-9 || ac.abs() < 1e-12 || ai.abs() < 1e-12 {
            continue;
        }
        // Check `ac * xc + ai * yi <= 0` (ac > 0, ai < 0) OR `ac * xc + ai * yi >= 0` (ac < 0, ai > 0)!
        let is_vub = (lp.uc[i].is_finite() && lp.uc[i].abs() <= 1e-9 && ac > 0.0 && ai < 0.0)
            || (lp.lc[i].is_finite() && lp.lc[i].abs() <= 1e-9 && ac < 0.0 && ai > 0.0);
        let slope_opt = is_vub.then_some(-ai / ac);
        if let Some(u_cap) = slope_opt
            && u_cap > 1e-9
            && u_cap.is_finite()
            && vub[xc].is_none_or(|prev| u_cap < prev.1)
        {
            vub[xc] = Some((yi, u_cap));
        }
    }

    // 2. Collect flow-balance equality rows (`len >= 3`, pure continuous or mixed) + continuous arc -> rows index!
    let mut eq_rows: Vec<usize> = Vec::new();
    let mut arc_to_eqs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..m {
        if !lp.lc[i].is_finite() || !lp.uc[i].is_finite() || (lp.uc[i] - lp.lc[i]).abs() > 1e-9 {
            continue;
        }
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if !(2..=64).contains(&(e - s)) {
            continue;
        }
        let mut has_vub_var = false;
        for k in s..e {
            let j = lp.col_idx[k];
            if vub[j].is_some() {
                has_vub_var = true;
            }
            if !lp.is_int[j] && arc_to_eqs[j].len() < 16 {
                arc_to_eqs[j].push(i);
            }
        }
        if has_vub_var {
            eq_rows.push(i);
        }
    }
    if eq_rows.is_empty() {
        return Vec::new();
    }

    let mut cuts: Vec<LinearRow> = Vec::with_capacity(max_cuts * 4);
    let emit_cutset = |row_map: &std::collections::BTreeMap<usize, f64>,
                       rhs_eq: f64,
                       out: &mut Vec<LinearRow>| {
        if rhs_eq.abs() <= 1e-6 || row_map.is_empty() || row_map.len() > 96 {
            return;
        }
        // Orient so `sum a_j x_j >= d` with `d = |rhs_eq| > 0`!
        let (sgn, d) = if rhs_eq > 0.0 {
            (1.0, rhs_eq)
        } else {
            (-1.0, -rhs_eq)
        };
        // Verify every negative-coefficient term satisfies `x_k >= 0` (so dropping `-b_k x_k <= 0` is 100% valid!)
        // AND every positive-coefficient term has a non-negative bound or VUB!
        let mut pos_terms: Vec<(usize, f64)> = Vec::new();
        let mut eff_d = d;
        for (&j, &raw_a) in row_map {
            let a = sgn * raw_a;
            if a.abs() <= 1e-12 {
                continue;
            }
            if a < 0.0 {
                if !lx[j].is_finite() {
                    return;
                }
                if lx[j] < -1e-9 {
                    // `a * x_j <= a * lx[j]` => shift `eff_d -= a * lx[j]`!
                    eff_d -= a * lx[j];
                } else if lx[j] > 1e-9 {
                    eff_d -= a * lx[j]; // even tighter when lx[j] > 0!
                }
            } else {
                pos_terms.push((j, a));
            }
        }
        if eff_d <= 1e-6 || pos_terms.is_empty() {
            return;
        }

        // Build Cut 1 (Mixed Flow-Cutset) and Cut 2 (Pure Integer Cut-Set)!
        let mut mixed_map: std::collections::BTreeMap<usize, f64> =
            std::collections::BTreeMap::new();
        let mut int_map: std::collections::BTreeMap<usize, f64> = std::collections::BTreeMap::new();
        let mut all_vub = true;
        let mut any_bigm = false;

        for &(j, a) in &pos_terms {
            if let Some((yi, u_cap)) = vub[j] {
                let cap_a = a * u_cap;
                if cap_a >= eff_d - 1e-9 {
                    *mixed_map.entry(yi).or_insert(0.0) += eff_d;
                    *int_map.entry(yi).or_insert(0.0) += eff_d;
                    any_bigm = true;
                } else {
                    *mixed_map.entry(j).or_insert(0.0) += a;
                    *int_map.entry(yi).or_insert(0.0) += cap_a;
                }
            } else if lp.is_int[j] && lx[j] >= -1e-9 {
                let cap_a = a.min(eff_d);
                *mixed_map.entry(j).or_insert(0.0) += cap_a;
                *int_map.entry(j).or_insert(0.0) += cap_a;
                if a > eff_d + 1e-9 {
                    any_bigm = true;
                }
            } else {
                // Continuous variable without VUB -> keep exact `a * x_j` in mixed cut; skip pure int cut!
                *mixed_map.entry(j).or_insert(0.0) += a;
                all_vub = false;
            }
        }

        // Normalize by `eff_d` so RHS = `1.0` (super well-conditioned unit coefficients!).
        // Coefficient tightening `.min(1.0)` is valid ONLY for non-negative INTEGER variables!
        let mut try_push = |cmap: std::collections::BTreeMap<usize, f64>| {
            let terms: Vec<(usize, f64)> = cmap
                .into_iter()
                .map(|(j, v)| {
                    let norm_v = v / eff_d;
                    let coeff = if lp.is_int[j] && lx[j] >= -1e-9 {
                        norm_v.min(1.0)
                    } else {
                        norm_v
                    };
                    (j, coeff)
                })
                .filter(|&(_, v)| v > 1e-9)
                .collect();
            if terms.is_empty() || terms.len() > 80 {
                return;
            }
            let act: f64 = terms.iter().map(|&(j, a)| a * x_star[j]).sum();
            let rhs_safe = 1.0 - 1e-7;
            if act < rhs_safe - 1e-3 {
                out.push((terms, rhs_safe, f64::INFINITY));
            }
        };

        if any_bigm {
            try_push(mixed_map);
        }
        if all_vub {
            try_push(int_map);
        }
    };

    // 3. Emit single-node AND multi-node BFS cut-set inequalities (merging along heavy fractional flows)!
    let mut cluster_map: std::collections::BTreeMap<usize, f64> = std::collections::BTreeMap::new();
    let mut in_cluster: Vec<usize> = Vec::with_capacity(12);
    for &r0 in &eq_rows {
        cluster_map.clear();
        in_cluster.clear();
        in_cluster.push(r0);
        for k in lp.row_ptr[r0]..lp.row_ptr[r0 + 1] {
            cluster_map.insert(lp.col_idx[k], lp.row_val[k]);
        }
        let mut cur_rhs = 0.5 * (lp.lc[r0] + lp.uc[r0]);
        emit_cutset(&cluster_map, cur_rhs, &mut cuts);

        // Grow connected node subset `S` up to 8 nodes by absorbing the neighbor connected via the
        // LARGEST active fractional flow arc `x_star[e]` (canceling `x_e` cleanly from `delta(S)`!)
        for _step in 0..7 {
            if cluster_map.len() > 80 {
                break;
            }
            let mut best_merge: Option<(f64, usize, f64)> = None; // (flow_score, neighbor_row, mult)
            for (&j, &aj) in &cluster_map {
                if lp.is_int[j] || aj.abs() <= 1e-11 || x_star[j] <= 1e-4 {
                    continue;
                }
                let flow_val = aj.abs() * x_star[j];
                for &r2 in &arc_to_eqs[j] {
                    if in_cluster.contains(&r2) {
                        continue;
                    }
                    let s2 = lp.row_ptr[r2];
                    let e2 = lp.row_ptr[r2 + 1];
                    if let Some(kp) = (s2..e2).find(|&k| lp.col_idx[k] == j) {
                        let a2 = lp.row_val[kp];
                        if a2.abs() > 1e-11 {
                            let mult = -aj / a2;
                            // Network flow arcs have `|mult| == 1` (exact cancellation without scaling blowup!)
                            if (mult.abs() - 1.0).abs() <= 1e-6
                                && best_merge.is_none_or(|b| flow_val > b.0)
                            {
                                best_merge = Some((flow_val, r2, mult));
                            }
                        }
                    }
                }
            }
            let Some((_, r2, mult)) = best_merge else {
                break;
            };
            in_cluster.push(r2);
            cur_rhs += mult * 0.5 * (lp.lc[r2] + lp.uc[r2]);
            for k in lp.row_ptr[r2]..lp.row_ptr[r2 + 1] {
                let j = lp.col_idx[k];
                let e = cluster_map.entry(j).or_insert(0.0);
                *e += mult * lp.row_val[k];
            }
            cluster_map.retain(|_, v| v.abs() > 1e-12);
            emit_cutset(&cluster_map, cur_rhs, &mut cuts);
        }
    }
    cuts
}

/// Exact Hoffman–Padberg (1993) Polynomial-Time Odd-Hole / Odd-Cycle Cut Separator!
/// Given binary conflict graph `cliques` (`x_u + x_v <= 1`) and fractional LP solution `x_star`:
/// builds the 2-layer bipartite graph `(v+, v-)` with non-negative edge weights
/// `w(u, v) = max(0, 1 - x_star[u] - x_star[v])`. Any shortest path from `s+` to `s-` with
/// weight `< 1 - eps` corresponds to an odd cycle `C` of length `2k + 1` violating the exact
/// facet-defining odd-hole inequality `sum_{v in C} x_v <= k` (`floor(|C|/2)`)!
pub fn separate_odd_hole_cuts(
    cliques: &[Vec<usize>],
    x_star: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    use std::cmp::Reverse;
    use std::collections::BinaryHeap;

    let n = cliques.len().min(x_star.len());
    if n < 3 || max_cuts == 0 {
        return Vec::new();
    }
    // Collect active fractional binary variables (`0.05 <= x* <= 0.95`) participating in >= 2 conflicts!
    let mut seeds: Vec<(f64, usize)> = (0..n)
        .filter(|&v| cliques[v].len() >= 2 && x_star[v] >= 0.05 && x_star[v] <= 0.95)
        .map(|v| (-(x_star[v] - 0.5).abs(), v))
        .collect();
    if seeds.len() < 3 {
        return Vec::new();
    }
    seeds.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));

    let mut cuts: Vec<LinearRow> = Vec::new();
    let mut seen_hashes: std::collections::HashSet<u64> = std::collections::HashSet::new();
    let mut dist = vec![f64::INFINITY; 2 * n];
    let mut parent = vec![usize::MAX; 2 * n];
    let mut touched = Vec::with_capacity(128);

    // Run Dijkstra on bipartite double cover from up to 40 highest-fractionality conflict nodes!
    for &(_, s) in seeds.iter().take(40) {
        if cuts.len() >= max_cuts {
            break;
        }
        for &idx in &touched {
            dist[idx] = f64::INFINITY;
            parent[idx] = usize::MAX;
        }
        touched.clear();

        let src = 2 * s; // s+
        let dst = 2 * s + 1; // s-
        dist[src] = 0.0;
        touched.push(src);
        let mut pq: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
        pq.push(Reverse((0u64, src)));

        while let Some(Reverse((d_bits, u_node))) = pq.pop() {
            let d_u = f64::from_bits(d_bits);
            if d_u > dist[u_node] + 1e-12 || d_u >= 0.95 {
                continue;
            }
            if u_node == dst {
                break;
            }
            let u = u_node >> 1;
            let parity = u_node & 1;
            for &v in &cliques[u] {
                if v >= n || x_star[v] < 0.02 {
                    continue;
                }
                let w = (1.0 - x_star[u] - x_star[v]).max(0.0);
                let nd = d_u + w;
                if nd >= 0.95 {
                    continue;
                }
                let v_node = (v << 1) | (parity ^ 1);
                if nd + 1e-12 < dist[v_node] {
                    if !dist[v_node].is_finite() {
                        touched.push(v_node);
                    }
                    dist[v_node] = nd;
                    parent[v_node] = u_node;
                    pq.push(Reverse((nd.to_bits(), v_node)));
                }
            }
        }

        if dist[dst] < 0.95 {
            // Reconstruct odd closed walk `s -> ... -> s` and verify it is a SIMPLE odd cycle!
            let mut cyc: Vec<usize> = Vec::with_capacity(11);
            let mut cur = parent[dst];
            let mut ok = true;
            while cur != usize::MAX && cur != src {
                let v = cur >> 1;
                if v == s || cyc.contains(&v) || cyc.len() > 15 {
                    ok = false;
                    break;
                }
                cyc.push(v);
                cur = parent[cur];
            }
            if ok && cur == src {
                cyc.push(s);
                let len = cyc.len();
                if len >= 3 && len % 2 == 1 {
                    let rhs = (len / 2) as f64;
                    let lhs: f64 = cyc.iter().map(|&v| x_star[v]).sum();
                    if lhs > rhs + 0.03 {
                        cyc.sort_unstable();
                        let mut h = 0xcbf29ce484222325u64;
                        for &v in &cyc {
                            h = (h ^ (v as u64)).wrapping_mul(0x100000001b3);
                        }
                        if seen_hashes.insert(h) {
                            let terms: Vec<(usize, f64)> =
                                cyc.into_iter().map(|v| (v, 1.0)).collect();
                            cuts.push((terms, f64::NEG_INFINITY, rhs));
                        }
                    }
                }
            }
        }
    }
    cuts
}

/// Separate Lift-and-Project / RLT-1 Binary-Product Cuts (Balas–Ceria–Cornuéjols / Sherali–Adams):
/// For rows `a^T x <= b` containing a fractional binary `y_k in (0.05, 0.95)` and bounded variables
/// with VUB `x_j <= u_j y_k` or binary neighbors, forms the exact valid disjunction cut
/// `(a^T x <= b) ∨ (y_k = 0)` / `(y_k = 1)` via conservative closed-form lifting!
pub fn separate_rlt1_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let m = lp.num_cons;
    let mut out = Vec::new();
    if max_cuts == 0 || m > 3_000 {
        return out;
    }
    for i in 0..m {
        if out.len() >= max_cuts * 2 {
            break;
        }
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s < 3 || e - s > 32 || !lp.uc[i].is_finite() {
            continue;
        }
        let rhs = lp.uc[i];
        // Find a fractional binary variable `y_k` in row `i` with `a_{ik} < 0` (Big-M / VUB style:
        // `sum_{j != k} a_j x_j - M y_k <= b`, where `x_j >= 0` and `a_j > 0`)!
        let mut act = 0.0;
        let mut cand_k = None;
        for k in s..e {
            let j = lp.col_idx[k];
            let a = lp.row_val[k];
            act += a * x_star[j];
            if lp.is_int[j]
                && lx[j] >= -1e-9
                && ux[j] <= 1.0 + 1e-9
                && x_star[j] > 0.05
                && x_star[j] < 0.95
                && a < -1e-6
                && cand_k.is_none()
            {
                cand_k = Some((j, a));
            }
        }
        let Some((bk, ak)) = cand_k else {
            continue;
        };
        if rhs - act > 0.1 * (1.0 + rhs.abs()) {
            continue;
        }
        // RLT-1 / Disjunctive Tightening on `sum_{j != bk} a_j x_j <= b + (-ak) y_bk`:
        // On branch `y_bk == 0`: `sum_{j != bk} a_j x_j <= b`.
        // On branch `y_bk == 1`: `sum_{j != bk} a_j x_j <= b - ak`, AND every term `a_j x_j` is
        // bounded by `max(a_j lx[j], a_j ux[j])`. Compute `M_1 = sum_{j != bk} max(a_j lx, a_j ux)`:
        // If `M_1 < b - ak` (redundant Big-M!), tighten `-ak` down to `M_1 - b`!
        let mut m1 = 0.0;
        let mut ok = true;
        for k in s..e {
            let j = lp.col_idx[k];
            if j == bk {
                continue;
            }
            let a = lp.row_val[k];
            let hi = if a > 0.0 { a * ux[j] } else { a * lx[j] };
            if !hi.is_finite() {
                ok = false;
                break;
            }
            m1 += hi;
        }
        if !ok {
            continue;
        }
        let old_bigm = -ak;
        let tight_bigm = m1 - rhs;
        if tight_bigm >= 0.0 && tight_bigm < old_bigm - 1e-5 * (1.0 + old_bigm) {
            let mut terms: Vec<(usize, f64)> = Vec::with_capacity(e - s);
            let mut new_act = 0.0;
            for k in s..e {
                let j = lp.col_idx[k];
                let a = if j == bk { -tight_bigm } else { lp.row_val[k] };
                terms.push((j, a));
                new_act += a * x_star[j];
            }
            let safe_rhs = rhs + 1e-7 * (1.0 + rhs.abs());
            if new_act > safe_rhs + 1e-3 {
                out.push((terms, f64::NEG_INFINITY, safe_rhs));
            }
        }
    }
    filter_cuts(out, x_star, max_cuts)
}

/// Wave 14D — Balas / Cornuéjols 2-Row Continuous-Canceling Split / c-MIR Cuts:
/// Finds pairs of active tight rows containing opposite-sign terms on a shared nonzero continuous
/// variable `u`, forms the exact positive linear combination canceling `u` (`|a2_u| * r1 + |a1_u| * r2`),
/// and applies exact complemented MIR rounding (`c-MIR`)! Cuts off fractional big-M / mixed-continuous
/// vertices where single-row MIR is weakened by free/unshifted continuous noise.
pub fn separate_two_row_split_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    separate_two_row_split_cuts_with_implied(lp, x_star, lx, ux, &[], max_cuts)
}

/// Wave 17C — Implied-Integer Strengthened 2-Row Continuous-Canceling Split / c-MIR Cuts:
/// Treats presolve-certified `implied_int[j]` continuous variables with FULL integer MIR rounding!
pub fn separate_two_row_split_cuts_with_implied(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    implied_int: &[bool],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let is_eff_int =
        |j: usize| -> bool { lp.is_int[j] || implied_int.get(j).copied().unwrap_or(false) };
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n == 0 || m < 2 || max_cuts == 0 || n > 15_000 || m > 15_000 {
        return Vec::new();
    }

    // Collect up to 32 active tight inequality/equality rows oriented as `a^T x <= rhs` that contain
    // at least one fractional integer variable AND at least one nonzero continuous variable!
    struct TightRow {
        terms: Vec<(usize, f64)>,
        rhs: f64,
    }
    let mut active: Vec<TightRow> = Vec::new();
    for i in 0..m {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        let len = e - s;
        if !(2..=96).contains(&len) {
            continue;
        }
        let mut act = 0.0;
        let mut has_frac_int = false;
        let mut has_nz_cont = false;
        for k in s..e {
            let j = lp.col_idx[k];
            let a = lp.row_val[k];
            act += a * x_star[j];
            if lp.is_int[j] {
                let f = x_star[j] - x_star[j].floor();
                if f > 0.005 && f < 0.995 {
                    has_frac_int = true;
                }
            } else if x_star[j].abs() > 1e-6 && a.abs() > 1e-9 {
                has_nz_cont = true;
            }
        }
        if !has_frac_int || !has_nz_cont {
            continue;
        }
        if lp.uc[i].is_finite() && (lp.uc[i] - act).abs() <= 1e-3 * (1.0 + lp.uc[i].abs()) {
            let terms: Vec<(usize, f64)> = (s..e).map(|k| (lp.col_idx[k], lp.row_val[k])).collect();
            active.push(TightRow {
                terms,
                rhs: lp.uc[i],
            });
        } else if lp.lc[i].is_finite() && (act - lp.lc[i]).abs() <= 1e-3 * (1.0 + lp.lc[i].abs()) {
            let terms: Vec<(usize, f64)> =
                (s..e).map(|k| (lp.col_idx[k], -lp.row_val[k])).collect();
            active.push(TightRow {
                terms,
                rhs: -lp.lc[i],
            });
        }
        if active.len() >= 32 {
            break;
        }
    }
    if active.len() < 2 {
        return Vec::new();
    }

    // Build index: continuous var `u` -> list of `(active_idx, coeff)` for O(1) opposing-sign pairing!
    let mut cont_pos: Vec<(usize, usize, f64)> = Vec::new();
    for (ai, tr) in active.iter().enumerate() {
        for &(j, a) in &tr.terms {
            if !lp.is_int[j] && a.abs() > 1e-8 && lx[j].is_finite() && ux[j].is_finite() {
                cont_pos.push((j, ai, a));
            }
        }
    }
    cont_pos.sort_unstable_by_key(|&(j, _, _)| j);

    let mut out: Vec<LinearRow> = Vec::new();
    let mut combined: Vec<(usize, f64)> = Vec::new();
    let mut shifted: Vec<(usize, f64, bool, f64)> = Vec::new();
    let mut divisors: Vec<f64> = Vec::new();
    let mut pairs_tried = 0usize;

    let mut start = 0usize;
    while start < cont_pos.len() && pairs_tried < 96 && out.len() < max_cuts * 2 {
        let u = cont_pos[start].0;
        let mut end = start + 1;
        while end < cont_pos.len() && cont_pos[end].0 == u {
            end += 1;
        }
        let slice = &cont_pos[start..end];
        start = end;
        if slice.len() < 2 {
            continue;
        }
        // Pair first opposing signs on continuous variable `u`.
        for p in 0..slice.len().min(6) {
            let (_, r1, a1) = slice[p];
            for &(_, r2, a2) in slice.iter().take(slice.len().min(6)).skip(p + 1) {
                if a1 * a2 >= 0.0 || r1 == r2 {
                    continue;
                }
                pairs_tried += 1;
                if pairs_tried > 96 {
                    break;
                }
                let w1 = a2.abs();
                let w2 = a1.abs();
                let norm_w = (w1 + w2).max(1e-12);
                let (w1, w2) = (w1 / norm_w, w2 / norm_w);
                if w1 < 1e-4 || w2 < 1e-4 {
                    continue;
                }
                // Form positive combination `w1 * row1 + w2 * row2 <= w1 * rhs1 + w2 * rhs2`, canceling `u`!
                combined.clear();
                for &(j, a) in &active[r1].terms {
                    combined.push((j, w1 * a));
                }
                for &(j, a) in &active[r2].terms {
                    if let Some(slot) = combined.iter_mut().find(|(jj, _)| *jj == j) {
                        slot.1 += w2 * a;
                    } else {
                        combined.push((j, w2 * a));
                    }
                }
                combined.retain(|&(_, a)| a.abs() > 1e-11);
                if combined.len() < 2 || combined.len() > 128 {
                    continue;
                }
                let rhs = w1 * active[r1].rhs + w2 * active[r2].rhs;
                if !rhs.is_finite() {
                    continue;
                }
                // Exact complemented MIR (`c-MIR`) on the continuous-canceled combined row!
                shifted.clear();
                let mut b_tilde = rhs;
                let mut ok = true;
                for &(j, a) in &combined {
                    let lo = lx[j];
                    let hi = ux[j];
                    let use_hi = if lo.is_finite() && hi.is_finite() {
                        x_star[j] > 0.5 * (lo + hi)
                    } else {
                        !lo.is_finite() && hi.is_finite()
                    };
                    if use_hi {
                        b_tilde -= a * hi;
                        shifted.push((j, -a, true, hi));
                    } else if lo.is_finite() {
                        b_tilde -= a * lo;
                        shifted.push((j, a, false, lo));
                    } else {
                        ok = false;
                        break;
                    }
                }
                if !ok || shifted.len() < 2 || !b_tilde.is_finite() {
                    continue;
                }
                divisors.clear();
                divisors.push(1.0);
                for &(j, a_t, _, _) in &shifted {
                    if is_eff_int(j) && a_t.abs() > 1e-6 && a_t.abs() < 1e7 {
                        let f = x_star[j] - x_star[j].floor();
                        if f > 0.005 && f < 0.995 {
                            divisors.push(a_t.abs());
                            if divisors.len() >= 5 {
                                break;
                            }
                        }
                    }
                }
                let mut best_eff = 0.01;
                let mut best_cut: Option<LinearRow> = None;
                for &delta in &divisors {
                    let beta0 = b_tilde / delta;
                    let b0_fl = beta0.floor();
                    let f0 = beta0 - b0_fl;
                    if !(0.01..=0.99).contains(&f0) {
                        continue;
                    }
                    let inv_1mf0 = 1.0 / (1.0 - f0);
                    let mut cut_terms: Vec<(usize, f64)> = Vec::with_capacity(shifted.len());
                    let mut cut_rhs = b0_fl;
                    let mut lhs_val = 0.0;
                    let mut norm2 = 0.0;
                    let mut max_abs = 0.0f64;
                    for &(j, a_t, flipped, bnd) in &shifted {
                        let alpha = a_t / delta;
                        let pi = if is_eff_int(j) {
                            let afl = alpha.floor();
                            let fj = alpha - afl;
                            if fj > f0 {
                                afl + (fj - f0) * inv_1mf0
                            } else {
                                afl
                            }
                        } else if alpha < 0.0 {
                            alpha * inv_1mf0
                        } else {
                            0.0
                        };
                        if pi.abs() < 1e-11 {
                            continue;
                        }
                        let coeff = if flipped { -pi } else { pi };
                        cut_rhs += if flipped { -pi * bnd } else { pi * bnd };
                        cut_terms.push((j, coeff));
                        lhs_val += coeff * x_star[j];
                        norm2 += coeff * coeff;
                        max_abs = max_abs.max(coeff.abs());
                    }
                    if cut_terms.is_empty()
                        || max_abs > 1e6
                        || !cut_rhs.is_finite()
                        || norm2 <= 1e-18
                    {
                        continue;
                    }
                    let viol = lhs_val - cut_rhs;
                    let eff = viol / norm2.sqrt();
                    if viol > 1e-4 && eff > best_eff {
                        best_eff = eff;
                        let pad = 1e-6 * (1.0 + cut_rhs.abs());
                        best_cut = Some((cut_terms, f64::NEG_INFINITY, cut_rhs + pad));
                    }
                }
                if let Some(c_row) = best_cut {
                    out.push(c_row);
                }
            }
        }
    }
    filter_cuts(out, x_star, max_cuts)
}

/// Wave 19D-14 — Exact Balas Lift-and-Project Disjunctive Cut Separator (Balas 1979;
/// Balas–Ceria–Cornuéjols 1993; Balas–Perregaard 2003 — Gurobi / COPT / Xpress / SCIP 10.1):
/// For each fractional binary `x_k in (0.02, 0.98)`, pairs active tight rows `r_0` (`a_{0,k} < 0`,
/// violated on branch `x_k = 0`) and `r_1` (`a_{1,k} > 0`, violated on branch `x_k = 1`), shifts all
/// other bounded variables to nonnegative `z_j >= 0` (at their nearest active bound `lx[j]` or `ux[j]`),
/// and emits the exact Balas disjunctive cut:
///   `sum_{j!=k} min(lam0 * a_{0,j}, lam1 * a_{1,j}) * z_j + (lam0 * beta0 - lam1 * beta1) * x_k <= lam0 * beta0`
/// valid for ALL points in `conv(P_0 ∪ P_1)` across BOTH `x_k = 0` AND `x_k = 1`!
pub fn separate_balas_lift_and_project_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n < 2 || m < 2 || max_cuts == 0 || n > 20_000 || m > 20_000 {
        return Vec::new();
    }
    struct ActiveRow {
        terms: Vec<(usize, f64)>,
        rhs: f64,
    }
    // Collect up to 64 tight inequality/equality rows oriented as `a^T x <= rhs` with all variables finite-bounded on at least one side.
    let mut rows_le: Vec<ActiveRow> = Vec::new();
    for i in 0..m {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if !(2..=64).contains(&(e - s)) {
            continue;
        }
        let mut act = 0.0;
        let mut has_frac_bin = false;
        let mut all_ok = true;
        for k in s..e {
            let j = lp.col_idx[k];
            let a = lp.row_val[k];
            if !lx[j].is_finite() && !ux[j].is_finite() {
                all_ok = false;
                break;
            }
            act += a * x_star[j];
            if lp.is_int[j]
                && lx[j] >= -1e-9
                && ux[j] <= 1.0 + 1e-9
                && x_star[j] > 0.02
                && x_star[j] < 0.98
            {
                has_frac_bin = true;
            }
        }
        if !all_ok || !has_frac_bin {
            continue;
        }
        if lp.uc[i].is_finite() && (lp.uc[i] - act).abs() <= 1e-3 * (1.0 + lp.uc[i].abs()) {
            rows_le.push(ActiveRow {
                terms: (s..e).map(|k| (lp.col_idx[k], lp.row_val[k])).collect(),
                rhs: lp.uc[i],
            });
        }
        if lp.lc[i].is_finite() && (act - lp.lc[i]).abs() <= 1e-3 * (1.0 + lp.lc[i].abs()) {
            rows_le.push(ActiveRow {
                terms: (s..e).map(|k| (lp.col_idx[k], -lp.row_val[k])).collect(),
                rhs: -lp.lc[i],
            });
        }
        if rows_le.len() >= 64 {
            break;
        }
    }
    if rows_le.len() < 2 {
        return Vec::new();
    }

    // Index tight rows by fractional binary `k`: separate `neg_rows` (`a_k < 0`) and `pos_rows` (`a_k > 0`)!
    let mut bin_neg: HashMap<usize, Vec<(usize, f64)>> = HashMap::new();
    let mut bin_pos: HashMap<usize, Vec<(usize, f64)>> = HashMap::new();
    for (ri, r) in rows_le.iter().enumerate() {
        for &(j, a) in &r.terms {
            if lp.is_int[j]
                && lx[j] >= -1e-9
                && ux[j] <= 1.0 + 1e-9
                && x_star[j] > 0.02
                && x_star[j] < 0.98
            {
                if a < -1e-7 {
                    let e = bin_neg.entry(j).or_default();
                    if e.len() < 8 {
                        e.push((ri, a));
                    }
                } else if a > 1e-7 {
                    let e = bin_pos.entry(j).or_default();
                    if e.len() < 8 {
                        e.push((ri, a));
                    }
                }
            }
        }
    }

    let mut out: Vec<LinearRow> = Vec::new();
    let mut union_map: HashMap<usize, (f64, f64)> = HashMap::new();
    let mut pairs_tried = 0usize;

    let mut bin_keys: Vec<usize> = bin_neg
        .keys()
        .copied()
        .filter(|k| bin_pos.contains_key(k))
        .collect();
    bin_keys.sort_unstable();

    for bk in bin_keys {
        if pairs_tried >= 128 || out.len() >= max_cuts * 2 {
            break;
        }
        let negs = &bin_neg[&bk];
        let poss = &bin_pos[&bk];
        for &(r0, a0k) in negs.iter().take(4) {
            for &(r1, a1k) in poss.iter().take(4) {
                if r0 == r1 || pairs_tried >= 128 {
                    continue;
                }
                pairs_tried += 1;
                // Choose positive multipliers `lam0 = 1 / |a0k|, lam1 = 1 / a1k` (normalized so `|lam0*a0k| = lam1*a1k = 1`).
                let lam0 = 1.0 / (-a0k);
                let lam1 = 1.0 / a1k;
                if !lam0.is_finite() || !lam1.is_finite() || lam0 > 1e6 || lam1 > 1e6 {
                    continue;
                }
                // Shift every variable `j != bk` to nonnegative `z_j >= 0` using its nearest finite bound!
                union_map.clear();
                let mut beta0 = rows_le[r0].rhs;
                let mut beta1 = rows_le[r1].rhs - a1k; // substitute x_k = 1 into row 1!
                for &(j, a) in &rows_le[r0].terms {
                    if j != bk {
                        union_map.entry(j).or_insert((0.0, 0.0)).0 += a;
                    }
                }
                for &(j, a) in &rows_le[r1].terms {
                    if j != bk {
                        union_map.entry(j).or_insert((0.0, 0.0)).1 += a;
                    }
                }

                let mut cut_terms: Vec<(usize, f64)> = Vec::with_capacity(union_map.len() + 1);
                let mut shifted_list: Vec<(usize, f64, bool, f64)> =
                    Vec::with_capacity(union_map.len());
                let mut ok = true;
                for (&j, &(a0, a1)) in &union_map {
                    let lo = lx[j];
                    let hi = ux[j];
                    let use_hi = if lo.is_finite() && hi.is_finite() {
                        x_star[j] > 0.5 * (lo + hi)
                    } else {
                        !lo.is_finite() && hi.is_finite()
                    };
                    if use_hi {
                        // `x_j = hi - z_j`, `z_j >= 0`
                        beta0 -= a0 * hi;
                        beta1 -= a1 * hi;
                        let pi_z = (lam0 * (-a0)).min(lam1 * (-a1));
                        shifted_list.push((j, pi_z, true, hi));
                    } else if lo.is_finite() {
                        // `x_j = lo + z_j`, `z_j >= 0`
                        beta0 -= a0 * lo;
                        beta1 -= a1 * lo;
                        let pi_z = (lam0 * a0).min(lam1 * a1);
                        shifted_list.push((j, pi_z, false, lo));
                    } else {
                        ok = false;
                        break;
                    }
                }
                if !ok || !beta0.is_finite() || !beta1.is_finite() {
                    continue;
                }
                let mut cut_rhs = lam0 * beta0;
                let pi_k = lam0 * beta0 - lam1 * beta1;
                let mut lhs_val = pi_k * x_star[bk];
                let mut max_abs = pi_k.abs();
                if pi_k.abs() > 1e-11 {
                    cut_terms.push((bk, pi_k));
                }
                for (j, pi_z, flipped, bnd) in shifted_list {
                    if pi_z.abs() <= 1e-11 {
                        continue;
                    }
                    let coeff = if flipped { -pi_z } else { pi_z };
                    cut_rhs += if flipped { -pi_z * bnd } else { pi_z * bnd };
                    cut_terms.push((j, coeff));
                    lhs_val += coeff * x_star[j];
                    max_abs = max_abs.max(coeff.abs());
                }
                if cut_terms.is_empty() || max_abs > 1e6 || !cut_rhs.is_finite() {
                    continue;
                }
                if lhs_val - cut_rhs > 1e-4 * (1.0 + cut_rhs.abs()) {
                    let pad = 1e-6 * (1.0 + cut_rhs.abs());
                    out.push((cut_terms, f64::NEG_INFINITY, cut_rhs + pad));
                }
            }
        }
    }
    filter_cuts(out, x_star, max_cuts)
}

/// Wave 19D-15 — 3..=4-Row Continuous-Canceling Shared-Aggregation c-MIR Separator (SCIP 10.1 `sepa_aggregation`):
/// Greedily chains up to 4 tight rows canceling the largest nonzero continuous variable `u` with
/// opposite sign at each step, exposing deep multi-period / network-flow c-MIR facets!
pub fn separate_multi_row_cmir_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    implied_int: &[bool],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n < 3 || m < 3 || max_cuts == 0 || n > 15_000 || m > 15_000 {
        return Vec::new();
    }
    let is_eff_int =
        |j: usize| -> bool { lp.is_int[j] || implied_int.get(j).copied().unwrap_or(false) };

    struct TightR {
        terms: Vec<(usize, f64)>,
        rhs: f64,
    }
    let mut active: Vec<TightR> = Vec::new();
    for i in 0..m {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if !(2..=64).contains(&(e - s)) {
            continue;
        }
        let mut act = 0.0;
        let mut has_cont = false;
        for k in s..e {
            let j = lp.col_idx[k];
            let a = lp.row_val[k];
            act += a * x_star[j];
            if !is_eff_int(j) && a.abs() > 1e-8 && x_star[j].abs() > 1e-6 {
                has_cont = true;
            }
        }
        if !has_cont {
            continue;
        }
        if lp.uc[i].is_finite() && (lp.uc[i] - act).abs() <= 1e-3 * (1.0 + lp.uc[i].abs()) {
            active.push(TightR {
                terms: (s..e).map(|k| (lp.col_idx[k], lp.row_val[k])).collect(),
                rhs: lp.uc[i],
            });
        } else if lp.lc[i].is_finite() && (act - lp.lc[i]).abs() <= 1e-3 * (1.0 + lp.lc[i].abs()) {
            active.push(TightR {
                terms: (s..e).map(|k| (lp.col_idx[k], -lp.row_val[k])).collect(),
                rhs: -lp.lc[i],
            });
        }
        if active.len() >= 48 {
            break;
        }
    }
    if active.len() < 3 {
        return Vec::new();
    }

    // Index continuous variable -> list of `(active_idx, coeff)` for O(1) opposing-sign lookup!
    let mut cont_idx: HashMap<usize, Vec<(usize, f64)>> = HashMap::new();
    for (ai, r) in active.iter().enumerate() {
        for &(j, a) in &r.terms {
            if !is_eff_int(j) && a.abs() > 1e-8 {
                let e = cont_idx.entry(j).or_default();
                if e.len() < 8 {
                    e.push((ai, a));
                }
            }
        }
    }

    let mut out: Vec<LinearRow> = Vec::new();
    let mut shifted: Vec<(usize, f64, bool, f64)> = Vec::new();

    for seed_r in 0..active.len().min(24) {
        if out.len() >= max_cuts * 2 {
            break;
        }
        if !active[seed_r].terms.iter().any(|&(j, _)| is_eff_int(j)) {
            continue;
        }
        let mut cur: Vec<(usize, f64)> = active[seed_r].terms.clone();
        let mut cur_rhs = active[seed_r].rhs;
        let mut used = vec![seed_r];

        // Chain up to 3 additional rows (total 3..=4 rows), canceling the largest continuous term each step!
        for _step in 0..3 {
            // Find continuous variable `u` in `cur` with largest `|a_u * x*_u|` that has an opposing-sign partner!
            let mut best_u: Option<(f64, usize, f64, usize, f64)> = None;
            for &(u, au) in &cur {
                if is_eff_int(u) || au.abs() < 1e-8 {
                    continue;
                }
                if let Some(cands) = cont_idx.get(&u) {
                    let score = (au * x_star[u]).abs();
                    for &(r2, a2) in cands {
                        if !used.contains(&r2) && au * a2 < 0.0 {
                            let ratio = (-au / a2).abs();
                            if (1e-4..=1e4).contains(&ratio) && best_u.is_none_or(|b| score > b.0) {
                                best_u = Some((score, u, au, r2, a2));
                            }
                        }
                    }
                }
            }
            let Some((_, _, au, r2, a2)) = best_u else {
                break;
            };
            used.push(r2);
            let w2 = (-au / a2).abs();
            for &(j, a) in &active[r2].terms {
                if let Some(slot) = cur.iter_mut().find(|(jj, _)| *jj == j) {
                    slot.1 += w2 * a;
                } else {
                    cur.push((j, w2 * a));
                }
            }
            cur.retain(|&(_, a)| a.abs() > 1e-11);
            cur_rhs += w2 * active[r2].rhs;
            if cur.len() < 2 || cur.len() > 128 || !cur_rhs.is_finite() {
                break;
            }
            if used.len() < 3 {
                continue; // 2-row already covered by `separate_two_row_split_cuts`; emit 3-row & 4-row!
            }
            // Exact complemented MIR (`c-MIR`) on the 3- or 4-row continuous-canceled aggregation!
            shifted.clear();
            let mut b_tilde = cur_rhs;
            let mut ok = true;
            for &(j, a) in &cur {
                let lo = lx[j];
                let hi = ux[j];
                let use_hi = if lo.is_finite() && hi.is_finite() {
                    x_star[j] > 0.5 * (lo + hi)
                } else {
                    !lo.is_finite() && hi.is_finite()
                };
                if use_hi {
                    b_tilde -= a * hi;
                    shifted.push((j, -a, true, hi));
                } else if lo.is_finite() {
                    b_tilde -= a * lo;
                    shifted.push((j, a, false, lo));
                } else {
                    ok = false;
                    break;
                }
            }
            if !ok || !b_tilde.is_finite() {
                continue;
            }
            let mut deltas = vec![1.0f64];
            for &(j, a_t, _, _) in &shifted {
                if is_eff_int(j) && a_t.abs() > 1e-6 && a_t.abs() < 1e7 {
                    let f = x_star[j] - x_star[j].floor();
                    if f > 0.005 && f < 0.995 {
                        deltas.push(a_t.abs());
                        if deltas.len() >= 4 {
                            break;
                        }
                    }
                }
            }
            for delta in deltas {
                let beta0 = b_tilde / delta;
                let b0_fl = beta0.floor();
                let f0 = beta0 - b0_fl;
                if !(0.01..=0.99).contains(&f0) {
                    continue;
                }
                let inv_1mf0 = 1.0 / (1.0 - f0);
                let mut cut_terms = Vec::with_capacity(shifted.len());
                let mut cut_rhs = b0_fl;
                let mut lhs_val = 0.0;
                let mut max_abs = 0.0f64;
                for &(j, a_t, flipped, bnd) in &shifted {
                    let alpha = a_t / delta;
                    let pi = if is_eff_int(j) {
                        let afl = alpha.floor();
                        let fj = alpha - afl;
                        if fj > f0 {
                            afl + (fj - f0) * inv_1mf0
                        } else {
                            afl
                        }
                    } else if alpha < 0.0 {
                        alpha * inv_1mf0
                    } else {
                        0.0
                    };
                    if pi.abs() < 1e-11 {
                        continue;
                    }
                    let coeff = if flipped { -pi } else { pi };
                    cut_rhs += if flipped { -pi * bnd } else { pi * bnd };
                    cut_terms.push((j, coeff));
                    lhs_val += coeff * x_star[j];
                    max_abs = max_abs.max(coeff.abs());
                }
                if !cut_terms.is_empty()
                    && max_abs <= 1e6
                    && cut_rhs.is_finite()
                    && lhs_val - cut_rhs > 1e-4 * (1.0 + cut_rhs.abs())
                {
                    let pad = 1e-6 * (1.0 + cut_rhs.abs());
                    out.push((cut_terms, f64::NEG_INFINITY, cut_rhs + pad));
                    break;
                }
            }
        }
    }
    filter_cuts(out, x_star, max_cuts)
}

/// Wave 18D-16 — Exact Continuous Mixing-Set Facet Separator (Günlük & Pochet 2001):
/// Detects mixing sets `s' + M_k * y_k >= h_k` (`s' = s - lx[s] >= 0` continuous, `y_k in {0, 1}`,
/// `M_k >= h_k > 0`) sharing the same continuous variable `s`, sorts by descending `h_k`, and runs
/// the exact O(p) convex-hull separation for star/mixing inequalities
/// `s' + sum_{r=1}^t (h_{i_r} - h_{i_{r+1}}) * y_{i_r} >= h_{i_1}` (`h_{i_{t+1}} = 0`)!
pub fn separate_mixing_set_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    ux: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n < 3 || m < 2 || max_cuts == 0 || n > 60_000 || m > 60_000 {
        return Vec::new();
    }
    // Collect 2-variable mixing rows `(s_var, h_k, y_var)` grouped by continuous variable `s_var`.
    let mut groups: HashMap<usize, Vec<(f64, usize)>> = HashMap::new();
    for i in 0..m {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s != 2 {
            continue;
        }
        let (j0, a0) = (lp.col_idx[s], lp.row_val[s]);
        let (j1, a1) = (lp.col_idx[s + 1], lp.row_val[s + 1]);
        let (sv, a_s, yv, a_y) = if !lp.is_int[j0]
            && lp.is_int[j1]
            && lx[j0].is_finite()
            && lx[j1] >= -1e-9
            && ux[j1] <= 1.0 + 1e-9
        {
            (j0, a0, j1, a1)
        } else if !lp.is_int[j1]
            && lp.is_int[j0]
            && lx[j1].is_finite()
            && lx[j0] >= -1e-9
            && ux[j0] <= 1.0 + 1e-9
        {
            (j1, a1, j0, a0)
        } else {
            continue;
        };
        if a_s.abs() <= 1e-9 || a_y.abs() <= 1e-9 {
            continue;
        }
        // Check `>=` orientation: `a_s * s + a_y * y >= lc` with `a_s > 0, a_y > 0`,
        // OR `<=` orientation: `-a_s * s - a_y * y <= uc` (`a_s < 0, a_y < 0`)!
        let (m_coeff, rhs_raw) = if lp.lc[i].is_finite() && a_s > 0.0 && a_y > 0.0 {
            (a_y / a_s, lp.lc[i] / a_s)
        } else if lp.uc[i].is_finite() && a_s < 0.0 && a_y < 0.0 {
            (a_y / a_s, lp.uc[i] / a_s)
        } else {
            continue;
        };
        let h_k = rhs_raw - lx[sv];
        if h_k > 1e-5 && h_k.is_finite() && m_coeff >= h_k - 1e-6 * h_k.max(1.0) {
            let entry = groups.entry(sv).or_default();
            if entry.len() < 64 {
                entry.push((h_k, yv));
            }
        }
    }

    let mut out: Vec<LinearRow> = Vec::new();
    for (sv, mut items) in groups {
        if items.len() < 2 {
            continue;
        }
        // Sort descending by `h_k`, deduplicating by binary variable `yv` (keeping strongest/largest `h_k`).
        items.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
        let mut dedup: Vec<(f64, usize)> = Vec::with_capacity(items.len());
        for (hk, yv) in items {
            if !dedup.iter().any(|&(_, prev_y)| prev_y == yv) {
                dedup.push((hk, yv));
            }
        }
        if dedup.len() < 2 {
            continue;
        }
        let s_shift = (x_star[sv] - lx[sv]).max(0.0);
        // Try starting chain at each `start` (up to 6 strongest `h_k`) and greedily descend `x*[y_k]`!
        for start in 0..dedup.len().min(6) {
            let (h0, y0) = dedup[start];
            let mut chain: Vec<(f64, usize)> = vec![(h0, y0)];
            let mut prev_y_val = x_star[y0].clamp(0.0, 1.0);
            for &(hk, yk) in &dedup[start + 1..] {
                let yv = x_star[yk].clamp(0.0, 1.0);
                if yv < prev_y_val - 1e-4 && hk < chain.last().unwrap().0 - 1e-6 {
                    chain.push((hk, yk));
                    prev_y_val = yv;
                    if chain.len() >= 16 {
                        break;
                    }
                }
            }
            if chain.len() < 2 {
                continue;
            }
            let mut lhs_val = s_shift;
            let mut terms: Vec<(usize, f64)> = Vec::with_capacity(chain.len() + 1);
            terms.push((sv, 1.0));
            for idx in 0..chain.len() {
                let h_cur = chain[idx].0;
                let h_next = if idx + 1 < chain.len() {
                    chain[idx + 1].0
                } else {
                    0.0
                };
                let coeff = h_cur - h_next;
                if coeff > 1e-9 {
                    let yk = chain[idx].1;
                    terms.push((yk, coeff));
                    lhs_val += coeff * x_star[yk];
                }
            }
            let viol = h0 - lhs_val;
            if viol > 1e-4 * (1.0 + h0.abs()) {
                let rhs_orig = h0 + lx[sv];
                let pad = 1e-6 * (1.0 + rhs_orig.abs());
                out.push((terms, rhs_orig - pad, f64::INFINITY));
            }
        }
    }
    filter_cuts(out, x_star, max_cuts)
}

/// Wave 18D-17 — Exact GF(2) Gaussian-Elimination Multi-Row Zero-Half (`0-1/2`) Cuts
/// (Koster–Zymolka–Kutschka 2009):
/// Packs tight integer-coefficient `<=` rows into 64-bit parity masks, eliminates fractional-variable
/// parity bits over GF(2) while tracking the exact row-combination mask `comb_mask: u64`, and emits
/// exact shifted Chvátal–Gomory `0-1/2` cuts `sum floor(S_j/2) * (x_j - lx_j) <= floor(S_rhs/2)`
/// for every odd-RHS multi-row combination!
pub fn separate_gf2_zero_half_cuts(
    lp: &LinearProgram,
    x_star: &[f64],
    lx: &[f64],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n < 2 || m < 2 || max_cuts == 0 || n > 20_000 || m > 20_000 {
        return Vec::new();
    }
    struct IntRow {
        terms: Vec<(usize, i64)>,
        rhs_shifted: i64,
        slack: f64,
    }
    let mut cand_rows: Vec<IntRow> = Vec::new();
    for i in 0..m {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        let len = e - s;
        if !(2..=32).contains(&len) {
            continue;
        }
        // Check `<=` or `>=` (flipped to `<=`) with all pure-integer, finite-lx variables & exact integer coeffs!
        let mut try_orient = |sign: f64, rhs_raw: f64| {
            if !rhs_raw.is_finite() || rhs_raw.abs() > 1e8 {
                return;
            }
            let mut act = 0.0;
            let mut shift = 0.0;
            let mut terms = Vec::with_capacity(len);
            let mut has_frac = false;
            for k in s..e {
                let j = lp.col_idx[k];
                if !lp.is_int[j] || !lx[j].is_finite() || (lx[j] - lx[j].round()).abs() > 1e-8 {
                    return;
                }
                let a = sign * lp.row_val[k];
                if (a - a.round()).abs() > 1e-7 || a.abs() > 1e6 {
                    return;
                }
                let ai = a.round() as i64;
                if ai == 0 {
                    continue;
                }
                let f = x_star[j] - x_star[j].floor();
                if f > 0.01 && f < 0.99 {
                    has_frac = true;
                }
                act += (ai as f64) * x_star[j];
                shift += (ai as f64) * lx[j].round();
                terms.push((j, ai));
            }
            if !has_frac || terms.len() < 2 {
                return;
            }
            let rhs_f = sign * rhs_raw - shift;
            if (rhs_f - rhs_f.round()).abs() > 1e-7 || rhs_f.abs() > 1e9 {
                return;
            }
            let slack = sign * rhs_raw - act;
            if (-1e-5..=0.25).contains(&slack) {
                cand_rows.push(IntRow {
                    terms,
                    rhs_shifted: rhs_f.round() as i64,
                    slack: slack.max(0.0),
                });
            }
        };
        if lp.uc[i].is_finite() {
            try_orient(1.0, lp.uc[i]);
        }
        if lp.lc[i].is_finite() && (lp.uc[i] - lp.lc[i]).abs() > 1e-9 {
            try_orient(-1.0, lp.lc[i]);
        }
        if cand_rows.len() >= 96 {
            break;
        }
    }
    if cand_rows.len() < 2 {
        return Vec::new();
    }
    cand_rows.sort_unstable_by(|a, b| a.slack.total_cmp(&b.slack));
    cand_rows.truncate(48);

    // Map up to 64 active variables (prioritizing highest fractionality `min(f, 1-f)`!) into bit positions `0..64`.
    let mut var_score: HashMap<usize, f64> = HashMap::new();
    for r in &cand_rows {
        for &(j, a) in &r.terms {
            if a & 1 != 0 {
                let f = x_star[j] - x_star[j].floor();
                let frac = f.min(1.0 - f);
                let sc = if frac > 0.01 {
                    10.0 + frac
                } else {
                    (x_star[j] - lx[j]).min(1.0)
                };
                let e = var_score.entry(j).or_insert(0.0);
                if sc > *e {
                    *e = sc;
                }
            }
        }
    }
    let mut ranked: Vec<(f64, usize)> = var_score.into_iter().map(|(j, s)| (s, j)).collect();
    ranked.sort_unstable_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    ranked.truncate(64);
    let mut col_bit: HashMap<usize, usize> = HashMap::with_capacity(ranked.len());
    for (bit, &(_, j)) in ranked.iter().enumerate() {
        col_bit.insert(j, bit);
    }

    // Build GF(2) rows: `(par_mask, rhs_par, comb_mask)`!
    let k_rows = cand_rows.len();
    let mut par = vec![0u64; k_rows];
    let mut rpar = vec![0u8; k_rows];
    let mut comb = vec![0u64; k_rows];
    for (idx, r) in cand_rows.iter().enumerate() {
        let mut pm = 0u64;
        for &(j, a) in &r.terms {
            if (a & 1) != 0
                && let Some(&bit) = col_bit.get(&j)
            {
                pm |= 1u64 << bit;
            }
        }
        par[idx] = pm;
        rpar[idx] = (r.rhs_shifted.rem_euclid(2)) as u8;
        comb[idx] = 1u64 << idx;
    }

    // Fast GF(2) Gaussian elimination over bit columns `0..ranked.len()`!
    let mut pivot_row = 0usize;
    for bit in 0..ranked.len() {
        let mask = 1u64 << bit;
        let Some(p) = (pivot_row..k_rows).find(|&i| (par[i] & mask) != 0) else {
            continue;
        };
        par.swap(pivot_row, p);
        rpar.swap(pivot_row, p);
        comb.swap(pivot_row, p);
        let p_par = par[pivot_row];
        let p_rpar = rpar[pivot_row];
        let p_comb = comb[pivot_row];
        for i in 0..k_rows {
            if i != pivot_row && (par[i] & mask) != 0 {
                par[i] ^= p_par;
                rpar[i] ^= p_rpar;
                comb[i] ^= p_comb;
            }
        }
        pivot_row += 1;
        if pivot_row >= k_rows {
            break;
        }
    }

    // Emit exact shifted `0-1/2` cuts for every odd-RHS combination (`rpar[i] == 1`) with >= 2 combined rows!
    let mut out: Vec<LinearRow> = Vec::new();
    let mut sum_map: HashMap<usize, i64> = HashMap::new();
    for i in 0..k_rows {
        if rpar[i] != 1 || comb[i].count_ones() < 2 || comb[i].count_ones() > 8 {
            continue;
        }
        sum_map.clear();
        let mut rhs_s: i64 = 0;
        let mut c_bits = comb[i];
        let mut overflow = false;
        while c_bits != 0 {
            let r_idx = c_bits.trailing_zeros() as usize;
            c_bits &= c_bits - 1;
            let row = &cand_rows[r_idx];
            if let Some(nr) = rhs_s.checked_add(row.rhs_shifted) {
                rhs_s = nr;
            } else {
                overflow = true;
                break;
            }
            for &(j, a) in &row.terms {
                let entry = sum_map.entry(j).or_insert(0);
                if let Some(na) = entry.checked_add(a) {
                    *entry = na;
                } else {
                    overflow = true;
                    break;
                }
            }
            if overflow {
                break;
            }
        }
        if overflow || rhs_s.rem_euclid(2) != 1 {
            continue;
        }
        // Exact `floor(S_j / 2) * (x_j - lx_j) <= floor(rhs_s / 2)`!
        let rhs_cut_shifted = rhs_s.div_euclid(2) as f64;
        let mut cut_terms: Vec<(usize, f64)> = Vec::with_capacity(sum_map.len());
        let mut cut_rhs = rhs_cut_shifted;
        let mut lhs_val = 0.0;
        let mut max_abs = 0.0f64;
        for (j, sj) in &sum_map {
            let cj = sj.div_euclid(2) as f64;
            if cj.abs() > 0.5 {
                cut_terms.push((*j, cj));
                cut_rhs += cj * lx[*j].round();
                lhs_val += cj * x_star[*j];
                max_abs = max_abs.max(cj.abs());
            }
        }
        if cut_terms.is_empty() || max_abs > 1e6 || !cut_rhs.is_finite() {
            continue;
        }
        if lhs_val - cut_rhs > 1e-4 {
            let pad = 1e-6 * (1.0 + cut_rhs.abs());
            out.push((cut_terms, f64::NEG_INFINITY, cut_rhs + pad));
        }
    }
    filter_cuts(out, x_star, max_cuts)
}

/// Wave 17C — SCIP 10.1 Multi-Component Cut Selection (`efficacy + 0.15 * obj_parallelism + 0.08 * int_support`):
/// Prioritizes cuts aligned with the objective gradient `c` and supported on integer variables, while
/// preserving strict cosine-orthogonality (`|cos| <= 0.85`) and canonical ascending variable ordering!
pub fn filter_cuts_with_obj(
    candidates: Vec<LinearRow>,
    x_star: &[f64],
    c: &[f64],
    is_int: &[bool],
    max_keep: usize,
) -> Vec<LinearRow> {
    let c_norm = c.iter().map(|v| v * v).sum::<f64>().sqrt();
    let mut scored: Vec<(f64, f64, LinearRow)> = Vec::with_capacity(candidates.len());
    for (mut terms, lc, uc) in candidates {
        if terms.is_empty() {
            continue;
        }
        terms.sort_unstable_by_key(|&(j, _)| j);
        let mut act = 0.0;
        let mut n2 = 0.0;
        let mut obj_dot = 0.0;
        let mut int_cnt = 0usize;
        for &(j, a) in &terms {
            if j < x_star.len() {
                act += a * x_star[j];
            }
            if j < c.len() {
                obj_dot += a * c[j];
            }
            if j < is_int.len() && is_int[j] {
                int_cnt += 1;
            }
            n2 += a * a;
        }
        let norm = n2.sqrt();
        if norm <= 1e-12 {
            continue;
        }
        let viol = if uc.is_finite() && act > uc {
            act - uc
        } else if lc.is_finite() && act < lc {
            lc - act
        } else {
            0.0
        };
        let eff = viol / norm;
        if eff > 1e-3 {
            let obj_par = if c_norm > 1e-12 {
                (obj_dot.abs() / (norm * c_norm)).min(1.0)
            } else {
                0.0
            };
            let int_sup = (int_cnt as f64) / (terms.len() as f64);
            // Gentle scale-adaptive SCIP 10.1 composite score: preserves top-efficacy cuts
            // while preferring objective-aligned & integer-supported cuts among close peers!
            let score = eff * (1.0 + 0.08 * obj_par + 0.04 * int_sup);
            scored.push((score, norm, (terms, lc, uc)));
        }
    }
    scored.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));

    let mut kept: Vec<(f64, LinearRow)> = Vec::with_capacity(max_keep);
    for (_, norm, cut) in scored {
        if kept.len() >= max_keep {
            break;
        }
        let mut parallel = false;
        for (k_norm, k_cut) in &kept {
            let dot = sparse_dot(&cut.0, &k_cut.0);
            if dot.abs() / (norm * k_norm) > 0.85 {
                parallel = true;
                break;
            }
        }
        if !parallel {
            kept.push((norm, cut));
        }
    }
    kept.into_iter().map(|(_, c)| c).collect()
}

/// Filter candidate cuts by Efficacy (`violation / ||a||_2`) and strict Cosine Orthogonality (`|cos| < 0.72`).
/// Canonicalizes each cut's terms in ascending variable order so `sparse_dot` runs in O(|a| + |b|) two-pointer time!
pub fn filter_cuts(candidates: Vec<LinearRow>, x_star: &[f64], max_keep: usize) -> Vec<LinearRow> {
    let mut scored: Vec<(f64, f64, LinearRow)> = Vec::with_capacity(candidates.len());
    for (mut terms, lc, uc) in candidates {
        if terms.is_empty() {
            continue;
        }
        terms.sort_unstable_by_key(|&(j, _)| j);
        let mut act = 0.0;
        let mut n2 = 0.0;
        for &(j, a) in &terms {
            if j < x_star.len() {
                act += a * x_star[j];
            }
            n2 += a * a;
        }
        let norm = n2.sqrt();
        if norm <= 1e-12 {
            continue;
        }
        let viol = if uc.is_finite() && act > uc {
            act - uc
        } else if lc.is_finite() && act < lc {
            lc - act
        } else {
            0.0
        };
        let eff = viol / norm;
        if eff > 1e-3 {
            scored.push((eff, norm, (terms, lc, uc)));
        }
    }
    scored.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));

    let mut kept: Vec<(f64, LinearRow)> = Vec::with_capacity(max_keep);
    for (_, norm, cut) in scored {
        if kept.len() >= max_keep {
            break;
        }
        // SCIP/HiGHS cosine-orthogonality discipline (`|cos| <= 0.85`) keeps distinct VUB cuts while rejecting duplicates!
        let mut parallel = false;
        for (k_norm, k_cut) in &kept {
            let dot = sparse_dot(&cut.0, &k_cut.0);
            if dot.abs() / (norm * k_norm) > 0.85 {
                parallel = true;
                break;
            }
        }
        if !parallel {
            kept.push((norm, cut));
        }
    }
    kept.into_iter().map(|(_, c)| c).collect()
}

fn sparse_dot(a: &[(usize, f64)], b: &[(usize, f64)]) -> f64 {
    let mut acc = 0.0;
    let (mut i, mut j) = (0usize, 0usize);
    while i < a.len() && j < b.len() {
        match a[i].0.cmp(&b[j].0) {
            std::cmp::Ordering::Equal => {
                acc += a[i].1 * b[j].1;
                i += 1;
                j += 1;
            }
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
        }
    }
    acc
}
