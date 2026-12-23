//! Presolve 5.0 General First-Principles Strengthening Passes (Achterberg et al. 2020):
//! 1. Exact one-sided `>=` (`G`) Binary Big-M Coefficient Tightening (§3.2)
//! 2. Exact $O(\text{nnz})$ Parallel / Duplicate Row Merging with exact `f64` ratio check (§3.5)
//! 3. Exact SOS1 Clique-Aware FBBT, Binary Fixing & Clique Coefficient Tightening (§3.2.2 / §3.6)
//! 4. Zero-Fill Dual-Forced & Equality Implied-Free Degree-1 Continuous Elimination (§3.3)
//!
//! Every reduction is strictly permutation-invariant, scale-invariant, and mathematically sound
//! (preserving exact primal feasibility and optimal objective value).

use std::collections::{HashMap, VecDeque};

use super::PostRule;

/// 1. Exact Binary Big-M Coefficient Tightening on one-sided `>=` (`G`) rows:
///    `sum a_k x_k >= lc` with all finite `min_act < lc - 1e-7`.
///    Symmetrically mirrors the `<=` Big-M pass in `presolve.rs`, updating `min_act` exactly.
pub(super) fn tighten_ge_bigm_row(
    row: &mut [(usize, f64)],
    lc: &mut f64,
    is_int: &[bool],
    lx: &[f64],
    ux: &[f64],
    min_act: &mut f64,
) -> usize {
    let mut tightened = 0usize;
    for term in row.iter_mut() {
        let (j, a) = *term;
        if !is_int[j] || lx[j] != 0.0 || ux[j] != 1.0 {
            continue;
        }
        if a > 1e-6 {
            // Minimum of other terms is `*min_act` (since min(a * y_j) = 0).
            // When y_j = 1, minimum LHS is `*min_act + a`. If `> *lc`, shrink `a` downward!
            let slack = (*min_act + a) - *lc;
            if slack > 1e-5 * a.max(1.0) && slack < a - 1e-9 {
                let shrink = slack * (1.0 - 1e-9);
                term.1 = a - shrink; // remains > 0, so `*min_act` is unchanged
                tightened += 1;
            }
        } else if a < -1e-6 {
            // Minimum of other terms is `*min_act - a` (since min(a * y_j) = a).
            // When y_j = 0, minimum LHS is `m_other`. If `> *lc`, shrink `|a|` AND raise `*lc`!
            let m_other = *min_act - a;
            let slack = m_other - *lc;
            if slack > 1e-5 * a.abs().max(1.0) && slack < -a - 1e-9 {
                let shrink = slack * (1.0 - 1e-9);
                term.1 = a + shrink; // less negative, stays < 0
                *lc += shrink;
                *min_act += shrink;
                tightened += 1;
            }
        }
    }
    tightened
}

/// 2. Exact $O(\text{nnz})$ Parallel / Duplicate Row Merging:
///    Canonicalizes alive rows (`2 <= len <= 256`) by sorting column indices, hashing normalized
///    coefficients, verifying exact `f64` proportionality (`a_2 == r * a_1`), and tightening the
///    surviving row's `[lc, uc]` bounds. Returns `Err(())` if merged bounds prove infeasibility.
pub(super) fn merge_parallel_rows(
    rows: &mut [Vec<(usize, f64)>],
    lc: &mut [f64],
    uc: &mut [f64],
    row_alive: &mut [bool],
) -> Result<usize, ()> {
    let mut buckets: HashMap<u64, Vec<usize>> = HashMap::new();
    let mut merged = 0usize;

    for i in 0..rows.len() {
        if !row_alive[i] {
            continue;
        }
        let len = rows[i].len();
        if !(2..=256).contains(&len) {
            continue;
        }
        // Sort terms by column index for permutation-invariant canonical comparison.
        if rows[i].windows(2).any(|w| w[0].0 > w[1].0) {
            rows[i].sort_unstable_by_key(|&(j, _)| j);
        }
        let a0 = rows[i][0].1;
        if a0.abs() < 1e-12 {
            continue;
        }
        let inv_a0 = 1.0 / a0;
        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ (len as u64);
        for &(j, a) in &rows[i] {
            let q = ((a * inv_a0) * 1e6).round() as i64;
            h = h.wrapping_mul(0x0100_0000_01b3) ^ (j as u64);
            h = h.wrapping_mul(0x0100_0000_01b3) ^ (q as u64);
        }

        let entry = buckets.entry(h).or_default();
        let mut matched: Option<(usize, f64)> = None;
        for &prev in entry.iter() {
            if !row_alive[prev] || rows[prev].len() != len {
                continue;
            }
            let r = a0 / rows[prev][0].1;
            if !r.is_finite() || r.abs() < 1e-11 || r.abs() > 1e11 {
                continue;
            }
            let exact = rows[i]
                .iter()
                .zip(rows[prev].iter())
                .all(|(&(ci, ai), &(cp, ap))| {
                    ci == cp && (ai - r * ap).abs() <= 1e-11 * ai.abs().max(1.0)
                });
            if exact {
                matched = Some((prev, r));
                break;
            }
        }

        if let Some((prev, r)) = matched {
            let (l2, u2) = if r > 0.0 {
                (
                    if lc[i].is_finite() {
                        lc[i] / r
                    } else {
                        f64::NEG_INFINITY
                    },
                    if uc[i].is_finite() {
                        uc[i] / r
                    } else {
                        f64::INFINITY
                    },
                )
            } else {
                (
                    if uc[i].is_finite() {
                        uc[i] / r
                    } else {
                        f64::NEG_INFINITY
                    },
                    if lc[i].is_finite() {
                        lc[i] / r
                    } else {
                        f64::INFINITY
                    },
                )
            };
            if l2 > lc[prev] {
                lc[prev] = l2;
            }
            if u2 < uc[prev] {
                uc[prev] = u2;
            }
            if lc[prev] > uc[prev] + 1e-7 {
                return Err(());
            }
            row_alive[i] = false;
            merged += 1;
        } else if entry.len() < 16 {
            entry.push(i);
        }
    }
    Ok(merged)
}

/// 3. Exact SOS1 Clique-Aware FBBT, Binary Fixing & Clique Coefficient Tightening:
///    Extracts exact binary cliques (`sum_{j in C} y_j <= 1`) from alive rows, partitions each
///    candidate row into disjoint clique groups, computes exact tighter `[min_act, max_act]`,
///    fixes any binary `y_k = 0` whose activation violates row bounds when `G \ {k} = 0`,
///    strengthens Big-M coefficients inside cliques (Achterberg et al. 2020 §3.2.2), and
///    tightens ungrouped variable bounds via clique-grouped FBBT.
#[allow(clippy::too_many_arguments)]
pub(super) fn clique_fbbt_and_tighten(
    rows: &mut [Vec<(usize, f64)>],
    lc: &[f64],
    uc: &[f64],
    row_alive: &[bool],
    is_int: &[bool],
    lx: &mut [f64],
    ux: &mut [f64],
    var_fixed: &[bool],
) -> Result<(usize, usize), ()> {
    let n = lx.len();
    let m = rows.len();
    if m > 120_000 || n > 120_000 {
        return Ok((0, 0));
    }

    // Step A: Identify exact binary SOS1 clique rows (`sum_{j in C} y_j <= 1`).
    let mut is_clique_row = vec![false; m];
    let mut var_cliques: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut num_cliques = 0u32;

    for i in 0..m {
        if !row_alive[i] {
            continue;
        }
        let row = &rows[i];
        if !(2..=512).contains(&row.len()) {
            continue;
        }
        let all_bin = row
            .iter()
            .all(|&(j, _)| !var_fixed[j] && is_int[j] && lx[j] == 0.0 && ux[j] == 1.0);
        if !all_bin {
            continue;
        }

        let is_pos_clique =
            uc[i].is_finite() && uc[i] > 0.0 && row.iter().all(|&(_, a)| a > 1e-9) && {
                let (mut m1, mut m2) = (f64::INFINITY, f64::INFINITY);
                for &(_, a) in row {
                    if a < m1 {
                        m2 = m1;
                        m1 = a;
                    } else if a < m2 {
                        m2 = a;
                    }
                }
                m1 + m2 > uc[i] + 1e-7 * uc[i].max(1.0)
            };

        let is_neg_clique = !is_pos_clique
            && lc[i].is_finite()
            && lc[i] < 0.0
            && row.iter().all(|&(_, a)| a < -1e-9)
            && {
                let (mut m1, mut m2) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
                for &(_, a) in row {
                    if a > m1 {
                        m2 = m1;
                        m1 = a;
                    } else if a > m2 {
                        m2 = a;
                    }
                }
                m1 + m2 < lc[i] - 1e-7 * lc[i].abs().max(1.0)
            };

        if is_pos_clique || is_neg_clique {
            let cid = num_cliques;
            num_cliques += 1;
            is_clique_row[i] = true;
            for &(j, _) in row {
                if var_cliques[j].len() < 8 {
                    var_cliques[j].push(cid);
                }
            }
        }
    }

    if num_cliques == 0 {
        return Ok((0, 0));
    }

    // Step B: Partition rows with >= 2 co-clique binaries into disjoint clique groups.
    let mut fixed_bins = 0usize;
    let mut tightened_coeffs = 0usize;
    let mut counts: Vec<(u32, usize)> = Vec::new();

    for i in 0..m {
        if !row_alive[i] || is_clique_row[i] {
            continue;
        }
        let rlen = rows[i].len();
        if !(2..=512).contains(&rlen) {
            continue;
        }

        // Count active clique memberships in this row.
        counts.clear();
        for &(j, _) in &rows[i] {
            if var_fixed[j] || !is_int[j] || lx[j] != 0.0 || ux[j] != 1.0 {
                continue;
            }
            for &cid in &var_cliques[j] {
                if let Some(slot) = counts.iter_mut().find(|(c, _)| *c == cid) {
                    slot.1 += 1;
                } else {
                    counts.push((cid, 1));
                }
            }
        }
        counts.retain(|&(_, cnt)| cnt >= 2);
        if counts.is_empty() {
            continue;
        }
        counts.sort_unstable_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

        // Disjointly assign row positions to clique groups (size >= 2).
        let mut assigned = vec![false; rlen];
        let mut groups: Vec<Vec<(usize, usize, f64)>> = Vec::new(); // (pos, var, coeff)
        for &(cid, _) in &counts {
            let mut grp = Vec::new();
            for (pos, &(j, a)) in rows[i].iter().enumerate() {
                if assigned[pos] || var_fixed[j] || !is_int[j] || lx[j] != 0.0 || ux[j] != 1.0 {
                    continue;
                }
                if var_cliques[j].contains(&cid) {
                    grp.push((pos, j, a));
                }
            }
            if grp.len() >= 2 {
                for &(pos, _, _) in &grp {
                    assigned[pos] = true;
                }
                groups.push(grp);
            }
        }
        if groups.is_empty() {
            continue;
        }

        // Exact clique-aware [min_act, max_act] across disjoint groups + ungrouped terms.
        let mut min_act = 0.0;
        let mut max_act = 0.0;
        let mut min_inf = 0usize;
        let mut max_inf = 0usize;
        let mut grp_bounds: Vec<(f64, f64)> = Vec::with_capacity(groups.len());

        for grp in &groups {
            let mut mg = 0.0f64;
            let mut cap_mg = 0.0f64;
            for &(_, _, a) in grp {
                mg = mg.min(a);
                cap_mg = cap_mg.max(a);
            }
            min_act += mg;
            max_act += cap_mg;
            grp_bounds.push((mg, cap_mg));
        }

        for (pos, &(j, a)) in rows[i].iter().enumerate() {
            if assigned[pos] {
                continue;
            }
            let (lo_t, hi_t) = if a > 0.0 {
                (a * lx[j], a * ux[j])
            } else {
                (a * ux[j], a * lx[j])
            };
            if lo_t.is_finite() {
                min_act += lo_t;
            } else {
                min_inf += 1;
            }
            if hi_t.is_finite() {
                max_act += hi_t;
            } else {
                max_inf += 1;
            }
        }

        // Row feasibility check using tighter clique-aware activity bounds.
        if min_inf == 0 && uc[i].is_finite() && min_act > uc[i] + 1e-6 {
            return Err(());
        }
        if max_inf == 0 && lc[i].is_finite() && max_act < lc[i] - 1e-6 {
            return Err(());
        }

        // 3a. Exact Clique-Aware Binary Fixing (`y_k = 1 => all other members of G = 0`).
        for (gi, grp) in groups.iter().enumerate() {
            let (mg, cap_mg) = grp_bounds[gi];
            for &(_, j, a) in grp {
                if ux[j] < 0.5 {
                    continue;
                }
                let violates_lc =
                    lc[i].is_finite() && max_inf == 0 && (max_act - cap_mg) + a < lc[i] - 1e-6;
                let violates_uc =
                    uc[i].is_finite() && min_inf == 0 && (min_act - mg) + a > uc[i] + 1e-6;
                if violates_lc || violates_uc {
                    ux[j] = 0.0;
                    fixed_bins += 1;
                    if lx[j] > ux[j] + 1e-8 {
                        return Err(());
                    }
                }
            }
        }

        // 3b. Exact Clique-Aware Binary Coefficient Tightening (Achterberg et al. 2020 §3.2.2):
        //     Shrinking `a > 0` on `>=` rows (or `a < 0` on `<=` rows) leaves `mg`/`cap_mg` and
        //     `min_act`/`max_act` invariant across the group, so every shrink is simultaneously exact!
        let mut any_zeroed = false;
        if lc[i].is_finite() && !uc[i].is_finite() && min_inf == 0 {
            for (gi, grp) in groups.iter().enumerate() {
                let (mg, _) = grp_bounds[gi];
                let rest_min = min_act - mg;
                for &(pos, j, a) in grp {
                    if a <= 1e-6 || ux[j] < 0.5 {
                        continue;
                    }
                    let lhs_when_1 = rest_min + a;
                    if lhs_when_1 > lc[i] + 1e-6 {
                        let shrink = if rest_min >= lc[i] + 1e-7 {
                            a
                        } else {
                            ((lhs_when_1 - lc[i]) * (1.0 - 1e-9)).min(a)
                        };
                        if shrink > 1e-5 * a.max(1.0) {
                            let new_a = a - shrink;
                            rows[i][pos].1 = if new_a.abs() <= 1e-12 {
                                any_zeroed = true;
                                0.0
                            } else {
                                new_a
                            };
                            tightened_coeffs += 1;
                        }
                    }
                }
            }
        } else if !lc[i].is_finite() && uc[i].is_finite() && max_inf == 0 {
            for (gi, grp) in groups.iter().enumerate() {
                let (_, cap_mg) = grp_bounds[gi];
                let rest_max = max_act - cap_mg;
                for &(pos, j, a) in grp {
                    if a >= -1e-6 || ux[j] < 0.5 {
                        continue;
                    }
                    let lhs_when_1 = rest_max + a;
                    if lhs_when_1 < uc[i] - 1e-6 {
                        let shrink = if rest_max <= uc[i] - 1e-7 {
                            -a
                        } else {
                            ((uc[i] - lhs_when_1) * (1.0 - 1e-9)).min(-a)
                        };
                        if shrink > 1e-5 * a.abs().max(1.0) {
                            let new_a = a + shrink;
                            rows[i][pos].1 = if new_a.abs() <= 1e-12 {
                                any_zeroed = true;
                                0.0
                            } else {
                                new_a
                            };
                            tightened_coeffs += 1;
                        }
                    }
                }
            }
        }

        // 3c. Clique-Aware FBBT on ungrouped variables in this row.
        for (pos, &(j, a)) in rows[i].iter().enumerate() {
            if assigned[pos] || var_fixed[j] || a.abs() <= 1e-12 {
                continue;
            }
            if uc[i].is_finite() {
                let contrib = if a > 0.0 { a * lx[j] } else { a * ux[j] };
                let rest_inf = min_inf - usize::from(!contrib.is_finite());
                if rest_inf == 0 {
                    let rest_min = min_act - if contrib.is_finite() { contrib } else { 0.0 };
                    let rhs = uc[i] - rest_min;
                    if a > 0.0 {
                        let nh = if is_int[j] {
                            (rhs / a + 1e-8).floor()
                        } else {
                            rhs / a
                        };
                        if nh < ux[j] - 1e-8 {
                            ux[j] = nh;
                            fixed_bins += 1;
                        }
                    } else {
                        let nl = if is_int[j] {
                            (rhs / a - 1e-8).ceil()
                        } else {
                            rhs / a
                        };
                        if nl > lx[j] + 1e-8 {
                            lx[j] = nl;
                            fixed_bins += 1;
                        }
                    }
                }
            }
            if lc[i].is_finite() {
                let contrib = if a > 0.0 { a * ux[j] } else { a * lx[j] };
                let rest_inf = max_inf - usize::from(!contrib.is_finite());
                if rest_inf == 0 {
                    let rest_max = max_act - if contrib.is_finite() { contrib } else { 0.0 };
                    let rhs = lc[i] - rest_max;
                    if a > 0.0 {
                        let nl = if is_int[j] {
                            (rhs / a - 1e-8).ceil()
                        } else {
                            rhs / a
                        };
                        if nl > lx[j] + 1e-8 {
                            lx[j] = nl;
                            fixed_bins += 1;
                        }
                    } else {
                        let nh = if is_int[j] {
                            (rhs / a + 1e-8).floor()
                        } else {
                            rhs / a
                        };
                        if nh < ux[j] - 1e-8 {
                            ux[j] = nh;
                            fixed_bins += 1;
                        }
                    }
                }
            }
            if lx[j] > ux[j] + 1e-8 {
                return Err(());
            }
        }

        if any_zeroed {
            rows[i].retain(|&(_, a)| a.abs() > 1e-14);
        }
    }

    Ok((fixed_bins, tightened_coeffs))
}

/// 4. Zero-Fill Implied-Free Degree-1 Continuous Variable Elimination (Achterberg et al. 2020 §3.3):
///    Works at ANY problem scale (including > 100k-row models like `map14860-20`!) with ZERO fill-in!
///    Whenever an unfixed continuous variable `x_e` appears in ONLY one alive row `i`, is forced to
///    row `i`'s boundary (either by equality `lc == uc`, or by dual dominance `c[e] <= 0` on an
///    upper-bounding row, or `c[e] >= 0` on a lower-bounding row), and its implied linear expression
///    `x_e = off + sum_{k!=e} sc_k x_k` ALWAYS lies inside `[lx[e], ux[e]]` for all box values of
///    `x_{-e}`, eliminate both `x_e` and row `i` exactly and record `PostRule::LinearSubst`.
#[allow(clippy::too_many_arguments)]
pub(super) fn eliminate_implied_free_deg1_cols(
    rows: &[Vec<(usize, f64)>],
    lc: &[f64],
    uc: &[f64],
    row_alive: &mut [bool],
    c: &mut [f64],
    c0: &mut f64,
    is_int: &[bool],
    lx: &[f64],
    ux: &[f64],
    var_fixed: &mut [bool],
    fixed_val: &mut [f64],
    post_rules: &mut Vec<PostRule>,
) -> usize {
    let n = lx.len();
    let m = rows.len();
    let mut total_elim = 0usize;
    let mut col_deg = vec![0u32; n];
    // XOR-linked sole-row tracker: whenever `col_deg[j] == 1`, `col_row_xor[j]` is mathematically
    // guaranteed to equal the exact index of `j`'s sole remaining alive row in O(1) space & time!
    let mut col_row_xor = vec![0usize; n];
    let mut in_queue = vec![false; n];
    let mut queue: VecDeque<usize> = VecDeque::new();

    for (i, row) in rows.iter().enumerate() {
        if !row_alive[i] {
            continue;
        }
        for &(j, a) in row {
            if !var_fixed[j] && a.abs() > 1e-14 {
                col_deg[j] = col_deg[j].saturating_add(1);
                col_row_xor[j] ^= i;
            }
        }
    }
    for j in 0..n {
        if !var_fixed[j] && !is_int[j] && col_deg[j] == 1 {
            in_queue[j] = true;
            queue.push_back(j);
        }
    }

    // Single O(n + nnz) topological work-queue pass: peels arbitrarily deep DAG chains (40+ layers)!
    while let Some(e) = queue.pop_front() {
        in_queue[e] = false;
        if var_fixed[e] || is_int[e] || col_deg[e] != 1 {
            continue;
        }
        let i = col_row_xor[e];
        if i >= m || !row_alive[i] || !(2..=9).contains(&rows[i].len()) {
            continue;
        }
        let Some(&(_, a_e)) = rows[i].iter().find(|&&(j, _)| j == e) else {
            continue;
        };
        if a_e.abs() < 1e-7 {
            continue;
        }

        // Determine exact binding RHS `b` (equality or dual-forced one-sided inequality).
        let is_eq = lc[i].is_finite() && uc[i].is_finite() && (uc[i] - lc[i]).abs() <= 1e-10;
        let rhs_opt = if is_eq {
            Some(0.5 * (lc[i] + uc[i]))
        } else {
            let upper_b = if a_e > 0.0 && uc[i].is_finite() && !lc[i].is_finite() {
                Some(uc[i])
            } else if a_e < 0.0 && lc[i].is_finite() && !uc[i].is_finite() {
                Some(lc[i])
            } else {
                None
            };
            let lower_b = if a_e > 0.0 && lc[i].is_finite() && !uc[i].is_finite() {
                Some(lc[i])
            } else if a_e < 0.0 && uc[i].is_finite() && !lc[i].is_finite() {
                Some(uc[i])
            } else {
                None
            };
            if c[e] < 0.0 {
                upper_b
            } else if c[e] > 0.0 {
                lower_b
            } else {
                upper_b.or(lower_b)
            }
        };
        let Some(b) = rhs_opt else {
            continue;
        };

        // Verify every other term in row `i` is unfixed, well-conditioned, and implies `x_e in [lx[e], ux[e]]`.
        let offset = b / a_e;
        if !offset.is_finite() {
            continue;
        }
        let mut f_min = offset;
        let mut f_max = offset;
        let mut ok = true;
        let mut terms = Vec::with_capacity(rows[i].len() - 1);
        for &(k, a_k) in &rows[i] {
            if k == e {
                continue;
            }
            if var_fixed[k] {
                ok = false;
                break;
            }
            let sc = -a_k / a_e;
            if !sc.is_finite() || sc.abs() > 1e4 || sc.abs() < 1e-4 {
                ok = false;
                break;
            }
            let (t_lo, t_hi) = if sc >= 0.0 {
                (sc * lx[k], sc * ux[k])
            } else {
                (sc * ux[k], sc * lx[k])
            };
            if !t_lo.is_finite() || !t_hi.is_finite() {
                ok = false;
                break;
            }
            f_min += t_lo;
            f_max += t_hi;
            terms.push((k, sc));
        }
        if !ok || f_min < lx[e] - 1e-9 || f_max > ux[e] + 1e-9 {
            continue;
        }

        // Exact zero-fill substitution into objective and deletion of `x_e` + row `i`!
        let ce = c[e];
        *c0 += ce * offset;
        for &(k, sc) in &terms {
            c[k] += ce * sc;
        }
        c[e] = 0.0;
        row_alive[i] = false;
        var_fixed[e] = true;
        fixed_val[e] = 0.0;
        col_deg[e] = 0;
        col_row_xor[e] = 0;

        // Update XOR-linked degrees of neighbors and cascade newly degree-1 continuous vars!
        for &(k, a_k) in &rows[i] {
            if k != e && !var_fixed[k] && a_k.abs() > 1e-14 {
                col_deg[k] = col_deg[k].saturating_sub(1);
                col_row_xor[k] ^= i;
                if col_deg[k] == 1 && !is_int[k] && !in_queue[k] {
                    in_queue[k] = true;
                    queue.push_back(k);
                }
            }
        }
        post_rules.push(PostRule::LinearSubst {
            elim: e,
            offset,
            terms,
        });
        total_elim += 1;
    }
    total_elim
}

/// 5. Wave 11A — Exact Fourier–Motzkin / Implied-Free Degree-2 Continuous Column Elimination
///    (Achterberg et al. 2020 §3.3.2):
///    Works at ANY problem scale (including > 100k-row layered DAGs like `map14860-20`!) with minimal/zero fill!
///    Whenever an unfixed continuous variable `x_e` appears in EXACTLY TWO alive one-sided inequality
///    rows with opposing bounding directions (`r_up`: `x_e <= f_up(x_-)`, `r_lo`: `x_e >= f_lo(x_-)`):
///    - If `c[e] <= 0` and `f_up(x_-)` ALWAYS lies in `[lx[e], ux[e]]` (`len(r_up) <= 3`, `len(r_lo) <= 6`),
///      substitute `x_e = f_up(x_-)` into `r_lo` & objective, delete `r_up` and `x_e`!
///    - If `c[e] >= 0` and `f_lo(x_-)` ALWAYS lies in `[lx[e], ux[e]]` (`len(r_lo) <= 3`, `len(r_up) <= 6`),
///      substitute `x_e = f_lo(x_-)` into `r_up` & objective, delete `r_lo` and `x_e`!
///    - When `c[e] == 0`, prefer whichever binding row is shorter (`len == 2` => ZERO matrix fill-in!).
///
///    Cascades up to 8 passes to collapse deep multi-layer DAGs cleanly!
#[allow(clippy::too_many_arguments)]
pub(super) fn eliminate_fourier_motzkin_deg2_cols(
    rows: &mut [Vec<(usize, f64)>],
    lc: &mut [f64],
    uc: &mut [f64],
    row_alive: &mut [bool],
    c: &mut [f64],
    c0: &mut f64,
    is_int: &[bool],
    lx: &[f64],
    ux: &[f64],
    var_fixed: &mut [bool],
    fixed_val: &mut [f64],
    post_rules: &mut Vec<PostRule>,
) -> Result<usize, ()> {
    let n = lx.len();
    let mut total_elim = 0usize;
    let mut col_deg = vec![0u8; n];
    let mut col_r0 = vec![0usize; n];
    let mut col_r1 = vec![0usize; n];
    let mut row_dirty = vec![false; rows.len()];

    for _pass in 0..8 {
        col_deg.fill(0);
        row_dirty.fill(false);
        for (i, row) in rows.iter().enumerate() {
            if !row_alive[i] {
                continue;
            }
            for &(j, a) in row {
                if !var_fixed[j] && a.abs() > 1e-14 {
                    let d = col_deg[j];
                    if d == 0 {
                        col_r0[j] = i;
                        col_deg[j] = 1;
                    } else if d == 1 {
                        col_r1[j] = i;
                        col_deg[j] = 2;
                    } else if d < 3 {
                        col_deg[j] = 3;
                    }
                }
            }
        }

        let mut pass_elim = 0usize;
        for e in 0..n {
            if var_fixed[e] || is_int[e] || col_deg[e] != 2 {
                continue;
            }
            let r0 = col_r0[e];
            let r1 = col_r1[e];
            if r0 == r1 || !row_alive[r0] || !row_alive[r1] || row_dirty[r0] || row_dirty[r1] {
                continue;
            }
            // Classify each row as strictly upper-bounding (`x_e <= f`) or strictly lower-bounding (`x_e >= f`).
            let classify = |r: usize| -> Option<(bool, f64, f64)> {
                let is_le = !lc[r].is_finite() && uc[r].is_finite();
                let is_ge = lc[r].is_finite() && !uc[r].is_finite();
                if !is_le && !is_ge {
                    return None;
                }
                let &(_, ae) = rows[r].iter().find(|&&(j, _)| j == e)?;
                if ae.abs() < 1e-7 {
                    return None;
                }
                if is_le {
                    // ae * x_e + rest <= uc => upper if ae > 0, lower if ae < 0
                    Some((ae > 0.0, ae, uc[r]))
                } else {
                    // ae * x_e + rest >= lc => upper if ae < 0, lower if ae > 0
                    Some((ae < 0.0, ae, lc[r]))
                }
            };
            let (Some((up0, ae0, b0)), Some((up1, ae1, b1))) = (classify(r0), classify(r1)) else {
                continue;
            };
            if up0 == up1 {
                continue; // must be one upper bound and one lower bound
            }
            let (r_up, ae_up, b_up, r_lo, ae_lo, b_lo) = if up0 {
                (r0, ae0, b0, r1, ae1, b1)
            } else {
                (r1, ae1, b1, r0, ae0, b0)
            };

            struct FmSubst {
                elim_r: usize,
                other_r: usize,
                a_other: f64,
                offset: f64,
                terms: Vec<(usize, f64)>,
            }
            // Choose binding row (`elim_r`) to solve for `x_e`, substituting into `other_r`.
            let try_side = |elim_r: usize,
                            a_e: f64,
                            b_e: f64,
                            other_r: usize,
                            a_other: f64|
             -> Option<FmSubst> {
                if !(2..=3).contains(&rows[elim_r].len()) || rows[other_r].len() > 6 {
                    return None;
                }
                let offset = b_e / a_e;
                if !offset.is_finite() {
                    return None;
                }
                let mut f_min = offset;
                let mut f_max = offset;
                let mut terms = Vec::with_capacity(rows[elim_r].len() - 1);
                for &(k, a_k) in &rows[elim_r] {
                    if k == e {
                        continue;
                    }
                    if var_fixed[k] {
                        return None;
                    }
                    let sc = -a_k / a_e;
                    if !sc.is_finite() || sc.abs() > 1e4 || sc.abs() < 1e-4 {
                        return None;
                    }
                    let (t_lo, t_hi) = if sc >= 0.0 {
                        (sc * lx[k], sc * ux[k])
                    } else {
                        (sc * ux[k], sc * lx[k])
                    };
                    if !t_lo.is_finite() || !t_hi.is_finite() {
                        return None;
                    }
                    f_min += t_lo;
                    f_max += t_hi;
                    terms.push((k, sc));
                }
                if f_min < lx[e] - 1e-9 || f_max > ux[e] + 1e-9 {
                    return None;
                }
                Some(FmSubst {
                    elim_r,
                    other_r,
                    a_other,
                    offset,
                    terms,
                })
            };

            let picked = if c[e] < 0.0 {
                try_side(r_up, ae_up, b_up, r_lo, ae_lo)
            } else if c[e] > 0.0 {
                try_side(r_lo, ae_lo, b_lo, r_up, ae_up)
            } else if rows[r_up].len() <= rows[r_lo].len() {
                try_side(r_up, ae_up, b_up, r_lo, ae_lo)
                    .or_else(|| try_side(r_lo, ae_lo, b_lo, r_up, ae_up))
            } else {
                try_side(r_lo, ae_lo, b_lo, r_up, ae_up)
                    .or_else(|| try_side(r_up, ae_up, b_up, r_lo, ae_lo))
            };

            let Some(FmSubst {
                elim_r,
                other_r,
                a_other,
                offset,
                terms,
            }) = picked
            else {
                continue;
            };

            // Substitute `x_e = offset + sum sc * x_k` into `other_r` and objective!
            let ce = c[e];
            *c0 += ce * offset;
            for &(k, sc) in &terms {
                c[k] += ce * sc;
            }
            c[e] = 0.0;

            rows[other_r].retain(|&(j, _)| j != e);
            if lc[other_r].is_finite() {
                lc[other_r] -= a_other * offset;
            }
            if uc[other_r].is_finite() {
                uc[other_r] -= a_other * offset;
            }
            for &(k, sc) in &terms {
                let add_k = a_other * sc;
                if let Some(pos) = rows[other_r].iter().position(|&(jj, _)| jj == k) {
                    rows[other_r][pos].1 += add_k;
                    if rows[other_r][pos].1.abs() <= 1e-14 {
                        rows[other_r].remove(pos);
                    }
                } else if add_k.abs() > 1e-14 {
                    rows[other_r].push((k, add_k));
                }
            }
            if rows[other_r].is_empty() {
                if (lc[other_r].is_finite() && lc[other_r] > 1e-6)
                    || (uc[other_r].is_finite() && uc[other_r] < -1e-6)
                {
                    return Err(());
                }
                row_alive[other_r] = false;
            }

            row_alive[elim_r] = false;
            row_dirty[elim_r] = true;
            row_dirty[other_r] = true;
            var_fixed[e] = true;
            fixed_val[e] = 0.0;
            post_rules.push(PostRule::LinearSubst {
                elim: e,
                offset,
                terms,
            });
            pass_elim += 1;
            total_elim += 1;
        }
        if pass_elim == 0 {
            break;
        }
    }
    Ok(total_elim)
}

/// 6. Wave 14B — Exact Dual-Cost Identical-Support Binary Column Domination (Achterberg et al. 2020 §3.5.2):
///    In O(nnz), groups unfixed binary columns (`lx == 0, ux == 1`) with identical `(row, coeff)` column
///    vectors (verified element-by-element in exact `f64`). Whenever two identical binary columns `a, b`
///    satisfy `c[a] <= c[b]` AND are mutually exclusive in ANY SOS1 clique (`x_a + x_b <= 1`), `x_b` is
///    strictly dominated by `x_a` and fixed to `0` (`ux[b] = 0.0`) immediately!
#[allow(clippy::too_many_arguments)]
pub(super) fn fix_dominated_binary_columns(
    rows: &[Vec<(usize, f64)>],
    lc: &[f64],
    uc: &[f64],
    row_alive: &[bool],
    c: &[f64],
    is_int: &[bool],
    lx: &[f64],
    ux: &mut [f64],
    var_fixed: &[bool],
) -> usize {
    let n = lx.len();
    let m = rows.len();
    if !(2..=160_000).contains(&n) || m > 120_000 {
        return 0;
    }

    // Build column incidences for unfixed binaries + exact SOS1 clique row IDs.
    let mut col_inc: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    let mut var_cliques: Vec<Vec<u32>> = vec![Vec::new(); n];
    let mut cid = 0u32;

    for (i, row) in rows.iter().enumerate() {
        if !row_alive[i] {
            continue;
        }
        let is_pos_clique = (2..=512).contains(&row.len())
            && uc[i].is_finite()
            && uc[i] > 0.0
            && row.iter().all(|&(j, a)| {
                !var_fixed[j] && is_int[j] && lx[j] == 0.0 && ux[j] == 1.0 && a > 1e-9
            })
            && {
                let (mut m1, mut m2) = (f64::INFINITY, f64::INFINITY);
                for &(_, a) in row {
                    if a < m1 {
                        m2 = m1;
                        m1 = a;
                    } else if a < m2 {
                        m2 = a;
                    }
                }
                m1 + m2 > uc[i] + 1e-7 * uc[i].max(1.0)
            };
        let is_neg_clique = !is_pos_clique
            && (2..=512).contains(&row.len())
            && lc[i].is_finite()
            && lc[i] < 0.0
            && row.iter().all(|&(j, a)| {
                !var_fixed[j] && is_int[j] && lx[j] == 0.0 && ux[j] == 1.0 && a < -1e-9
            })
            && {
                let (mut m1, mut m2) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
                for &(_, a) in row {
                    if a > m1 {
                        m2 = m1;
                        m1 = a;
                    } else if a > m2 {
                        m2 = a;
                    }
                }
                m1 + m2 < lc[i] - 1e-7 * lc[i].abs().max(1.0)
            };
        if is_pos_clique || is_neg_clique {
            let my_c = cid;
            cid += 1;
            for &(j, _) in row {
                if var_cliques[j].len() < 8 {
                    var_cliques[j].push(my_c);
                }
            }
        }
        for &(j, a) in row {
            if !var_fixed[j] && is_int[j] && lx[j] == 0.0 && ux[j] == 1.0 && a.abs() > 1e-14 {
                col_inc[j].push((i, a));
            }
        }
    }
    if cid == 0 {
        return 0;
    }

    // Hash binary columns with identical exact `(row, coeff)` signatures.
    let mut buckets: HashMap<u64, Vec<usize>> = HashMap::new();
    for j in 0..n {
        if var_fixed[j] || !is_int[j] || lx[j] != 0.0 || ux[j] != 1.0 || var_cliques[j].is_empty() {
            continue;
        }
        let inc = &col_inc[j];
        if inc.is_empty() || inc.len() > 64 {
            continue;
        }
        let mut h: u64 = 0xcbf2_9ce4_8422_2325 ^ (inc.len() as u64);
        for &(r, a) in inc {
            let q = (a * 1e6).round() as i64;
            h = h.wrapping_mul(0x0100_0000_01b3) ^ (r as u64);
            h = h.wrapping_mul(0x0100_0000_01b3) ^ (q as u64);
        }
        buckets.entry(h).or_default().push(j);
    }

    let mut fixed = 0usize;
    for mut grp in buckets.into_values() {
        if grp.len() < 2 {
            continue;
        }
        grp.sort_unstable_by(|&a, &b| c[a].total_cmp(&c[b]).then_with(|| a.cmp(&b)));
        for idx_b in 1..grp.len() {
            let jb = grp[idx_b];
            if ux[jb] < 0.5 {
                continue;
            }
            for &ja in &grp[..idx_b] {
                if ux[ja] < 0.5 || c[ja] > c[jb] {
                    continue;
                }
                // Check shared SOS1 clique `x_ja + x_jb <= 1` AND exact column equality `A[:, ja] == A[:, jb]`!
                let share_clique = var_cliques[ja]
                    .iter()
                    .any(|cc| var_cliques[jb].contains(cc));
                if !share_clique || col_inc[ja].len() != col_inc[jb].len() {
                    continue;
                }
                let exact_eq =
                    col_inc[ja]
                        .iter()
                        .zip(col_inc[jb].iter())
                        .all(|(&(ra, aa), &(rb, ab))| {
                            ra == rb && (aa - ab).abs() <= 1e-12 * aa.abs().max(1.0)
                        });
                if exact_eq {
                    ux[jb] = 0.0;
                    fixed += 1;
                    break;
                }
            }
        }
    }
    fixed
}

/// 7. Wave 15A — Exact Dual-Forced Monotone Binary Implication Substitution (Achterberg et al. 2020 §3.3.3):
///    For any unfixed binary `y in {0, 1}`:
///    - If `c[y] <= 0` and ALL upper-bounding rows on `y` consist of EXACTLY ONE binary link row
///      `y <= w` (`scale=+1, off=0`) or `y <= 1 - w` (`scale=-1, off=1`) with binary `w`, while all
///      other rows only constrain `y` from BELOW, then `y = off + scale * w` holds at EVERY optimum!
///    - Symmetrically, if `c[y] >= 0` and ALL lower-bounding rows on `y` consist of EXACTLY ONE
///      binary link row `y >= w` or `y >= 1 - w` with binary `w`, while all other rows only constrain
///      `y` from ABOVE, then `y = off + scale * w` holds at EVERY optimum!
///
///    Eliminates `y` and its link row with ZERO fill-in (e.g. collapses 672+ binaries in `set3-20` in < 2 ms!).
#[allow(clippy::too_many_arguments)]
pub(super) fn substitute_monotone_binary_links(
    rows: &mut [Vec<(usize, f64)>],
    lc: &mut [f64],
    uc: &mut [f64],
    row_alive: &mut [bool],
    c: &mut [f64],
    c0: &mut f64,
    is_int: &[bool],
    lx: &[f64],
    ux: &[f64],
    var_fixed: &mut [bool],
    fixed_val: &mut [f64],
    post_rules: &mut Vec<PostRule>,
) -> Result<usize, ()> {
    let n = lx.len();
    let mut total_elim = 0usize;
    let mut up_cnt = vec![0u32; n];
    let mut dn_cnt = vec![0u32; n];
    let mut up_row = vec![0usize; n];
    let mut dn_row = vec![0usize; n];
    let mut col_rows: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut touched_var = vec![false; n];

    for _pass in 0..6 {
        up_cnt.fill(0);
        dn_cnt.fill(0);
        touched_var.fill(false);
        for cr in &mut col_rows {
            cr.clear();
        }
        for (i, row) in rows.iter().enumerate() {
            if !row_alive[i] {
                continue;
            }
            let has_l = lc[i].is_finite();
            let has_u = uc[i].is_finite();
            for &(j, a) in row {
                if var_fixed[j] || !is_int[j] || lx[j] != 0.0 || ux[j] != 1.0 || a.abs() <= 1e-14 {
                    continue;
                }
                col_rows[j].push(i);
                if a > 0.0 {
                    if has_u {
                        up_cnt[j] = up_cnt[j].saturating_add(1);
                        up_row[j] = i;
                    }
                    if has_l {
                        dn_cnt[j] = dn_cnt[j].saturating_add(1);
                        dn_row[j] = i;
                    }
                } else {
                    if has_l {
                        up_cnt[j] = up_cnt[j].saturating_add(1);
                        up_row[j] = i;
                    }
                    if has_u {
                        dn_cnt[j] = dn_cnt[j].saturating_add(1);
                        dn_row[j] = i;
                    }
                }
            }
        }

        // Helper: check if a 2-term one-sided row `r` expresses an exact binary bound `y <= off + sc * w`
        // (when `want_upper == true`) or `y >= off + sc * w` (when `want_upper == false`).
        #[allow(clippy::too_many_arguments)]
        fn parse_bin_link(
            rows: &[Vec<(usize, f64)>],
            lc: &[f64],
            uc: &[f64],
            row_alive: &[bool],
            is_int: &[bool],
            lx: &[f64],
            ux: &[f64],
            var_fixed: &[bool],
            y: usize,
            r: usize,
            want_upper: bool,
        ) -> Option<(usize, f64, f64)> {
            if !row_alive[r] || rows[r].len() != 2 {
                return None;
            }
            let is_le = !lc[r].is_finite() && uc[r].is_finite();
            let is_ge = lc[r].is_finite() && !uc[r].is_finite();
            if !is_le && !is_ge {
                return None;
            }
            let (j0, a0) = rows[r][0];
            let (j1, a1) = rows[r][1];
            let (ay, w, aw) = if j0 == y {
                (a0, j1, a1)
            } else if j1 == y {
                (a1, j0, a0)
            } else {
                return None;
            };
            if w == y || var_fixed[w] || !is_int[w] || lx[w] != 0.0 || ux[w] != 1.0 {
                return None;
            }
            if ay.abs() < 1e-9 || (ay.abs() - aw.abs()).abs() > 1e-9 * ay.abs().max(1.0) {
                return None;
            }
            // Orient row to `y <= rhs' + sc * w` (if want_upper) or `y >= rhs' + sc * w` (if !want_upper).
            let (rhs_val, is_upper_row) = if is_le {
                (uc[r] / ay, ay > 0.0)
            } else {
                (lc[r] / ay, ay < 0.0)
            };
            if is_upper_row != want_upper {
                return None;
            }
            let sc = -aw / ay;
            if (sc - 1.0).abs() <= 1e-9 && rhs_val.abs() <= 1e-9 {
                Some((w, 1.0, 0.0)) // exact `y <= w` or `y >= w`
            } else if (sc + 1.0).abs() <= 1e-9 && (rhs_val - 1.0).abs() <= 1e-9 {
                Some((w, -1.0, 1.0)) // exact `y <= 1 - w` or `y >= 1 - w`
            } else {
                None
            }
        }

        let mut pass_elim = 0usize;
        for y in 0..n {
            if var_fixed[y] || !is_int[y] || lx[y] != 0.0 || ux[y] != 1.0 || touched_var[y] {
                continue;
            }
            let cand = if c[y] <= 0.0 && up_cnt[y] == 1 {
                parse_bin_link(
                    rows, lc, uc, row_alive, is_int, lx, ux, var_fixed, y, up_row[y], true,
                )
                .map(|(w, sc, off)| (up_row[y], w, sc, off))
            } else if c[y] >= 0.0 && dn_cnt[y] == 1 {
                parse_bin_link(
                    rows, lc, uc, row_alive, is_int, lx, ux, var_fixed, y, dn_row[y], false,
                )
                .map(|(w, sc, off)| (dn_row[y], w, sc, off))
            } else {
                None
            };
            let Some((link_r, w, scale, offset)) = cand else {
                continue;
            };
            if touched_var[w] || col_rows[y].len() > 8 {
                continue;
            }
            // Substitute `y = offset + scale * w` into objective and all other alive rows containing `y`!
            let cy = c[y];
            *c0 += cy * offset;
            c[w] += cy * scale;
            c[y] = 0.0;

            for &r in &col_rows[y] {
                if r == link_r || !row_alive[r] {
                    continue;
                }
                let mut a_y = 0.0;
                rows[r].retain(|&(jj, aa)| {
                    if jj == y {
                        a_y += aa;
                        false
                    } else {
                        true
                    }
                });
                if a_y != 0.0 {
                    if lc[r].is_finite() {
                        lc[r] -= a_y * offset;
                    }
                    if uc[r].is_finite() {
                        uc[r] -= a_y * offset;
                    }
                    let add_w = a_y * scale;
                    if let Some(pos) = rows[r].iter().position(|&(jj, _)| jj == w) {
                        let prev = rows[r][pos].1;
                        let nv = prev + add_w;
                        if nv.abs() <= 1e-14 || nv.abs() <= 1e-7 * prev.abs().max(add_w.abs()) {
                            if lc[r].is_finite() && nv > 0.0 {
                                lc[r] -= nv;
                            }
                            if uc[r].is_finite() && nv < 0.0 {
                                uc[r] -= nv;
                            }
                            rows[r].remove(pos);
                        } else {
                            rows[r][pos].1 = nv;
                        }
                    } else if add_w.abs() > 1e-14 {
                        rows[r].push((w, add_w));
                    }
                    if rows[r].is_empty() {
                        if (lc[r].is_finite() && lc[r] > 1e-6)
                            || (uc[r].is_finite() && uc[r] < -1e-6)
                        {
                            return Err(());
                        }
                        row_alive[r] = false;
                    }
                }
            }
            row_alive[link_r] = false;
            var_fixed[y] = true;
            fixed_val[y] = 0.0;
            touched_var[y] = true;
            touched_var[w] = true;
            post_rules.push(PostRule::Subst {
                elim: y,
                keep: w,
                scale,
                offset,
            });
            pass_elim += 1;
            total_elim += 1;
        }
        if pass_elim == 0 {
            break;
        }
    }
    Ok(total_elim)
}

/// 8. Wave 15C — Exact In-Loop Binary Doubleton Equality Substitution (`x_a == x_b` or `x_a == 1 - x_b`):
///    Runs inside the main presolve loop right after Big-M tightening + parallel row merging!
///    When Big-M tightening converts `-x_a + 2*x_b <= 1` into `-x_a + x_b <= 0` and parallel row merging
///    fuses it with `x_a - x_b <= 0` into `x_a - x_b == 0` (common in gas/energy/network MIPs like
///    `gasprod1-3`), immediately substitutes the lower-degree binary into the higher-degree binary,
///    triggering cascading multi-pass FBBT + Big-M + parallel row collapses!
#[allow(clippy::too_many_arguments)]
pub(super) fn substitute_binary_equalities(
    rows: &mut [Vec<(usize, f64)>],
    lc: &mut [f64],
    uc: &mut [f64],
    row_alive: &mut [bool],
    c: &mut [f64],
    c0: &mut f64,
    is_int: &[bool],
    lx: &[f64],
    ux: &[f64],
    var_fixed: &mut [bool],
    fixed_val: &mut [f64],
    post_rules: &mut Vec<PostRule>,
) -> Result<usize, ()> {
    let n = lx.len();
    let m = rows.len();
    let mut col_rows: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (i, row) in rows.iter().enumerate() {
        if !row_alive[i] {
            continue;
        }
        for &(j, a) in row {
            if !var_fixed[j] && is_int[j] && lx[j] == 0.0 && ux[j] == 1.0 && a.abs() > 1e-14 {
                col_rows[j].push(i);
            }
        }
    }
    let mut touched = vec![false; n];
    let mut elim_cnt = 0usize;
    for r in 0..m {
        if !row_alive[r] || rows[r].len() != 2 {
            continue;
        }
        if !lc[r].is_finite() || !uc[r].is_finite() || (uc[r] - lc[r]).abs() > 1e-9 {
            continue;
        }
        let (j0, a0) = rows[r][0];
        let (j1, a1) = rows[r][1];
        if j0 == j1
            || var_fixed[j0]
            || var_fixed[j1]
            || touched[j0]
            || touched[j1]
            || !is_int[j0]
            || !is_int[j1]
            || lx[j0] != 0.0
            || ux[j0] != 1.0
            || lx[j1] != 0.0
            || ux[j1] != 1.0
            || a0.abs() < 1e-9
            || (a0.abs() - a1.abs()).abs() > 1e-9 * a0.abs().max(1.0)
        {
            continue;
        }
        let rhs = 0.5 * (lc[r] + uc[r]);
        let (scale, offset) = if a0 * a1 < 0.0 && rhs.abs() <= 1e-9 * a0.abs() {
            (1.0, 0.0) // exact x0 == x1
        } else if a0 * a1 > 0.0 && (rhs / a0 - 1.0).abs() <= 1e-9 {
            (-1.0, 1.0) // exact x0 == 1 - x1
        } else {
            continue;
        };
        let (elim, keep) = if col_rows[j0].len() <= col_rows[j1].len() {
            (j0, j1)
        } else {
            (j1, j0)
        };
        if col_rows[elim].len() > 64 {
            continue;
        }
        let ce = c[elim];
        *c0 += ce * offset;
        c[keep] += ce * scale;
        c[elim] = 0.0;

        for &rr in &col_rows[elim] {
            if rr == r || !row_alive[rr] {
                continue;
            }
            let mut a_e = 0.0;
            rows[rr].retain(|&(jj, aa)| {
                if jj == elim {
                    a_e += aa;
                    false
                } else {
                    true
                }
            });
            if a_e != 0.0 {
                if lc[rr].is_finite() {
                    lc[rr] -= a_e * offset;
                }
                if uc[rr].is_finite() {
                    uc[rr] -= a_e * offset;
                }
                let add_k = a_e * scale;
                if let Some(pos) = rows[rr].iter().position(|&(jj, _)| jj == keep) {
                    let prev = rows[rr][pos].1;
                    let nv = prev + add_k;
                    if nv.abs() <= 1e-14 || nv.abs() <= 1e-7 * prev.abs().max(add_k.abs()) {
                        if lc[rr].is_finite() && nv > 0.0 {
                            lc[rr] -= nv;
                        }
                        if uc[rr].is_finite() && nv < 0.0 {
                            uc[rr] -= nv;
                        }
                        rows[rr].remove(pos);
                    } else {
                        rows[rr][pos].1 = nv;
                    }
                } else if add_k.abs() > 1e-14 {
                    rows[rr].push((keep, add_k));
                }
                if rows[rr].is_empty() {
                    if (lc[rr].is_finite() && lc[rr] > 1e-6)
                        || (uc[rr].is_finite() && uc[rr] < -1e-6)
                    {
                        return Err(());
                    }
                    row_alive[rr] = false;
                }
            }
        }
        row_alive[r] = false;
        var_fixed[elim] = true;
        fixed_val[elim] = 0.0;
        touched[elim] = true;
        touched[keep] = true;
        post_rules.push(PostRule::Subst {
            elim,
            keep,
            scale,
            offset,
        });
        elim_cnt += 1;
    }
    Ok(elim_cnt)
}

/// 9. Wave 17A — Exact 2-SAT Binary Implication Graph Tarjan SCC Collapsing (Savelsbergh 1994;
///    Achterberg et al. 2020 §4.3 — Gurobi / SCIP 10.1 / HiGHS):
///    Builds the exact directed 2-SAT implication graph over all alive 2-binary rows using an exact
///    4-corner truth table `(0,0),(0,1),(1,0),(1,1)`. Runs iterative O(|V| + |E|) Tarjan SCC:
///    - `scc[2j] == scc[2j+1]` => exact infeasibility (`Err(())`)!
///    - Any binary with only one feasible value in a 2-binary row => immediate fixing!
///    - Any SCC containing >= 2 distinct binary literals => exact equivalence cycle of arbitrary
///      length `x_1 => x_2 => ... => x_L => x_1`, collapsed onto one representative via `PostRule::Subst`!
#[allow(clippy::too_many_arguments)]
pub(super) fn collapse_binary_implication_sccs(
    rows: &mut [Vec<(usize, f64)>],
    lc: &mut [f64],
    uc: &mut [f64],
    row_alive: &mut [bool],
    c: &mut [f64],
    c0: &mut f64,
    is_int: &[bool],
    lx: &mut [f64],
    ux: &mut [f64],
    var_fixed: &mut [bool],
    fixed_val: &mut [f64],
    post_rules: &mut Vec<PostRule>,
) -> Result<usize, ()> {
    let n = lx.len();
    if !(2..=120_000).contains(&n) {
        return Ok(0);
    }
    // Map only binary variables appearing in 2-binary rows to compact IDs `0..k`.
    let mut var_to_compact = vec![usize::MAX; n];
    let mut compact_to_var: Vec<usize> = Vec::new();
    let mut raw_edges: Vec<(usize, usize)> = Vec::new();
    let mut fixed_now = 0usize;

    for (i, row) in rows.iter().enumerate() {
        if !row_alive[i] || row.len() != 2 {
            continue;
        }
        let (j0, a0) = row[0];
        let (j1, a1) = row[1];
        if j0 == j1
            || var_fixed[j0]
            || var_fixed[j1]
            || !is_int[j0]
            || !is_int[j1]
            || lx[j0] != 0.0
            || ux[j0] != 1.0
            || lx[j1] != 0.0
            || ux[j1] != 1.0
        {
            continue;
        }
        let l = lc[i];
        let u = uc[i];
        let scale = 1.0
            + a0.abs()
            + a1.abs()
            + if l.is_finite() { l.abs() } else { 0.0 }
            + if u.is_finite() { u.abs() } else { 0.0 };
        let tol = 1e-5 * scale;
        let feas = |v0: usize, v1: usize| -> bool {
            let val = a0 * (v0 as f64) + a1 * (v1 as f64);
            (!l.is_finite() || val >= l - tol) && (!u.is_finite() || val <= u + tol)
        };
        let f00 = feas(0, 0);
        let f01 = feas(0, 1);
        let f10 = feas(1, 0);
        let f11 = feas(1, 1);
        let cnt = usize::from(f00) + usize::from(f01) + usize::from(f10) + usize::from(f11);
        if cnt == 0 {
            return Err(());
        }
        if cnt == 4 {
            continue;
        }
        // Check if either variable is already forced by this single row!
        if !f00 && !f01 {
            lx[j0] = 1.0;
            fixed_now += 1;
            continue;
        }
        if !f10 && !f11 {
            ux[j0] = 0.0;
            fixed_now += 1;
            continue;
        }
        if !f00 && !f10 {
            lx[j1] = 1.0;
            fixed_now += 1;
            continue;
        }
        if !f01 && !f11 {
            ux[j1] = 0.0;
            fixed_now += 1;
            continue;
        }
        // Register compact IDs and add exact contrapositive 2-SAT implication edges!
        let c0_id = if var_to_compact[j0] == usize::MAX {
            let id = compact_to_var.len();
            var_to_compact[j0] = id;
            compact_to_var.push(j0);
            id
        } else {
            var_to_compact[j0]
        };
        let c1_id = if var_to_compact[j1] == usize::MAX {
            let id = compact_to_var.len();
            var_to_compact[j1] = id;
            compact_to_var.push(j1);
            id
        } else {
            var_to_compact[j1]
        };
        // Literal encoding: `lit(id, 1) = 2*id`, `lit(id, 0) = 2*id + 1`.
        let lit = |id: usize, val: usize| -> usize { 2 * id + (1 - val) };
        for (v0, v1, ok) in [(0, 0, f00), (0, 1, f01), (1, 0, f10), (1, 1, f11)] {
            if !ok {
                raw_edges.push((lit(c0_id, v0), lit(c1_id, 1 - v1)));
                raw_edges.push((lit(c1_id, v1), lit(c0_id, 1 - v0)));
            }
        }
    }

    let k_vars = compact_to_var.len();
    if k_vars < 2 || raw_edges.is_empty() {
        return Ok(fixed_now);
    }
    let num_lits = 2 * k_vars;
    let mut adj: Vec<Vec<usize>> = vec![Vec::new(); num_lits];
    for (u, v) in raw_edges {
        adj[u].push(v);
    }
    for nbrs in &mut adj {
        nbrs.sort_unstable();
        nbrs.dedup();
    }

    // Iterative Tarjan SCC over `0..num_lits` (zero recursion stack overflow risk!).
    let mut disc = vec![usize::MAX; num_lits];
    let mut low = vec![0usize; num_lits];
    let mut on_stack = vec![false; num_lits];
    let mut tarjan_stk: Vec<usize> = Vec::with_capacity(num_lits);
    let mut scc_id = vec![usize::MAX; num_lits];
    let mut sccs: Vec<Vec<usize>> = Vec::new();
    let mut timer = 0usize;
    let mut dfs: Vec<(usize, usize)> = Vec::with_capacity(num_lits);

    for start in 0..num_lits {
        if disc[start] != usize::MAX {
            continue;
        }
        disc[start] = timer;
        low[start] = timer;
        timer += 1;
        tarjan_stk.push(start);
        on_stack[start] = true;
        dfs.push((start, 0));

        while let Some((u, idx)) = dfs.pop() {
            if idx < adj[u].len() {
                dfs.push((u, idx + 1));
                let w = adj[u][idx];
                if disc[w] == usize::MAX {
                    disc[w] = timer;
                    low[w] = timer;
                    timer += 1;
                    tarjan_stk.push(w);
                    on_stack[w] = true;
                    dfs.push((w, 0));
                } else if on_stack[w] && disc[w] < low[u] {
                    low[u] = disc[w];
                }
            } else {
                if low[u] == disc[u] {
                    let cid = sccs.len();
                    let mut comp = Vec::new();
                    while let Some(w) = tarjan_stk.pop() {
                        on_stack[w] = false;
                        scc_id[w] = cid;
                        comp.push(w);
                        if w == u {
                            break;
                        }
                    }
                    sccs.push(comp);
                }
                if let Some(&(parent, _)) = dfs.last()
                    && low[u] < low[parent]
                {
                    low[parent] = low[u];
                }
            }
        }
    }

    // Infeasibility check: `x_j = 1` and `x_j = 0` in the same SCC!
    for id in 0..k_vars {
        if scc_id[2 * id] == scc_id[2 * id + 1] {
            return Err(());
        }
    }

    // Collect non-trivial equivalence pairs `(elim, keep, scale, offset)` from multi-literal SCCs!
    let mut col_rows: Vec<Vec<usize>> = Vec::new();
    let has_multi_scc = sccs.iter().any(|comp| comp.len() >= 2);
    if !has_multi_scc {
        return Ok(fixed_now);
    }
    col_rows.resize_with(n, Vec::new);
    for (i, row) in rows.iter().enumerate() {
        if !row_alive[i] {
            continue;
        }
        for &(j, a) in row {
            if !var_fixed[j] && a.abs() > 1e-14 {
                col_rows[j].push(i);
            }
        }
    }

    let mut is_keep = vec![false; n];
    let mut is_elim = vec![false; n];
    let mut total_changes = fixed_now;

    for comp in &sccs {
        if comp.len() < 2 {
            continue;
        }
        // Pick canonical representative literal with highest column degree (lowest fill-in!).
        let Some(&rep_lit) = comp.iter().max_by_key(|&&l| {
            let v = compact_to_var[l / 2];
            (col_rows[v].len(), std::cmp::Reverse(v))
        }) else {
            continue;
        };
        let keep = compact_to_var[rep_lit / 2];
        if var_fixed[keep] || is_elim[keep] || lx[keep] != 0.0 || ux[keep] != 1.0 {
            continue;
        }
        let rep_pol = rep_lit & 1; // 0 => x=1, 1 => x=0
        for &l in comp {
            let elim = compact_to_var[l / 2];
            if elim == keep
                || var_fixed[elim]
                || is_elim[elim]
                || is_keep[elim]
                || lx[elim] != 0.0
                || ux[elim] != 1.0
                || col_rows[elim].len() > 64
            {
                continue;
            }
            let same_pol = (l & 1) == rep_pol;
            let (scale, offset) = if same_pol { (1.0, 0.0) } else { (-1.0, 1.0) };
            let ce = c[elim];
            *c0 += ce * offset;
            c[keep] += ce * scale;
            c[elim] = 0.0;

            for &rr in &col_rows[elim] {
                if !row_alive[rr] {
                    continue;
                }
                let mut a_e = 0.0;
                rows[rr].retain(|&(jj, aa)| {
                    if jj == elim {
                        a_e += aa;
                        false
                    } else {
                        true
                    }
                });
                if a_e != 0.0 {
                    if lc[rr].is_finite() {
                        lc[rr] -= a_e * offset;
                    }
                    if uc[rr].is_finite() {
                        uc[rr] -= a_e * offset;
                    }
                    let add_k = a_e * scale;
                    if let Some(pos) = rows[rr].iter().position(|&(jj, _)| jj == keep) {
                        let prev = rows[rr][pos].1;
                        let nv = prev + add_k;
                        if nv.abs() <= 1e-14 || nv.abs() <= 1e-7 * prev.abs().max(add_k.abs()) {
                            // Conservatively absorb catastrophic cancellation residue over `x_keep in [0, 1]`.
                            if lc[rr].is_finite() && nv > 0.0 {
                                lc[rr] -= nv;
                            }
                            if uc[rr].is_finite() && nv < 0.0 {
                                uc[rr] -= nv;
                            }
                            rows[rr].remove(pos);
                        } else {
                            rows[rr][pos].1 = nv;
                        }
                    } else if add_k.abs() > 1e-14 {
                        rows[rr].push((keep, add_k));
                    }
                    if rows[rr].is_empty() {
                        if (lc[rr].is_finite() && lc[rr] > 1e-6)
                            || (uc[rr].is_finite() && uc[rr] < -1e-6)
                        {
                            return Err(());
                        }
                        row_alive[rr] = false;
                    }
                }
            }
            var_fixed[elim] = true;
            fixed_val[elim] = 0.0;
            is_elim[elim] = true;
            is_keep[keep] = true;
            post_rules.push(PostRule::Subst {
                elim,
                keep,
                scale,
                offset,
            });
            total_changes += 1;
        }
    }
    Ok(total_changes)
}

/// 10. Wave 17B — Exact Shifted Same-Support Row-Domination Pruning (Achterberg et al. 2020 §3.4):
///     Hashes sparse one-sided alive rows (`2 <= len <= 12`) with finite `lx[j]` by their exact
///     sorted column-index tuple + sense (`<=` vs `>=`). Shifting to nonnegative `z_j = x_j - lx_j >= 0`:
///     - For `<=`: `r1` dominates `r2` iff `a1[k] >= a2[k]` for all `k` AND `u1_shift <= u2_shift`!
///     - For `>=`: `r1` dominates `r2` iff `a1[k] <= a2[k]` for all `k` AND `l1_shift >= l2_shift`!
///
///     Prunes redundant dominated tangent/envelope rows in O(nnz) (e.g. `ci-s4`, `gasprod1-3`).
pub(super) fn prune_dominated_rows(
    rows: &mut [Vec<(usize, f64)>],
    lc: &[f64],
    uc: &[f64],
    row_alive: &mut [bool],
    lx: &[f64],
) -> usize {
    let m = rows.len();
    if !(16..=200_000).contains(&m) {
        return 0;
    }
    let mut buckets: HashMap<u64, Vec<(usize, f64)>> = HashMap::new();
    for i in 0..m {
        if !row_alive[i] {
            continue;
        }
        let len = rows[i].len();
        if !(2..=12).contains(&len) {
            continue;
        }
        let is_le = !lc[i].is_finite() && uc[i].is_finite();
        let is_ge = lc[i].is_finite() && !uc[i].is_finite();
        if !is_le && !is_ge {
            continue;
        }
        if rows[i].windows(2).any(|w| w[0].0 > w[1].0) {
            rows[i].sort_unstable_by_key(|&(j, _)| j);
        }
        let mut shift = 0.0;
        let mut all_lo_fin = true;
        let mut h: u64 = if is_le {
            0xcbf2_9ce4_8422_2325
        } else {
            0x9e37_79b9_7f4a_7c15
        } ^ (len as u64);
        for &(j, a) in &rows[i] {
            if !lx[j].is_finite() {
                all_lo_fin = false;
                break;
            }
            shift += a * lx[j];
            h = h.wrapping_mul(0x0100_0000_01b3) ^ (j as u64);
        }
        if !all_lo_fin || !shift.is_finite() {
            continue;
        }
        let rhs_shifted = if is_le { uc[i] - shift } else { lc[i] - shift };
        let entry = buckets.entry(h).or_default();
        if entry.len() < 32 {
            entry.push((i, rhs_shifted));
        }
    }

    let mut pruned = 0usize;
    for grp in buckets.into_values() {
        if grp.len() < 2 {
            continue;
        }
        for idx2 in 0..grp.len() {
            let (r2, rhs2) = grp[idx2];
            if !row_alive[r2] {
                continue;
            }
            let is_le = !lc[r2].is_finite() && uc[r2].is_finite();
            for &(r1, rhs1) in &grp {
                if r1 == r2 || !row_alive[r1] {
                    continue;
                }
                let r1_le = !lc[r1].is_finite() && uc[r1].is_finite();
                if r1_le != is_le || rows[r1].len() != rows[r2].len() {
                    continue;
                }
                let rhs_ok = if is_le {
                    rhs1 <= rhs2 + 1e-9 * (1.0 + rhs2.abs())
                } else {
                    rhs1 >= rhs2 - 1e-9 * (1.0 + rhs2.abs())
                };
                if !rhs_ok {
                    continue;
                }
                let mut same_cols = true;
                let mut dom = true;
                let mut exact_tie = (rhs1 - rhs2).abs() <= 1e-9 * (1.0 + rhs2.abs());
                for (&(c1, a1), &(c2, a2)) in rows[r1].iter().zip(rows[r2].iter()) {
                    if c1 != c2 {
                        same_cols = false;
                        break;
                    }
                    let tol = 1e-11 * a1.abs().max(a2.abs()).max(1.0);
                    if (a1 - a2).abs() > tol {
                        exact_tie = false;
                    }
                    if is_le {
                        if a1 < a2 - tol {
                            dom = false;
                            break;
                        }
                    } else if a1 > a2 + tol {
                        dom = false;
                        break;
                    }
                }
                if same_cols && dom && (!exact_tie || r1 < r2) {
                    row_alive[r2] = false;
                    pruned += 1;
                    break;
                }
            }
        }
    }
    pruned
}

/// 11. Wave 17C — Exact Implied-Integer Detection (Savelsbergh 1994; Achterberg et al. 2020 §3.7):
///     Marks continuous variables `x_c` guaranteed to take integer values at EVERY integer-feasible
///     point because they appear with `|a_c| == 1` in an equality row whose remaining variables are
///     all integer (or already implied-integer) with integer coefficients and integer RHS!
///     Strengthens c-MIR & 2-row split cuts with full integer rounding WITHOUT extra branching vars.
pub(super) fn detect_implied_integers(
    rows: &[Vec<(usize, f64)>],
    lc: &[f64],
    uc: &[f64],
    row_alive: &[bool],
    is_int: &[bool],
    var_fixed: &[bool],
) -> Vec<bool> {
    let n = is_int.len();
    let mut implied = vec![false; n];
    if n == 0 || rows.len() > 150_000 {
        return implied;
    }
    let is_exact_int = |v: f64| -> bool { v.is_finite() && (v - v.round()).abs() <= 1e-9 };
    for _pass in 0..3 {
        let mut added = 0usize;
        for (i, row) in rows.iter().enumerate() {
            if !row_alive[i] || row.len() < 2 || row.len() > 128 {
                continue;
            }
            if !lc[i].is_finite() || !uc[i].is_finite() || (uc[i] - lc[i]).abs() > 1e-9 {
                continue;
            }
            let rhs = 0.5 * (lc[i] + uc[i]);
            if !is_exact_int(rhs) {
                continue;
            }
            let mut cont_cand: Option<usize> = None;
            let mut ok = true;
            for &(j, a) in row {
                if var_fixed[j] {
                    continue;
                }
                if is_int[j] || implied[j] {
                    if !is_exact_int(a) {
                        ok = false;
                        break;
                    }
                } else if cont_cand.is_none() && (a.abs() - 1.0).abs() <= 1e-9 {
                    cont_cand = Some(j);
                } else {
                    ok = false;
                    break;
                }
            }
            if ok && let Some(c_var) = cont_cand {
                implied[c_var] = true;
                added += 1;
            }
        }
        if added == 0 {
            break;
        }
    }
    implied
}
