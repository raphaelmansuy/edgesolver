//! Small homogeneous integer blocks. Eliminate over the integers, then use
//! divisibility and mutual exclusion to fix nonnegative variables at zero.
use super::{LinearProgram, gcd, integral};

/// Cross multiplication followed by exact content removal. Any overflow
/// abandons the entire reduction before any bounds have been changed.
fn reduce(matrix: &mut [Vec<i64>], n: usize) -> Option<()> {
    let mut rank = 0;
    for col in 0..n {
        let Some(p) = (rank..matrix.len()).find(|&i| matrix[i][col] != 0) else {
            continue;
        };
        matrix.swap(rank, p);
        let (before, tail) = matrix.split_at_mut(rank);
        let (pivot, rest) = tail.split_first_mut()?;
        let eliminate = |r: &mut Vec<i64>| -> Option<()> {
            let factor = r[col];
            if factor == 0 {
                return Some(());
            }
            let mut content = 0;
            for (x, &y) in r.iter_mut().zip(pivot.iter()) {
                *x = x
                    .checked_mul(pivot[col])?
                    .checked_sub(y.checked_mul(factor)?)?;
                content = gcd(content, x.checked_abs()?);
            }
            if content > 1 {
                for x in r {
                    *x /= content;
                }
            }
            Some(())
        };
        for row in before.iter_mut().chain(rest) {
            eliminate(row)?;
        }
        rank += 1;
    }
    Some(())
}

pub(in crate::search) fn fix_zeros(lp: &LinearProgram, rows: &[Vec<(usize, f64)>], ux: &mut [f64]) {
    let n = lp.num_vars;
    if n > 256 || rows.len() > 1024 || !lp.lc.iter().zip(&lp.uc).any(|(&l, &u)| l == 0. && u == 0.)
    {
        return;
    }
    let binary = |j: usize| lp.is_int[j] && lp.lx[j] == 0. && lp.ux[j] == 1.;
    // x > 0 implies its gate is one. A binary variable is its own gate.
    let mut gate: Vec<_> = (0..n).map(|j| binary(j).then_some(j)).collect();
    let mut incompatible = vec![[0u64; 4]; n];
    let mut matrix = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if row.is_empty() {
            continue;
        }
        if lp.uc[i] == 1. && row.iter().all(|&(j, v)| binary(j) && v == 1.) {
            let mut mask = [0u64; 4];
            for &(j, _) in row {
                mask[j / 64] |= 1 << (j % 64);
            }
            for &(j, _) in row {
                for (word, bits) in incompatible[j].iter_mut().zip(mask) {
                    *word |= bits;
                }
                incompatible[j][j / 64] &= !(1 << (j % 64));
            }
        }
        if lp.uc[i] != 0. {
            continue;
        }
        if let &[(a, x), (b, y)] = row.as_slice() {
            for (j, v, k, w) in [(a, x, b, y), (b, y, a, x)] {
                if v >= 1. && w <= -1. && binary(k) {
                    gate[j] = Some(k);
                }
            }
        }
        if lp.lc[i] == 0.
            && row.iter().all(|&(j, v)| {
                lp.is_int[j] && lp.lx[j] == 0. && integral(ux[j]) && ux[j] >= 0. && integral(v)
            })
        {
            if matrix.len() >= 96 {
                return;
            }
            let mut r = vec![0; n];
            for &(j, v) in row {
                r[j] = v as i64;
            }
            matrix.push(r);
        }
    }
    if matrix.is_empty() || reduce(&mut matrix, n).is_none() {
        return;
    }
    // For a D + sum b_i x_i = 0, gcd(b_i)/gcd(a,b_i...) divides D.
    // Here D is a signed sum of the variables with coefficient magnitude a.
    // If |D| cannot reach a nonzero multiple, it vanishes. Opposite signs
    // cannot cancel when each cross-pair has mutually exclusive gates.
    for _ in 0..2 {
        for row in &matrix {
            let terms: Vec<_> = row
                .iter()
                .enumerate()
                .filter(|&(j, &v)| v != 0 && ux[j] != 0.)
                .map(|(j, &v)| (j, v))
                .collect();
            if terms.len() > 16 {
                continue;
            }
            for &(first, v) in &terms {
                let a = v.abs();
                let mut g = 0;
                let mut size = [0i64; 2];
                for &(j, w) in &terms {
                    if w.abs() == a {
                        size[usize::from(w > 0)] += ux[j] as i64;
                    } else {
                        g = gcd(g, w.abs());
                    }
                }
                if g != 0 && size[0].max(size[1]) >= g / gcd(a, g) {
                    continue;
                }
                let forced = terms.iter().all(|&(j, w)| {
                    w != -v
                        || matches!((gate[first], gate[j]), (Some(b), Some(c))
                        if incompatible[b][c / 64] >> (c % 64) & 1 != 0)
                });
                if forced {
                    ux[first] = 0.;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Compare all fixes with every feasible assignment to small signed blocks.
    #[test]
    fn divisibility_respects_cancellation_and_exact_domain_endpoints() {
        let mut fixed = 0;
        for a in 1..=7 {
            for b in 1..=7 {
                for exclusive in [false, true] {
                    let mut rows = vec![
                        vec![
                            (0, a as f64),
                            (1, -(a as f64)),
                            (2, b as f64),
                            (3, -(b as f64)),
                        ],
                        vec![(0, 1.), (4, -3.)],
                        vec![(1, 1.), (5, -3.)],
                    ];
                    if exclusive {
                        rows.push(vec![(4, 1.), (5, 1.)]);
                    }
                    let mut hi = vec![0.; rows.len()];
                    if exclusive {
                        hi[3] = 1.;
                    }
                    let mut lo = vec![f64::NEG_INFINITY; rows.len()];
                    lo[0] = 0.;
                    let terms = rows
                        .iter()
                        .enumerate()
                        .flat_map(|(i, r)| r.iter().map(move |&(j, v)| (i, j, v)))
                        .collect();
                    let lp = LinearProgram::from_triplets(
                        6,
                        rows.len(),
                        0.,
                        vec![0.; 6],
                        vec![0.; 6],
                        vec![3., 3., 3., 3., 1., 1.],
                        lo,
                        hi,
                        vec![true; 6],
                        vec![],
                        terms,
                    );
                    let mut upper = lp.ux.clone();
                    fix_zeros(&lp, &rows, &mut upper);
                    for x in 0..4 {
                        for y in 0..4 {
                            for z in 0..4 {
                                for w in 0..4 {
                                    if a * (x - y) + b * (z - w) == 0 && (!exclusive || x * y == 0)
                                    {
                                        for (j, v) in [x, y, z, w].into_iter().enumerate() {
                                            assert!(v as f64 <= upper[j]);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    if exclusive && b == 7 && a == 1 {
                        assert_eq!(&upper[..4], &[0., 0., 3., 3.]);
                        fixed += 1;
                    }
                }
            }
        }
        assert!(fixed > 0);
    }

    #[test]
    fn elimination_declines_overflow_and_reveals_implicit_equalities() {
        let mut large = vec![vec![1_000_000_000_000, 1], vec![1, 1_000_000_000_000]];
        assert!(reduce(&mut large, 2).is_none());
        let mut rows = vec![vec![1, 1, -1], vec![2, -1, -2]];
        reduce(&mut rows, 3).unwrap();
        assert_eq!(rows[0][0], -rows[0][2]);
        assert_eq!(rows[0][1], 0);
        assert_eq!(rows[1][2], 0);
    }
}
