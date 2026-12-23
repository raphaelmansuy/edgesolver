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
