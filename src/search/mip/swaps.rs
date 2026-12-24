//! Exchange assignments jointly when continuous totals couple packing rows.
use super::{LinearProgram, MipResult};
use crate::time::Instant;
pub(super) struct Totals {
    definitions: Vec<(usize, usize, f64)>,
    packing: Vec<usize>,
    sides: Vec<usize>,
}
fn activity(lp: &LinearProgram, i: usize, x: &[f64]) -> f64 {
    (lp.row_ptr[i]..lp.row_ptr[i + 1])
        .map(|k| lp.row_val[k] * x[lp.col_idx[k]])
        .sum()
}
struct Swap {
    add: usize,
    other: usize,
    drop: usize,
    cost: f64,
    delta: [f64; 4],
}
impl Totals {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        let n = lp.num_vars;
        let m = lp.is_int.iter().filter(|&&v| !v).count();
        if !(2..=16).contains(&m)
            || !(10 * m..=5000).contains(&n)
            || lp.num_cons > 5000
            || (0..n).any(|j| lp.is_int[j] && (lp.ux[j] > 1. || lp.lx[j] < 0.))
        {
            return None;
        }
        let mut definitions = vec![];
        let mut packing = vec![];
        let mut sides = vec![];
        for i in 0..lp.num_cons {
            let r = lp.row_ptr[i]..lp.row_ptr[i + 1];
            let mut totals = r.clone().filter(|&k| !lp.is_int[lp.col_idx[k]]);
            if let Some(k) = totals.next() {
                if totals.next().is_none()
                    && lp.lc[i] == 0.
                    && lp.uc[i] == 0.
                    && lp.row_val[k] != 0.
                    && lp.c[lp.col_idx[k]] == 0.
                {
                    definitions.push((i, lp.col_idx[k], lp.row_val[k]));
                } else if lp.uc[i].is_finite() {
                    sides.push(i);
                }
            } else if lp.uc[i] == 1. && r.clone().all(|k| lp.row_val[k] == 1.) {
                packing.push(i);
            }
        }
        if definitions.len() != m || sides.len() < 4 || packing.len() < m {
            return None;
        }
        Some(Self {
            definitions,
            packing,
            sides,
        })
    }

    fn fill(&self, lp: &LinearProgram, x: &mut [f64]) {
        for &(i, j, w) in &self.definitions {
            x[j] = 0.;
            x[j] = -activity(lp, i, x) / w;
        }
    }

    pub(super) fn improve(mut self, lp: &LinearProgram, r: &mut MipResult, end: Option<Instant>) {
        if !r.primal_obj.is_finite() {
            return;
        }
        for _ in 0..16 {
            if end.is_some_and(|d| Instant::now() >= d) {
                return;
            }
            let mut blocked = vec![None; lp.num_vars];
            for &i in &self.packing {
                let cols = &lp.col_idx[lp.row_ptr[i]..lp.row_ptr[i + 1]];
                if let Some(&j) = cols.iter().find(|&&j| r.x[j] > 0.5) {
                    for &k in cols {
                        blocked[k] = Some(if blocked[k].is_none_or(|v| v == j) {
                            j
                        } else {
                            usize::MAX
                        });
                    }
                }
            }
            self.sides.sort_by(|&i, &j| {
                (lp.uc[i] - activity(lp, i, &r.x)).total_cmp(&(lp.uc[j] - activity(lp, j, &r.x)))
            });
            let slack: [f64; 4] = std::array::from_fn(|t| {
                let i = self.sides[t];
                lp.uc[i] - activity(lp, i, &r.x) + 1e-8
            });
            let mut swaps = vec![];
            let mut x = r.x.clone();
            // A packed column can consume two independent slots. Consider
            // replacing it with either one or two mutually compatible items.
            let mut proposal = |add: usize, other: usize, drop: usize| {
                x[add] = 1.;
                x[other] = 1.;
                x[drop] = 0.;
                self.fill(lp, &mut x);
                let delta = std::array::from_fn(|t| {
                    let i = self.sides[t];
                    activity(lp, i, &x) - activity(lp, i, &r.x)
                });
                x[add] = 0.;
                x[other] = 0.;
                x[drop] = 1.;
                let cost = lp.c[add] + if add == other { 0. } else { lp.c[other] } - lp.c[drop];
                Swap {
                    add,
                    other,
                    drop,
                    cost,
                    delta,
                }
            };
            for (add, b) in blocked.into_iter().enumerate() {
                let Some(drop) = b else {
                    continue;
                };
                if lp.c[add] == 0.
                    || drop == usize::MAX
                    || r.x[add] > 0.5
                    || lp.ux[add] < 1.
                    || lp.lx[drop] > 0.
                {
                    continue;
                }
                swaps.push(proposal(add, add, drop));
                if swaps.len() > 300 {
                    return;
                }
            }
            let mut incident = vec![vec![]; lp.num_vars];
            for &i in &self.packing {
                for &j in &lp.col_idx[lp.row_ptr[i]..lp.row_ptr[i + 1]] {
                    incident[j].push(i);
                }
            }
            for i in 0..swaps.len() {
                let add = swaps[i].add;
                let drop = swaps[i].drop;
                for k in 0..i {
                    let other = swaps[k].add;
                    if swaps[k].drop != drop
                        || incident[add].iter().any(|a| incident[other].contains(a))
                    {
                        continue;
                    }
                    swaps.push(proposal(add, other, drop));
                    if swaps.len() > 768 {
                        return;
                    }
                }
            }
            let n = swaps.len();
            if n == 0 {
                return;
            }
            let mut a = vec![];
            for (j, s) in swaps.iter().enumerate() {
                for (i, &v) in s.delta.iter().enumerate() {
                    if v != 0. {
                        a.push((i, j, v));
                    }
                }
            }
            // Price moves in a four-row continuous relaxation. Ignored
            // conflicts and other rows are checked by offer on the original LP.
            let sub = LinearProgram::from_triplets(
                n,
                4,
                0.,
                swaps.iter().map(|s| s.cost).collect(),
                vec![0.; n],
                vec![1.; n],
                vec![f64::NEG_INFINITY; 4],
                slack.to_vec(),
                vec![false; n],
                vec![],
                a,
            );
            if let Some(priced) = super::solve_dual_simplex(&sub, None, None, None, 500, false, end)
            {
                r.lp_iters += priced.sol.iterations as u64;
                let y = priced.sol.y;
                swaps.sort_by_cached_key(|s| {
                    ((s.cost - s.delta.iter().zip(&y).map(|(d, p)| d * p).sum::<f64>()) * 100.)
                        .round() as i64
                });
            }
            swaps.truncate(112);
            swaps.sort_by(|a, b| a.cost.total_cmp(&b.cost));
            let obj = r.primal_obj;
            let mut search = Search {
                totals: &self,
                lp,
                start: r.x.clone(),
                obj,
                result: r,
                changes: vec![],
                end,
                fuel: 250000,
            };
            search.visit(&swaps, slack, 0., 4);
            if r.primal_obj >= obj - 1e-7 {
                break;
            }
        }
    }
}
struct Search<'a> {
    totals: &'a Totals,
    lp: &'a LinearProgram,
    start: Vec<f64>,
    obj: f64,
    result: &'a mut MipResult,
    changes: Vec<(usize, usize, usize)>,
    end: Option<Instant>,
    fuel: u64,
}
impl Search<'_> {
    fn visit(&mut self, swaps: &[Swap], slack: [f64; 4], cost: f64, depth: usize) {
        if self.fuel == 0 {
            return;
        }
        self.fuel -= 1;
        if self.fuel.is_multiple_of(4096) && self.end.is_some_and(|d| Instant::now() >= d) {
            self.fuel = 0;
            return;
        }
        for (i, v) in swaps.iter().enumerate() {
            let new_cost = cost + v.cost;
            if depth == 1 && self.obj + new_cost >= self.result.primal_obj - 1e-8 {
                break;
            }
            if self.obj + new_cost < self.result.primal_obj - 1e-8
                && (0..4).all(|k| v.delta[k] <= slack[k])
            {
                if self.changes.iter().any(|&(_, _, d)| d == v.drop) {
                    continue;
                }
                let mut x = self.start.clone();
                for &(a, b, d) in &self.changes {
                    x[b] = 1.;
                    x[a] = 1.;
                    x[d] = 0.;
                }
                x[v.add] = 1.;
                x[v.other] = 1.;
                x[v.drop] = 0.;
                self.totals.fill(self.lp, &mut x);
                self.result.offer(self.lp, x);
            }
            if depth > 1 && i > 0 && !self.changes.iter().any(|&(_, _, d)| d == v.drop) {
                self.changes.push((v.add, v.other, v.drop));
                self.visit(
                    &swaps[..i],
                    std::array::from_fn(|k| slack[k] - v.delta[k]),
                    new_cost,
                    depth - 1,
                );
                self.changes.pop();
                if self.fuel == 0 {
                    return;
                }
            }
        }
    }
}
