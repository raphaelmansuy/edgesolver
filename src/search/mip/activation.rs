//! Price disjoint binary activation groups against shared resource rows.
//! The fractional cover in each group guides multiplier selection. Only
//! an outward-rounded dual evaluation on the implied LP can raise a bound.
use super::{LinearProgram, MipResult, Status};
use std::time::Instant;

struct Group {
    gate: usize,
    load: usize,
    minimum: f64,
    items: Vec<(usize, f64)>,
    first_link: usize,
}

pub(super) struct Pricing {
    groups: Vec<Group>,
    resources: Vec<usize>,
}

impl Pricing {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        let n = lp.num_vars;
        if n > 20000
            || lp.num_cons > 5000
            || lp.row_val.len() > 100000
            || !(0..n).all(|j| lp.lx[j] == 0. && lp.ux[j] == 1.)
        {
            return None;
        }
        let mut groups = Vec::new();
        let mut assigned = vec![false; n];
        let mut used = vec![false; lp.num_cons];
        let mut links = lp.num_cons;
        for i in 0..lp.num_cons {
            let cols = lp.row_ptr[i]..lp.row_ptr[i + 1];
            if lp.lc[i] != 0.
                || !(3..=256).contains(&cols.len())
                || cols.clone().any(|k| assigned[lp.col_idx[k]])
            {
                continue;
            }
            let mut neg = cols.clone().filter(|&k| lp.row_val[k] < 0.);
            let Some(g) = neg.next() else {
                continue;
            };
            if neg.next().is_some() {
                continue;
            }
            let gate = lp.col_idx[g];
            if !lp.is_int[gate] {
                continue;
            }
            // If y=0 the nonnegative sum in the upper row must vanish.
            // Hence x_j <= y, even with different positive weights.
            let vars = &lp.col_idx[cols.clone()];
            let Some(upper) = (lp.col_ptr[gate]..lp.col_ptr[gate + 1])
                .map(|k| lp.row_idx[k])
                .find(|&r| {
                    let idx = lp.row_ptr[r]..lp.row_ptr[r + 1];
                    lp.uc[r] == 0.
                        && &lp.col_idx[idx.clone()] == vars
                        && idx.into_iter().all(|k| {
                            if lp.col_idx[k] == gate {
                                lp.row_val[k] < 0.
                            } else {
                                lp.row_val[k] > 0.
                            }
                        })
                })
            else {
                continue;
            };
            let items: Vec<_> = cols
                .filter(|&k| k != g)
                .map(|k| (lp.col_idx[k], lp.row_val[k]))
                .collect();
            if items.iter().any(|&(_, w)| w <= 0.) {
                continue;
            }
            groups.push(Group {
                gate,
                load: i,
                minimum: -lp.row_val[g],
                first_link: links,
                items,
            });
            links += vars.len() - 1;
            used[i] = true;
            used[upper] = true;
            for &j in vars {
                assigned[j] = true;
            }
        }
        if groups.is_empty() {
            return None;
        }
        let resources: Vec<_> = (0..lp.num_cons)
            .filter(|&i| !used[i] && lp.uc[i].is_finite())
            .collect();
        if resources.is_empty() {
            return None;
        }
        Some(Self { groups, resources })
    }

    pub(super) fn improve(
        &self,
        lp: &LinearProgram,
        result: &mut MipResult,
        deadline: Option<Instant>,
    ) {
        if result.status != Status::Feasible || !result.primal_obj.is_finite() {
            return;
        }
        let extra: Vec<_> = self
            .groups
            .iter()
            .flat_map(|g| {
                g.items
                    .iter()
                    .map(|&(j, _)| (vec![(j, 1.), (g.gate, -1.)], f64::NEG_INFINITY, 0.))
            })
            .collect();
        let relaxation = lp.with_extra_rows(&extra);
        let mut y = vec![0.; relaxation.num_cons];
        let mut candidate = y.clone();
        let mut price = lp.c.clone();
        let mut x = vec![0.; lp.num_vars];
        let mut gradient = vec![0.; lp.num_cons];
        let mut order = Vec::new();
        let mut peak = f64::NEG_INFINITY;
        for iter in 0..1024 {
            if deadline.is_some_and(|d| Instant::now() >= d) {
                break;
            }
            price.copy_from_slice(&lp.c);
            let mut constant = lp.c0;
            for &i in &self.resources {
                constant += y[i] * lp.uc[i];
                for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                    price[lp.col_idx[k]] -= y[i] * lp.row_val[k];
                }
            }
            for (v, &c) in x.iter_mut().zip(&price) {
                *v = if c < 0. { 1. } else { 0. };
            }
            for g in &self.groups {
                // With the gate open, take negative cost items and fill
                // the remaining load in increasing price per unit.
                order.clear();
                order.extend(g.items.iter().map(|&(j, w)| (price[j] / w, j, w)));
                order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                let mut remaining = g.minimum;
                let mut cost = price[g.gate];
                let mut marginal = 0.;
                for &(ratio, j, w) in &order {
                    x[j] = if ratio < 0. {
                        1.
                    } else {
                        (remaining / w).clamp(0., 1.)
                    };
                    if x[j] > 0. && ratio > 0. {
                        marginal = ratio;
                    }
                    remaining -= x[j] * w;
                    cost += x[j] * price[j];
                }
                x[g.gate] = if cost < 0. { 1. } else { 0. };
                y[g.load] = marginal;
                for (k, &(j, w)) in g.items.iter().enumerate() {
                    x[j] *= x[g.gate];
                    y[g.first_link + k] = (price[j] - marginal * w).min(0.);
                }
            }
            let value = constant + price.iter().zip(&x).map(|(c, v)| c * v).sum::<f64>();
            if value > peak {
                peak = value;
                candidate.copy_from_slice(&y);
            }
            let mut norm = 0.;
            for &i in &self.resources {
                let a = (lp.row_ptr[i]..lp.row_ptr[i + 1])
                    .map(|k| lp.row_val[k] * x[lp.col_idx[k]])
                    .sum::<f64>();
                gradient[i] = a - lp.uc[i];
                if y[i] < 0. || gradient[i] > 0. {
                    norm += gradient[i] * gradient[i];
                }
            }
            if norm <= 1e-16 || value >= result.primal_obj {
                break;
            }
            let step = (result.primal_obj - value) / norm / (1. + iter as f64 / 8.);
            for &i in &self.resources {
                y[i] = (y[i] - step * gradient[i]).min(0.);
            }
        }
        let bound = relaxation.safe_dual_bound(&candidate, &lp.lx, &lp.ux);
        result.retain_bound(bound);
    }
}
