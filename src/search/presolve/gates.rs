//! Integer demand ceilings for large binary relief coefficients.
//! On an oriented row M*y + r >= b, y=1 only needs M >= b-min(r).
//! Compute the minimum without subtracting large nearly equal numbers.
use super::LinearProgram;

fn exact(v: f64) -> Option<i128> {
    (v.fract() == 0. && v.abs() <= (1u64 << 50) as f64).then_some(v as i128)
}

// On a row with a positive coefficient of x, decreasing x is safe down
// to ceil((rhs - min(other terms))/a). On all other oriented rows it
// only helps. Repeating this operation preserves at least one optimum.
fn ceiling(lp: &LinearProgram, j: usize, work: &mut usize) -> Option<f64> {
    if !lp.is_int[j] || !lp.c[j].is_finite() || lp.c[j] < 0. || lp.lx[j] < 0. {
        return None;
    }
    let mut cap = exact(lp.lx[j])?;
    for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
        let i = lp.row_idx[k];
        let a = lp.col_val[k];
        let rhs = if a > 0. { lp.lc[i] } else { -lp.uc[i] };
        if rhs == f64::NEG_INFINITY {
            continue;
        }
        let mut need = exact(rhs)?;
        let divisor = exact(a.abs())?;
        if divisor == 0 {
            return None;
        }
        let range = lp.row_ptr[i]..lp.row_ptr[i + 1];
        *work = work.checked_sub(range.len())?;
        for p in range {
            let other = lp.col_idx[p];
            if other == j {
                continue;
            }
            let b = exact(a.signum() * lp.row_val[p])?;
            let endpoint = if b > 0 { lp.lx[other] } else { lp.ux[other] };
            need = need.checked_sub(b * exact(endpoint)?)?;
        }
        if need > 0 {
            cap = cap.max(1 + (need - 1) / divisor);
        }
    }
    (cap <= 1 << 50).then_some(cap as f64)
}

pub(super) fn shrink(lp: &LinearProgram, rows: &mut [Vec<(usize, f64)>], ux: &mut [f64]) -> usize {
    const LARGE: f64 = 1e6;
    let mut work = 2_000_000usize;
    let mut changed = 0;
    for (i, row) in rows.iter_mut().enumerate() {
        let (sign, rhs) = if lp.uc[i] == f64::INFINITY {
            (1., lp.lc[i])
        } else if lp.lc[i] == f64::NEG_INFINITY {
            (-1., -lp.uc[i])
        } else {
            continue;
        };
        if !row.iter().any(|&(_, a)| sign * a >= LARGE) {
            continue;
        }
        let Some(mut need) = exact(rhs) else { continue };
        let relief = |j: usize, a: f64| {
            sign * a >= LARGE && lp.is_int[j] && lp.lx[j] == 0. && lp.ux[j] == 1.
        };
        if !row.iter().any(|&(j, a)| relief(j, a)) {
            continue;
        }
        let mut valid = true;
        for &(j, a) in row.iter() {
            if relief(j, a) {
                continue;
            }
            let Some(b) = exact(sign * a) else {
                valid = false;
                break;
            };
            if b < 0
                && ux[j] >= LARGE
                && let Some(cap) = ceiling(lp, j, &mut work)
            {
                ux[j] = ux[j].min(cap);
            }
            let Some(v) = exact(if b >= 0 { lp.lx[j] } else { ux[j] }) else {
                valid = false;
                break;
            };
            let Some(next) = need.checked_sub(b * v) else {
                valid = false;
                break;
            };
            need = next;
        }
        if valid && (1..=1 << 50).contains(&need) {
            for (j, a) in row.iter_mut() {
                if relief(*j, *a) && sign * *a > need as f64 {
                    *a = sign * need as f64;
                    changed += 1;
                }
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    // d*x >= demand + 2*z, x <= M*(y1+y2). Integer x is purchased.
    fn instance(sign: f64, demand: i32, d: i32, cost: f64) -> LinearProgram {
        let (l, u) = if sign > 0. {
            (0., f64::INFINITY)
        } else {
            (f64::NEG_INFINITY, 0.)
        };
        LinearProgram::from_triplets(
            4,
            2,
            0.,
            vec![cost, 6., 11., -3.],
            vec![0.; 4],
            vec![f64::INFINITY, 1., 1., 1.],
            vec![demand as f64, l],
            vec![f64::INFINITY, u],
            vec![true; 4],
            vec![],
            vec![
                (0, 0, d as f64),
                (0, 3, -2.),
                (1, 0, -sign),
                (1, 1, sign * 1e20),
                (1, 2, sign * 1e20),
            ],
        )
    }

    fn matrix(p: &LinearProgram) -> Vec<Vec<(usize, f64)>> {
        (0..p.num_cons)
            .map(|i| {
                (p.row_ptr[i]..p.row_ptr[i + 1])
                    .map(|k| (p.col_idx[k], p.row_val[k]))
                    .collect()
            })
            .collect()
    }

    #[test]
    fn simultaneous_relief_preserves_optimum_for_both_row_senses() {
        for sign in [-1., 1.] {
            for demand in 0..=12 {
                for d in 1..=4 {
                    let p = instance(sign, demand, d, 2.);
                    let mut rows = matrix(&p);
                    let mut u = p.ux.clone();
                    assert_eq!(shrink(&p, &mut rows, &mut u), 2);
                    assert_eq!(u[0], f64::from((demand + 2 + d - 1) / d));
                    for (j, a) in rows[1].iter().copied() {
                        if j > 0 {
                            assert_eq!(a, sign * u[0]);
                        }
                    }
                    // For each feasible assignment the clamped purchase is
                    // feasible with the smaller M and cannot cost more.
                    for x in 0..=20 {
                        for y in 0..=2 {
                            for z in 0..=1 {
                                if d * x < demand + 2 * z || (x > 0 && y == 0) {
                                    continue;
                                }
                                let reduced = x.min(u[0] as i32);
                                assert!(
                                    d * reduced >= demand + 2 * z && reduced <= u[0] as i32 * y
                                );
                                assert!(reduced <= x);
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn never_truncate_a_profitable_or_unbounded_purchase() {
        for case in 0..4 {
            let mut p = instance(1., 3, 2, 1.);
            match case {
                0 => p.c[0] = -1.,
                1 => p.ux[3] = f64::INFINITY,
                2 => p.lc[0] = 0.25,
                _ => p.is_int[0] = false,
            }
            let mut u = p.ux.clone();
            let mut rows = matrix(&p);
            assert_eq!(shrink(&p, &mut rows, &mut u), 0);
            assert_eq!(u, p.ux);
            assert_eq!(rows, matrix(&p));
        }
    }
}
