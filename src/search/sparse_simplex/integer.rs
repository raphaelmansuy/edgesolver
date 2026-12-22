//! Recover CG cuts on binary models even when Ruiz scaling changes the lattice.
//! The inverse basis only proposes weights. Validity comes from the unscaled
//! inequalities and exact signed division, independent of factorization error.
use super::{Equilibration, Instant, LinearProgram, LinearRow, SparseBasis};

const D: i128 = 1 << 18;

fn integer(x: f64) -> Option<i128> {
    (x.fract() == 0. && x.abs() < (1u64 << 45) as f64).then_some(x as i128)
}

fn aggregate(lp: &LinearProgram, x: &[f64], weights: &[i128], a: &mut [i128]) -> Option<LinearRow> {
    a.fill(0);
    let mut b = 0i128;
    for (i, &w) in weights.iter().enumerate() {
        if w == 0 {
            continue;
        }
        b += w * integer(if w > 0 { lp.uc[i] } else { lp.lc[i] })?;
        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
            a[lp.col_idx[k]] += w * integer(lp.row_val[k])?;
        }
    }
    // In complemented coordinates the variable and its complement are
    // both nonnegative integers. Floor before restoring original signs.
    let mut shift = 0;
    let mut terms = Vec::new();
    let mut activity = 0.;
    for (j, &v) in a.iter().enumerate() {
        if v == 0 {
            continue;
        }
        let c = if x[j] > 0.5 {
            b -= v;
            let t = -(-v).div_euclid(D);
            shift += t;
            t
        } else {
            v.div_euclid(D)
        };
        if c != 0 {
            if c.abs() >= 1 << 45 {
                return None;
            }
            terms.push((j, c as f64));
            activity += x[j] * c as f64;
        }
    }
    let rhs = b.div_euclid(D) + shift;
    (rhs.abs() < 1 << 45 && activity > rhs as f64 + 1e-6).then_some((
        terms,
        f64::NEG_INFINITY,
        rhs as f64,
    ))
}

pub(super) fn separate(
    lp: &LinearProgram,
    eq: &Equilibration,
    basis: &[usize],
    lu: &SparseBasis,
    x: &[f64],
    deadline: Option<Instant>,
) -> Vec<LinearRow> {
    let mut cuts = Vec::new();
    if (0..lp.num_vars).any(|j| !lp.is_int[j] || lp.lx[j] < 0. || lp.ux[j] > 1.) {
        return cuts;
    }
    let mut rows: Vec<_> = basis
        .iter()
        .enumerate()
        .filter(|&(_, &j)| j < x.len() && (0.001..0.999).contains(&x[j]))
        .collect();
    rows.sort_by(|(_, i), (_, j)| (x[**i] - 0.5).abs().total_cmp(&(x[**j] - 0.5).abs()));
    let m = lp.num_cons;
    let mut unit = vec![0.; m];
    let mut work = unit.clone();
    let mut rho = unit.clone();
    let mut weights = vec![0; m];
    let mut a = vec![0; lp.num_vars];
    for (r, &j) in rows.into_iter().take(96) {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        unit[r] = 1.;
        lu.btran(&unit, &mut work, &mut rho);
        unit[r] = 0.;
        for sign in [1., -1.] {
            for i in 0..m {
                let v = sign * rho[i] / (eq.row_scale[i] * eq.col_scale[j]);
                let mut w = ((v.fract() * D as f64).round() as i128).rem_euclid(D);
                if w != 0 && (!lp.uc[i].is_finite() || (w > D / 2 && lp.lc[i].is_finite())) {
                    w -= D;
                }
                weights[i] = w;
            }
            if let Some(cut) = aggregate(lp, x, &weights, &mut a) {
                cuts.push(cut);
            }
        }
    }
    cuts
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn signed_rows_and_complements_preserve_every_feasible_vertex() {
        let mut lp = LinearProgram::from_triplets(
            3,
            3,
            0.,
            vec![0.; 3],
            vec![0.; 3],
            vec![1.; 3],
            vec![f64::NEG_INFINITY, -1., f64::NEG_INFINITY],
            vec![1., f64::INFINITY, 1.],
            vec![true; 3],
            vec![],
            vec![
                (0, 0, 1.),
                (0, 1, 1.),
                (1, 1, -1.),
                (1, 2, -1.),
                (2, 0, 1.),
                (2, 2, 1.),
            ],
        );
        let mut a = [0; 3];
        let mut count = 0;
        for i in 0..=4 {
            for j in 0..=4 {
                for k in 0..=4 {
                    let weights = [i * D / 4, -j * D / 4, k * D / 4];
                    for mask in 0..8 {
                        let guide = std::array::from_fn::<_, 3, _>(|b| {
                            if mask & (1 << b) == 0 { 0.5 } else { 0.75 }
                        });
                        if let Some((terms, _, rhs)) = aggregate(&lp, &guide, &weights, &mut a) {
                            count += 1;
                            assert!(rhs >= 0. && terms.iter().all(|&(_, v)| v <= rhs));
                        }
                    }
                }
            }
        }
        assert!(count >= 8);
        let w = [D / 2, -D / 2, D / 2];
        assert!(aggregate(&lp, &[0.5; 3], &[D / 2; 3], &mut a).is_none());
        lp.row_val[0] = 0.5;
        assert!(aggregate(&lp, &[0.5; 3], &w, &mut a).is_none());
    }
}
