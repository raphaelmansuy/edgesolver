//! Minimize a convex weighted row penalty along one column. The caller
//! evaluates the shortlisted moves with the original acceptance rules.
use super::{LinearProgram, push_candidate};

#[derive(Default)]
pub(super) struct Sweep {
    events: Vec<(f64, f64)>,
}

impl Sweep {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn candidates(
        &mut self,
        p: &LinearProgram,
        j: usize,
        x: f64,
        act: &[f64],
        weights: &[f64],
        objective_weight: f64,
        out: &mut Vec<f64>,
    ) {
        self.events.clear();
        let (mut left, mut right) = (p.lx[j], p.ux[j]);
        let mut slope = objective_weight * p.c[j];
        for k in p.col_ptr[j]..p.col_ptr[j + 1] {
            let i = p.row_idx[k];
            let a = p.col_val[k];
            if a == 0. {
                continue;
            }
            let (enter, exit) = if a > 0. {
                (p.lc[i], p.uc[i])
            } else {
                (p.uc[i], p.lc[i])
            };
            // The slope of w*dist(activity,[lc,uc]) increases by
            // w*|a| at each finite endpoint, twice for an equality.
            let jump = weights[i] * a.abs();
            if enter.is_finite() {
                let v = x + (enter - act[i]) / a;
                left = left.max(v);
                slope -= jump;
                self.events.push((v, jump));
            }
            if exit.is_finite() {
                let v = x + (exit - act[i]) / a;
                right = right.min(v);
                self.events.push((v, jump));
            }
        }
        let mut add = |v| push_candidate(out, v, p.lx[j], p.ux[j], p.is_int[j], x);
        // Include both ends of the feasible intersection for pure
        // objective moves and tabu aspiration. Also keep box endpoints.
        for v in [left, right, p.lx[j], p.ux[j]] {
            add(v);
        }
        self.events.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        for &(v, w) in &self.events {
            slope += w;
            if slope >= 0. {
                add(v);
                break;
            }
        }
        if p.is_int[j] {
            add(x - 1.);
            add(x + 1.);
        }
        out.sort_unstable_by(f64::total_cmp);
        out.dedup();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rng;
    #[test]
    fn dense_hinges_match_exhaustive_breakpoint_search() {
        let mut rng = Rng(477);
        for round in 0..128 {
            let mut lower = vec![];
            let mut upper = vec![];
            let mut weights = vec![];
            let mut terms = vec![];
            for i in 0..128 {
                let b = rng.index(25) as f64 - 12.;
                lower.push(if i % 4 == 0 { f64::NEG_INFINITY } else { b });
                upper.push(if i % 4 == 1 {
                    f64::INFINITY
                } else {
                    b + (i % 3) as f64
                });
                let a = (1 + rng.index(6)) as f64;
                terms.push((i, 0, if rng.index(2) == 0 { a } else { -a }));
                weights.push((1 + rng.index(10)) as f64);
            }
            let int = round % 2 == 0;
            let p = LinearProgram::from_triplets(
                1,
                128,
                0.,
                vec![rng.index(41) as f64 - 20.],
                vec![-10.],
                vec![11.],
                lower,
                upper,
                vec![int],
                vec![],
                terms,
            );
            let act: Vec<_> = p.row_val.iter().map(|a| 2. * a).collect();
            let mut shortlist = vec![2.];
            Sweep::default().candidates(&p, 0, 2., &act, &weights, 0.1, &mut shortlist);
            let mut all = vec![2., -10., 11.];
            for i in 0..128 {
                for b in [p.lc[i], p.uc[i]] {
                    push_candidate(&mut all, b / p.row_val[i], -10., 11., int, 2.);
                }
            }
            let value = |x: f64| {
                0.1 * p.c[0] * x
                    + (0..128)
                        .map(|i| {
                            weights[i] * super::super::row_viol(x * p.row_val[i], p.lc[i], p.uc[i])
                        })
                        .sum::<f64>()
            };
            let best = |v: Vec<f64>| v.into_iter().map(value).fold(f64::INFINITY, f64::min);
            assert!((best(all) - best(shortlist)).abs() < 1e-8);
        }
    }
}
