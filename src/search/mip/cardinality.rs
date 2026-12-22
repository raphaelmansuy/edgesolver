//! Tighten a common row variable by counting mutually exclusive binary choices.
//! For each inequality t <= b + sum(w*l), l is a literal x or 1-x and w>0.
//! With k true literals the best possible RHS is b plus the k largest weights.
//! Exceeding that prefix needs one more true occurrence. Pool the prefixes
//! across rows and bound the available occurrences by disjoint cliques.
use super::{Instant, LinearProgram, conflict_price};

pub(super) fn bound(
    lp: &LinearProgram,
    lo: &[f64],
    hi: &[f64],
    end: Option<Instant>,
) -> Option<f64> {
    // Bound both the number of graph builds and the exact prefix sums.
    if lp.row_val.len() > 250_000 || lp.num_vars > 32_768 {
        return None;
    }
    let pivots = (0..lp.num_vars).filter(|&j| {
        lp.c[j] != 0.
            && lp.col_ptr[j + 1] - lp.col_ptr[j] >= 2
            && !(lp.is_int[j] && lp.lx[j] >= 0. && lp.ux[j] <= 1.)
    });
    let mut candidates = [0; 4];
    let mut count = 0;
    for j in pivots {
        if count == candidates.len() {
            return None;
        }
        candidates[count] = j;
        count += 1;
    }
    let mut bounds = None;
    for &j in &candidates[..count] {
        if end.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        // t = sign * x_j, oriented toward improvement for minimization.
        let sign = -lp.c[j].signum();
        if let Some(bound) = upper(lp, j, sign, end) {
            let cap = bound as f64;
            if sign > 0. && cap >= lo[j] && cap < hi[j] {
                bounds.get_or_insert_with(|| (lo.to_vec(), hi.to_vec())).1[j] = cap;
            } else if sign < 0. && -cap <= hi[j] && -cap > lo[j] {
                bounds.get_or_insert_with(|| (lo.to_vec(), hi.to_vec())).0[j] = -cap;
            }
        }
    }
    bounds.map(|(l, u)| lp.safe_dual_bound(&vec![0.; lp.num_cons], &l, &u))
}

fn upper(lp: &LinearProgram, pivot: usize, sign: f64, end: Option<Instant>) -> Option<i64> {
    // Integer arithmetic on the actual stored model. At most 250k terms of
    // magnitude <= 2^30, so every prefix and its final f64 conversion are exact.
    let small = |v: f64| v.fract() == 0. && v.abs() <= (1u64 << 30) as f64;
    let mut thresholds = Vec::new();
    let mut weights = Vec::new();
    let mut cost = vec![0.; lp.num_vars];
    let mut limit = i64::MAX;
    let mut rows = 0;
    for k in lp.col_ptr[pivot]..lp.col_ptr[pivot + 1] {
        if (k & 127) == 0 && end.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        let i = lp.row_idx[k];
        let a = sign * lp.col_val[k];
        let rhs = if a > 0. { lp.uc[i] } else { -lp.lc[i] };
        let range = lp.row_ptr[i]..lp.row_ptr[i + 1];
        if a.abs() != 1.
            || !small(rhs)
            || range.len() < 2
            || !range.clone().all(|p| {
                let j = lp.col_idx[p];
                j == pivot
                    || (lp.is_int[j] && lp.lx[j] == 0. && lp.ux[j] == 1. && small(lp.row_val[p]))
            })
        {
            continue;
        }
        let mut base = rhs as i64;
        weights.clear();
        for p in range {
            let j = lp.col_idx[p];
            if j == pivot {
                continue;
            }
            let w = (-a * lp.row_val[p]) as i64;
            if w < 0 {
                base += w;
            }
            weights.push(w.abs());
            // cost < 0 means x=1 earns more occurrences than x=0.
            cost[j] -= w.signum() as f64;
        }
        weights.sort_unstable();
        for &w in weights.iter().rev() {
            thresholds.push(base);
            base += w;
        }
        limit = limit.min(base);
        rows += 1;
    }
    if rows < 2 || end.is_some_and(|d| Instant::now() >= d) {
        return None;
    }
    // Of p positive and q complemented occurrences, at least min(p,q)
    // are false. Within a clique only one preferred endpoint can occur.
    let excess = |j: usize| cost[j].abs() as usize;
    let mut supply = (thresholds.len() + (0..lp.num_vars).map(excess).sum::<usize>()) / 2;
    for group in conflict_price::cover(lp, &lp.lx, &lp.ux, &cost, end) {
        let mut largest = 0;
        for j in group {
            supply -= excess(j);
            largest = largest.max(excess(j));
        }
        supply += largest;
    }
    if supply < thresholds.len() {
        // At most supply prefixes can be strictly exceeded, including ties.
        limit = limit.min(*thresholds.select_nth_unstable(supply).1);
    }
    Some(limit)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Each binary mask has an explicitly known best t. Vary the signs of
    // the pivot, literals, objective, row sides and overlaps independently.
    #[test]
    fn signed_thresholds_are_valid_for_every_feasible_assignment() {
        let mut state = 47u32;
        let mut draw = |n: u32| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 8) % n
        };
        let mut checked = 0;
        for trial in 0..300 {
            let dir = if trial % 2 == 0 { 1. } else { -1. };
            let mut cols = vec![];
            let mut lc = vec![f64::NEG_INFINITY; 6];
            let mut uc = vec![f64::INFINITY; 6];
            for i in 0..6 {
                let side = if draw(2) == 0 { 1. } else { -1. };
                let b = if i < 4 {
                    cols.push((i, 0, side * dir));
                    for j in 1..=7 {
                        let c = draw(11) as f64 - 5.;
                        if c != 0. {
                            cols.push((i, j, side * c));
                        }
                    }
                    draw(7) as f64 - 3.
                } else {
                    // x+y+z <= 1 or (1-x)+(1-y)+(1-z) <= 1.
                    let sense = if draw(2) == 0 { 1. } else { -1. };
                    for j in 1..=3 {
                        cols.push((i, 3 * (i - 4) + j, side * sense));
                    }
                    if sense > 0. { 1. } else { -2. }
                };
                if side > 0. {
                    uc[i] = b;
                } else {
                    lc[i] = -b;
                }
            }
            let mut lo = vec![0.; 8];
            lo[0] = -64.;
            let mut hi = vec![1.; 8];
            hi[0] = 64.;
            let mut ints = vec![true; 8];
            ints[0] = trial % 3 == 0;
            let mut c = vec![0.; 8];
            c[0] = -2. * dir;
            c[7] = -1.;
            let lp = LinearProgram::from_triplets(8, 6, 3., c, lo, hi, lc, uc, ints, vec![], cols);
            let lb = bound(&lp, &lp.lx, &lp.ux, None).unwrap();
            for mask in 0..128u32 {
                let x = |j: usize| ((mask >> (j - 1)) & 1) as f64;
                let mut cap = 64_f64;
                for i in 0..6 {
                    let mut sum = 0.;
                    for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                        let j = lp.col_idx[k];
                        if j > 0 {
                            sum += lp.row_val[k] * x(j);
                        }
                    }
                    if i < 4 {
                        cap = cap.min((lp.uc[i] - sum).min(sum - lp.lc[i]));
                    } else if sum < lp.lc[i] || sum > lp.uc[i] {
                        cap = f64::NEG_INFINITY;
                    }
                }
                if cap.is_finite() {
                    assert!(lb <= 3. - 2. * cap - x(7));
                    checked += 1;
                }
            }
        }
        assert_eq!(checked, 300 * 4 * 4 * 2);
    }

    #[test]
    fn shared_choice_costs_one_slot_and_ties_are_counted_strictly() {
        // t <= 3x + 2y, t <= 3z + 2w, x+z <= 1, y+w <= 1.
        let mut lp = LinearProgram::from_triplets(
            5,
            4,
            0.,
            vec![-1., 0., 0., 0., 0.],
            vec![0.; 5],
            vec![5., 1., 1., 1., 1.],
            vec![f64::NEG_INFINITY; 4],
            vec![0., 0., 1., 1.],
            vec![false, true, true, true, true],
            vec![],
            vec![
                (0, 0, 1.),
                (0, 1, -3.),
                (0, 2, -2.),
                (1, 0, 1.),
                (1, 3, -3.),
                (1, 4, -2.),
                (2, 1, 1.),
                (2, 3, 1.),
                (3, 2, 1.),
                (3, 4, 1.),
            ],
        );
        let price = |p: &LinearProgram| bound(p, &p.lx, &p.ux, None);
        assert_eq!(price(&lp), Some(-3.));
        assert!(bound(&lp, &lp.lx, &lp.ux, Some(Instant::now())).is_none());
        lp.uc[2] = 2.;
        lp.uc[3] = 2.;
        assert_eq!(price(&lp), None);
        lp.uc[2] = 1.;
        lp.uc[3] = 1.;
        lp.uc[0] = 0.25;
        assert_eq!(price(&lp), None);
        lp.uc[0] = 0.;
        lp.is_int[1] = false;
        assert_eq!(price(&lp), None);
    }
}
