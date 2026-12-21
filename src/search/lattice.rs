//! Arithmetic of original integer rows and separable continuous recourse.
//! Recognition is exact. A near integer never counts as a multiple.
pub(super) mod homogeneous;
use super::{Status, lp::LinearProgram, mip::MipResult};

fn gcd(mut a: i64, mut b: i64) -> i64 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn integral(a: f64) -> bool {
    a.abs() <= 1e12 && a.fract() == 0.
}

/// In a one-sided row S + a*b <= u, with b binary and S an integer,
/// the two conditional right sides are floor(u) and floor(u-a).
/// Their difference is the exact tightened coefficient of b. Handle
/// the lower side by negating the row. Also round pure integer row
/// sides to the lattice of the common coefficient divisor.
pub(super) fn tighten_row(
    ints: &[bool],
    lx: &[f64],
    ux: &[f64],
    row: &mut [(usize, f64)],
    lo: &mut f64,
    hi: &mut f64,
) {
    let mut g = 0;
    let mut gate = None;
    for (k, &(j, a)) in row.iter().enumerate() {
        if !ints[j] {
            return;
        }
        if integral(a) {
            g = gcd(g, a.abs() as i64);
        } else if gate.is_none() && a.abs() <= 1e12 && lx[j] == 0. && ux[j] == 1. {
            gate = Some(k);
        } else {
            return;
        }
    }
    if g == 0 {
        return;
    }
    if let Some(k) = gate {
        // Restrict to integral RHS so floor(u-a) = u-ceil(a)
        // without a potentially inexact floating-point subtraction.
        let (sign, rhs) = if *lo == f64::NEG_INFINITY && integral(*hi) {
            (1., *hi as i64)
        } else if *hi == f64::INFINITY && integral(*lo) {
            (-1., (-*lo) as i64)
        } else {
            return;
        };
        let base = rhs.div_euclid(g) * g;
        let residual = (rhs - (sign * row[k].1).ceil() as i64).div_euclid(g) * g;
        row[k].1 = sign * (base - residual) as f64;
        if sign > 0. {
            *hi = base as f64;
        } else {
            *lo = -(base as f64);
        }
    } else {
        if lo.abs() <= 1e12 {
            *lo = -(((-lo.ceil() as i64).div_euclid(g) * g) as f64);
        }
        if hi.abs() <= 1e12 {
            *hi = ((hi.floor() as i64).div_euclid(g) * g) as f64;
        }
    }
}

/// After fixing integers, each remaining independent continuous variable
/// optimizes at a box endpoint or an incident row endpoint. With integer
/// input data their denominators divide the LCM of incident coefficients.
/// Apply only to the original problem, never a cut-modified subproblem.
fn denominator(lp: &LinearProgram) -> Option<i64> {
    if !integral(lp.c0) || !lp.c.iter().all(|&a| integral(a)) {
        return None;
    }
    if lp.c.iter().zip(&lp.is_int).all(|(&c, &i)| i || c == 0.) {
        return Some(1);
    }
    for j in 0..lp.num_vars {
        if !lp.is_int[j]
            && [lp.lx[j], lp.ux[j]]
                .iter()
                .any(|&v| !v.is_infinite() && !integral(v))
        {
            return None;
        }
    }
    let mut d = 1;
    for i in 0..lp.num_cons {
        if [lp.lc[i], lp.uc[i]]
            .iter()
            .any(|&v| !v.is_infinite() && !integral(v))
        {
            return None;
        }
        let mut has_continuous = false;
        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
            let a = lp.row_val[k];
            if !integral(a) {
                return None;
            }
            let j = lp.col_idx[k];
            if !lp.is_int[j] {
                if has_continuous {
                    return None;
                }
                has_continuous = true;
                let q = a.abs() as i64;
                if q == 0 {
                    return None;
                }
                d = (d / gcd(d, q)).checked_mul(q)?;
                if d > 1_000_000 {
                    return None;
                }
            }
        }
    }
    Some(d)
}

pub(super) fn tighten_optimum(lp: &LinearProgram, r: &mut MipResult) {
    if !lp.is_int.contains(&true)
        || !r.dual_bound.is_finite()
        || !matches!(r.status, Status::Feasible | Status::Optimal)
    {
        return;
    }
    let Some(d) = denominator(lp) else {
        return;
    };
    // Leave a guard for the tolerances of the numerical relaxation.
    let d = d as f64;
    let scaled = ((r.dual_bound - 1e-7).next_down() * d).next_down();
    if scaled.abs() > 4e15 {
        return;
    }
    let lb = (scaled.ceil() / d).next_down();
    if lb > r.dual_bound && lb <= r.primal_obj {
        r.dual_bound = lb;
        if r.violation <= 1e-7 && r.primal_obj - lb <= 1e-7 {
            r.status = Status::Optimal;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_gates_preserve_all_integer_assignments() {
        for a in [-5.25, -0.1, 0.5, 3.25] {
            for rhs in -7..=7 {
                for lower in [true, false] {
                    let (mut lo, mut hi) = if lower {
                        (rhs as f64, f64::INFINITY)
                    } else {
                        (f64::NEG_INFINITY, rhs as f64)
                    };
                    let mut row = [(0, a), (1, -4.), (2, 6.)];
                    tighten_row(
                        &[true; 3],
                        &[0., -3., -3.],
                        &[1., 3., 3.],
                        &mut row,
                        &mut lo,
                        &mut hi,
                    );
                    for b in 0..=1 {
                        for x in -3..=3 {
                            for y in -3..=3 {
                                let s = (6 * y - 4 * x) as f64;
                                let old = s + a * b as f64;
                                let new = s + row[0].1 * b as f64;
                                assert_eq!(
                                    if lower {
                                        old >= rhs as f64
                                    } else {
                                        old <= rhs as f64
                                    },
                                    lo <= new && new <= hi
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn coupled_or_nearly_integral_data_cannot_round_the_bound() {
        for a in [1., 1.00000000001] {
            let lp = LinearProgram::from_triplets(
                3,
                1,
                0.,
                vec![0., 1., 1.],
                vec![0.; 3],
                vec![1.; 3],
                vec![1.],
                vec![f64::INFINITY],
                vec![true, false, a != 1.],
                vec![],
                vec![(0, 1, a), (0, 2, 2.)],
            );
            assert_eq!(denominator(&lp), None);
        }
    }
}
