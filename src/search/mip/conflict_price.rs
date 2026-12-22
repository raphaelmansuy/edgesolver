//! Strengthen a box relaxation using disjoint cliques of preferred binary
//! endpoints. An edge is proved from a row, never inferred from an iterate.
use super::{Instant, LinearProgram};

/// For x in [0,1], r_lo*x is a lower estimator even if r straddles 0.
/// The cheaper endpoint saves |r_lo|. In each clique at most one such
/// saving is possible, so let the most valuable member take it. Restrict
/// only the *pricing box*. These are not valid variable fixings.
pub(super) fn cover(
    lp: &LinearProgram,
    lo: &[f64],
    hi: &[f64],
    cost: &[f64],
    end: Option<Instant>,
) -> Vec<Vec<usize>> {
    let expired = || end.is_some_and(|d| Instant::now() >= d);
    let mut vertices: Vec<_> = (0..lp.num_vars)
        .filter(|&j| {
            lp.is_int[j] && lo[j] == 0. && hi[j] == 1. && cost[j].is_finite() && cost[j] != 0.
        })
        .collect();
    if vertices.len() < 2 || expired() {
        return vec![];
    }
    // Cap the adjacency matrix at 8 MiB. Omitted vertices stay in the box.
    let priority = |&j: &usize, &k: &usize| cost[k].abs().total_cmp(&cost[j].abs()).then(j.cmp(&k));
    if vertices.len() > 8192 {
        vertices.select_nth_unstable_by(8192, priority);
        vertices.truncate(8192);
    }
    vertices.sort_unstable_by(priority);
    let n = vertices.len();
    let words = n.div_ceil(64);
    let mut id = vec![usize::MAX; lp.num_vars];
    for (v, &j) in vertices.iter().enumerate() {
        id[j] = v;
    }
    let mut adjacent = vec![0u64; n * words];
    let mut terms = Vec::new();
    let mut work = 0usize;
    let mut edges = false;
    'rows: for i in 0..lp.num_cons {
        if i % 256 == 0 && (work >= 2_000_000 || expired()) {
            break;
        }
        let row = lp.row_ptr[i]..lp.row_ptr[i + 1];
        if !(2..=64).contains(&row.len()) {
            continue;
        }
        for (sign, cap) in [(1., lp.uc[i]), (-1., -lp.lc[i])] {
            if !cap.is_finite() {
                continue;
            }
            terms.clear();
            let mut min = 0.0;
            for k in row.clone() {
                let j = lp.col_idx[k];
                let a = sign * lp.row_val[k];
                // Outward rounding includes every other term, even continuous slack.
                min = a
                    .mul_add(if a > 0. { lo[j] } else { hi[j] }, min)
                    .next_down();
                if id[j] != usize::MAX && (a > 0.) == (cost[j] < 0.) {
                    terms.push((id[j], a.abs()));
                }
            }
            if !min.is_finite() {
                continue;
            }
            work += terms.len() * terms.len();
            if work > 2_000_000 {
                break 'rows;
            }
            for (t, &(u, a)) in terms.iter().enumerate() {
                for &(v, b) in &terms[..t] {
                    if u != v && ((min + a).next_down() + b).next_down() > cap {
                        adjacent[u * words + v / 64] |= 1 << (v % 64);
                        adjacent[v * words + u / 64] |= 1 << (u % 64);
                        edges = true;
                    }
                }
            }
        }
    }
    if !edges {
        return vec![];
    }
    let mut available = vec![u64::MAX; words];
    let mut candidates = vec![0u64; words];
    let mut groups = vec![];
    for v in 0..n {
        if v % 128 == 0 && expired() {
            break;
        }
        if available[v / 64] >> (v % 64) & 1 == 0 {
            continue;
        }
        available[v / 64] &= !(1 << (v % 64));
        candidates.copy_from_slice(&available);
        let mut last = v;
        let mut group = Vec::new();
        loop {
            for (mask, &neighbours) in candidates.iter_mut().zip(&adjacent[last * words..]) {
                *mask &= neighbours;
            }
            let Some((w, &mask)) = candidates
                .iter()
                .enumerate()
                .skip(last / 64)
                .find(|&(_, m)| *m != 0)
            else {
                break;
            };
            last = 64 * w + mask.trailing_zeros() as usize;
            available[w] &= !(1 << (last % 64));
            if group.is_empty() {
                group.push(vertices[v]);
            }
            group.push(vertices[last]);
        }
        if !group.is_empty() {
            groups.push(group);
        }
    }
    groups
}

pub(super) fn bound(
    lp: &LinearProgram,
    lo: &[f64],
    hi: &[f64],
    y: &[f64],
    end: Option<Instant>,
) -> Option<f64> {
    if y.len() != lp.num_cons || end.is_some_and(|d| Instant::now() >= d) {
        return None;
    }
    let price: Vec<_> = (0..lp.num_vars)
        .map(|j| {
            if lp.is_int[j] {
                lp.reduced_interval(j, y).0
            } else {
                0.
            }
        })
        .collect();
    let groups = cover(lp, lo, hi, &price, end);
    if groups.is_empty() {
        return None;
    }
    let (mut l, mut u) = (lo.to_vec(), hi.to_vec());
    for group in groups {
        for &j in &group[1..] {
            if price[j] < 0. {
                u[j] = 0.;
            } else {
                l[j] = 1.;
            }
        }
    }
    let b = lp.safe_dual_bound_raw(y, &l, &u);
    b.is_finite().then_some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_clique_and_continuous_slack() {
        // At most one of x, 1-y, z. The maximum saving of 7 belongs to y.
        let mut lp = LinearProgram::from_triplets(
            4,
            3,
            0.,
            vec![-3., 7., -5., 0.],
            vec![0.; 4],
            vec![1., 1., 1., 0.],
            vec![0., f64::NEG_INFINITY, 0.],
            vec![f64::INFINITY, 1., f64::INFINITY],
            vec![true, true, true, false],
            vec![],
            vec![
                (0, 0, -1.),
                (0, 1, 1.),
                (1, 0, 1.),
                (1, 2, 1.),
                (1, 3, -1.),
                (2, 1, 1.),
                (2, 2, -1.),
            ],
        );
        let price = |p: &LinearProgram| bound(p, &p.lx, &p.ux, &[0.; 3], None).unwrap();
        assert_eq!(price(&lp), 0.);
        lp.ux[3] = 1.;
        assert!(price(&lp) <= -1.);
        lp.ux[3] = f64::INFINITY;
        assert!(price(&lp) <= -1.);
        assert!(bound(&lp, &lp.lx, &lp.ux, &[0.; 3], Some(Instant::now())).is_none());
    }

    #[test]
    fn arbitrary_row_prices_against_enumeration() {
        let mut state = 97_u64;
        let mut draw = || {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            (state >> 32) % 7
        };
        let mut checked = 0;
        for _ in 0..512 {
            let mut terms = vec![];
            let mut lower = vec![];
            let mut upper = vec![];
            let mut y = vec![];
            for i in 0..9 {
                let sign = if draw() < 3 { 1. } else { -1. };
                for _ in 0..3 {
                    terms.push((i, draw() as usize, sign * (draw() as f64 - 3.)));
                }
                let cap = (draw() % 3) as f64;
                lower.push(if sign < 0. { -cap } else { f64::NEG_INFINITY });
                upper.push(if sign > 0. { cap } else { f64::INFINITY });
                y.push(-sign * draw() as f64 / 16.);
            }
            let lp = LinearProgram::from_triplets(
                7,
                9,
                3.,
                (0..7).map(|_| draw() as f64 - 3.).collect(),
                vec![0.; 7],
                vec![1.; 7],
                lower,
                upper,
                vec![true; 7],
                vec![],
                terms,
            );
            let Some(b) = bound(&lp, &lp.lx, &lp.ux, &y, None) else {
                continue;
            };
            checked += 1;
            assert!(b >= lp.safe_dual_bound_raw(&y, &lp.lx, &lp.ux) - 1e-10);
            for mask in 0..128u32 {
                let x = |j: usize| ((mask >> j) & 1) as f64;
                if (0..9).all(|i| {
                    let a = (lp.row_ptr[i]..lp.row_ptr[i + 1])
                        .map(|k| x(lp.col_idx[k]) * lp.row_val[k])
                        .sum::<f64>();
                    lp.lc[i] <= a && a <= lp.uc[i]
                }) {
                    assert!(b <= lp.c0 + (0..7).map(|j| x(j) * lp.c[j]).sum::<f64>());
                }
            }
        }
        assert!(checked > 250);
    }
}
