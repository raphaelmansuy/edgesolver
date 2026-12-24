//! Separate the convex hull of a small binary packing row. A covering
//! LP proposes a normal. Its support is independently recomputed over
//! all maximal patterns, with integer coefficients.
use super::{BasisState, LinearProgram, LinearRow, LpStatus, solve_dual_simplex};
use crate::time::Instant;

pub(super) struct Hull {
    columns: Vec<usize>,
    patterns: Vec<usize>,
    master: LinearProgram,
    basis: Option<BasisState>,
}

impl Hull {
    pub(super) fn detect(lp: &LinearProgram, end: Option<Instant>) -> Vec<Self> {
        let mut hulls = Vec::new();
        if lp.num_vars < 128 || lp.num_vars > 10000 || !lp.is_int.contains(&false) {
            return hulls;
        }
        let mut work = 0;
        for i in 0..lp.num_cons {
            let r = lp.row_ptr[i]..lp.row_ptr[i + 1];
            let m = r.len();
            if !(8..=18).contains(&m) || !(0.0..=1e8).contains(&lp.uc[i]) || lp.lc[i].is_finite() {
                continue;
            }
            let columns = &lp.col_idx[r.clone()];
            let w = &lp.row_val[r];
            if columns
                .iter()
                .any(|&j| !lp.is_int[j] || lp.lx[j] != 0. || lp.ux[j] != 1.)
                || w.iter().any(|&a| a <= 0. || a > lp.uc[i])
                || w.iter().all(|a| *a == w[0])
            {
                continue;
            }
            work += 1 << m;
            if work > 2500000 || hulls.len() >= 24 || end.is_some_and(|d| Instant::now() >= d) {
                break;
            }
            let mut sums = vec![0.; 1 << m];
            for mask in 1usize..1 << m {
                sums[mask] =
                    (sums[mask & (mask - 1)] + w[mask.trailing_zeros() as usize]).next_down();
            }
            let patterns: Vec<_> = (1usize..1 << m)
                .filter(|&mask| {
                    sums[mask] <= lp.uc[i]
                        && (0..m).all(|k| mask & (1 << k) != 0 || sums[mask | (1 << k)] > lp.uc[i])
                })
                .collect();
            let n = patterns.len();
            if !(2..=5000).contains(&n) {
                continue;
            }
            let mut terms = vec![];
            for (j, &mask) in patterns.iter().enumerate() {
                for k in 0..m {
                    if mask & (1 << k) != 0 {
                        terms.push((k, j, 1.));
                    }
                }
            }
            let master = LinearProgram::from_triplets(
                n,
                m,
                0.,
                vec![1.; n],
                vec![0.; n],
                vec![2.; n],
                vec![0.; m],
                vec![f64::INFINITY; m],
                vec![false; n],
                vec![],
                terms,
            );
            hulls.push(Self {
                columns: columns.to_vec(),
                patterns,
                master,
                basis: None,
            });
        }
        hulls
    }

    pub(super) fn separate(
        &mut self,
        x: &[f64],
        iters: &mut u64,
        end: Option<Instant>,
    ) -> Option<LinearRow> {
        for (l, &j) in self.master.lc.iter_mut().zip(&self.columns) {
            *l = x[j].clamp(0., 1.);
        }
        let sr = solve_dual_simplex(
            &self.master,
            None,
            None,
            self.basis.as_ref(),
            500,
            false,
            end,
        )?;
        *iters += sr.sol.iterations as u64;
        if sr.sol.status != LpStatus::Optimal {
            return None;
        }
        self.basis = sr.basis;
        let c: Vec<_> = sr
            .sol
            .y
            .iter()
            .map(|v| (v.clamp(0., 1.) * 65536.).round() as i64)
            .collect();
        let rhs = self
            .patterns
            .iter()
            .map(|&mask| {
                let mut t = mask;
                let mut sum = 0;
                while t != 0 {
                    sum += c[t.trailing_zeros() as usize];
                    t &= t - 1;
                }
                sum
            })
            .max()?;
        let terms: Vec<_> = self
            .columns
            .iter()
            .zip(c)
            .filter(|(_, v)| *v > 0)
            .map(|(&j, v)| (j, v as f64 / 65536.))
            .collect();
        let b = rhs as f64 / 65536.;
        (terms.iter().map(|&(j, v)| v * x[j]).sum::<f64>() > b + 1e-6).then_some((
            terms,
            f64::NEG_INFINITY,
            b,
        ))
    }
}
