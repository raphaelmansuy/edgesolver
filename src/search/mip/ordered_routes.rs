//! Aggregate interchangeable arc copies only after checking the assignment,
//! flow and strict order implications that make connectivity cuts valid.
use super::{LinearProgram, LinearRow, MipResult, Status};
use crate::time::Instant;
use std::collections::BTreeMap;

mod cover;
mod windows;
pub(super) struct Routes {
    windows: Option<windows::Windows>,
    arcs: Vec<(usize, usize)>,
    master: LinearProgram,
    outside: usize,
}
impl Routes {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        if lp.num_cons > 20000
            || lp.num_vars > 20000
            || lp.lx.iter().chain(&lp.c).any(|&v| v < 0. || !v.is_finite())
        {
            return None;
        }
        let row = |i: usize| lp.row_ptr[i]..lp.row_ptr[i + 1];
        let binary = |j: usize| lp.is_int[j] && lp.ux[j] == 1.;
        // Each disjoint assignment row requires one incoming arc.
        let mut group = vec![None; lp.num_vars];
        let mut count = 0;
        for i in 0..lp.num_cons {
            if lp.lc[i] == 1.
                && lp.uc[i] == 1.
                && !row(i).is_empty()
                && row(i).all(|k| lp.row_val[k] == 1. && binary(lp.col_idx[k]))
            {
                for k in row(i) {
                    group[lp.col_idx[k]]
                        .replace(count)
                        .is_none()
                        .then_some(())?;
                }
                count += 1;
            }
        }
        if !(2..=64).contains(&count) {
            return None;
        }
        // Match a layer's incoming and outgoing binary arcs via its
        // conservation row. Unmatched endpoints can be treated as outside.
        let mut layers = vec![count; lp.num_cons];
        let mut ends = vec![[None; 2]; lp.num_vars];
        let mut order = vec![None; lp.num_vars];
        for (i, layer) in layers.iter_mut().enumerate() {
            if lp.lc[i] == 0.
                && lp.uc[i] == 0.
                && row(i).all(|k| lp.row_val[k].abs() == 1. && binary(lp.col_idx[k]))
            {
                let mut incoming = row(i)
                    .filter(|&k| lp.row_val[k] < 0.)
                    .map(|k| group[lp.col_idx[k]]);
                let Some(Some(g)) = incoming.next() else {
                    continue;
                };
                if !incoming.all(|a| a == Some(g)) {
                    return None;
                }
                *layer = g;
                for k in row(i) {
                    let slot = usize::from(lp.row_val[k] < 0.);
                    if ends[lp.col_idx[k]][slot].replace(i).is_some() {
                        return None;
                    }
                }
            }
            // -M x - p_u + p_v >= b with b > -M implies p_v > p_u
            // when x=1. Strictness, not the size of M, rules out cycles.
            if row(i).len() == 3 && lp.lc[i].is_finite() {
                let mut gate = None;
                let mut u = None;
                let mut v = None;
                for k in row(i) {
                    let j = lp.col_idx[k];
                    let a = lp.row_val[k];
                    if a == -1. {
                        u = Some(j);
                    } else if a == 1. {
                        v = Some(j);
                    } else if a < -1. && lp.lc[i] > a && binary(j) {
                        gate = Some(j);
                    }
                }
                if let (Some(j), Some(a), Some(b)) = (gate, u, v) {
                    order[j] = Some([a, b]);
                }
            }
        }
        let mut potential = vec![None; lp.num_cons];
        let mut prices = BTreeMap::new();
        let mut internal = false;
        for (j, &[src, dst]) in ends.iter().enumerate() {
            if group[j].is_some() && dst.is_none() {
                return None;
            }
            if src.is_none() && dst.is_none() {
                continue;
            }
            if let (Some(a), Some(b)) = (src, dst) {
                internal = true;
                for (layer, p) in [a, b].into_iter().zip(order[j]?) {
                    if potential[layer].replace(p).is_some_and(|old| old != p) {
                        return None;
                    }
                }
            }
            let key = (
                src.map_or(count, |i| layers[i]),
                dst.map_or(count, |i| layers[i]),
            );
            let c = prices.entry(key).or_insert(lp.c[j]);
            *c = c.min(lp.c[j]);
        }
        if !internal || prices.len() > 3000 {
            return None;
        }
        let (arcs, c): (Vec<_>, Vec<_>) = prices.into_iter().unzip();
        let mut coo = vec![];
        for (j, &(a, b)) in arcs.iter().enumerate() {
            if a < count {
                coo.push((a, j, 1.));
            }
            if b < count {
                coo.push((count + b, j, 1.));
            }
        }
        let n = arcs.len();
        let m = 2 * count;
        let master = LinearProgram::from_triplets(
            n,
            m,
            lp.c0,
            c,
            vec![0.; n],
            vec![1.; n],
            vec![1.; m],
            vec![1.; m],
            vec![false; n],
            vec![],
            coo,
        );
        Some(Self {
            windows: windows::Windows::detect(lp, &ends, &layers, count),
            arcs,
            master,
            outside: count,
        })
    }

    // A selected internal cycle would have to continue on the same
    // layer at each vertex, strictly increasing its potential on return.
    // Every nonempty customer subset therefore has an outgoing arc.
    fn separate(&self, x: &[f64]) -> Vec<LinearRow> {
        let n = self.outside + 1;
        let mut weights = vec![vec![0.; n]; n];
        for (&(a, b), &v) in self.arcs.iter().zip(x) {
            weights[a][b] = v;
        }
        let mut cuts = vec![];
        for source in 0..self.outside {
            let mut residual = weights.clone();
            let mut need = 1.;
            while need > 1e-7 {
                let mut pred = vec![n; n];
                pred[source] = source;
                let mut todo = std::collections::VecDeque::from([source]);
                while let Some(a) = todo.pop_front() {
                    for (b, p) in pred.iter_mut().enumerate() {
                        if *p == n && residual[a][b] > 1e-9 {
                            *p = a;
                            todo.push_back(b);
                        }
                    }
                }
                if pred[self.outside] == n {
                    let terms = self
                        .arcs
                        .iter()
                        .enumerate()
                        .filter(|&(_, &(a, b))| pred[a] != n && pred[b] == n)
                        .map(|(j, _)| (j, 1.))
                        .collect();
                    cuts.push((terms, 1., f64::INFINITY));
                    break;
                }
                let mut v = self.outside;
                let mut amount: f64 = need;
                while v != source {
                    amount = amount.min(residual[pred[v]][v]);
                    v = pred[v];
                }
                v = self.outside;
                while v != source {
                    residual[pred[v]][v] -= amount;
                    residual[v][pred[v]] += amount;
                    v = pred[v];
                }
                need -= amount;
            }
        }
        cuts
    }

    pub(super) fn price(&self, lp: &LinearProgram, deadline: Option<Instant>) -> Option<MipResult> {
        let windows = self.windows.as_ref()?;
        let mut r = MipResult::unknown(lp.num_vars);
        let end = deadline.map(|d| {
            let now = Instant::now();
            now + (d.saturating_duration_since(now) / 4).min(std::time::Duration::from_millis(420))
        });
        windows.improve(lp, &mut r, end);
        Some(r)
    }

    pub(super) fn improve(&self, result: &mut MipResult, end: Option<Instant>) {
        if matches!(result.status, Status::Feasible | Status::Unknown) {
            super::cut_pool::optimize((32, 40), self.master.clone(), result, end, |x| {
                self.separate(x)
            });
        }
    }
}
