//! Price disjoint binary activation groups against shared resource rows.
//! The fractional cover in each group guides multiplier selection. Only
//! an outward-rounded dual evaluation on the implied LP can raise a bound.
use super::{LinearProgram, MipResult, Status};
use crate::time::Instant;

struct Group {
    gate: usize,
    load: usize,
    minimum: f64,
    items: Vec<(usize, f64)>,
    first_link: usize,
}

impl Group {
    fn fill(&self, price: &[f64], order: &mut Vec<(f64, usize, f64)>, x: &mut [f64]) -> (f64, f64) {
        // With the gate open, take negative cost items and fill
        // the remaining load in increasing price per unit.
        order.clear();
        order.extend(self.items.iter().map(|&(j, w)| (price[j] / w, j, w)));
        order.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        let mut remaining = self.minimum;
        let mut cost = price[self.gate];
        let mut marginal = 0.;
        for &(ratio, j, w) in order.iter() {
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
        (cost, marginal)
    }
}

pub(super) struct Pricing {
    groups: Vec<Group>,
    resources: Vec<usize>,
}

struct Region {
    lower: Vec<f64>,
    upper: Vec<f64>,
    y: Vec<f64>,
    bound: f64,
    split: Option<usize>,
}

impl Pricing {
    const MAX_SPLITS: u64 = 24;

    pub(super) fn reserve(limit: u64) -> u64 {
        // Leave at least three quarters of a finite budget to find
        // the first incumbent. Charge only complete pairs of children.
        2 * Self::MAX_SPLITS.min(limit / 8)
    }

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
        max_nodes: u64,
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
        let mut root = Region {
            lower: lp.lx.clone(),
            upper: lp.ux.clone(),
            y: vec![0.; relaxation.num_cons],
            bound: result.dual_bound,
            split: None,
        };
        let mut warm = None;
        let mut trials = std::collections::BTreeSet::new();
        let gates = self.price(&relaxation, &mut root, deadline, result.primal_obj, 1024);
        if let Some(proposal) = self.rounded(lp, &root.y, deadline) {
            self.repair(lp, &proposal, result, deadline, &mut warm);
            trials.insert(proposal);
        }
        self.repair(lp, &gates, result, deadline, &mut warm);
        trials.insert(gates);
        let mut queue = vec![root];
        // Both children inherit the certified parent bound. Thus even an
        // interrupted price update keeps a cover of the full feasible set.
        for splits in 0..=Self::MAX_SPLITS {
            let i = queue
                .iter()
                .enumerate()
                .min_by(|a, b| a.1.bound.total_cmp(&b.1.bound))
                .unwrap()
                .0;
            let parent = &queue[i];
            result.retain_bound(parent.bound);
            let Some(j) = parent.split else {
                break;
            };
            if splits == Self::MAX_SPLITS
                || max_nodes.saturating_sub(result.nodes) < 2
                || deadline.is_some_and(|d| Instant::now() >= d)
            {
                break;
            }
            let parent = queue.swap_remove(i);
            for open in [false, true] {
                let mut child = Region {
                    lower: parent.lower.clone(),
                    upper: parent.upper.clone(),
                    y: parent.y.clone(),
                    bound: parent.bound,
                    split: None,
                };
                if open {
                    child.lower[j] = 1.;
                } else {
                    child.upper[j] = 0.;
                }
                result.nodes += 1;
                let gates = self.price(&relaxation, &mut child, deadline, f64::INFINITY, 176);
                if trials.len() < 16 && trials.insert(gates.clone()) {
                    self.repair(lp, &gates, result, deadline, &mut warm);
                }
                queue.push(child);
            }
        }
    }
    fn prices(&self, lp: &LinearProgram, y: &[f64], price: &mut [f64]) -> f64 {
        price.copy_from_slice(&lp.c);
        let mut constant = lp.c0;
        for &i in &self.resources {
            constant += y[i] * lp.uc[i];
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                price[lp.col_idx[k]] -= y[i] * lp.row_val[k];
            }
        }
        constant
    }

    // Round the cheapest ambiguous gates together. Aggregate resource
    // slack approximates the loss from opening too few groups. This is
    // a primal proposal only, even when the resource weights differ.
    fn rounded(&self, lp: &LinearProgram, y: &[f64], end: Option<Instant>) -> Option<Vec<bool>> {
        let mut cost = lp.c.clone();
        self.prices(lp, y, &mut cost);
        let mut cap = self.resources.iter().map(|&i| lp.uc[i]).sum::<f64>();
        let price = self
            .resources
            .iter()
            .map(|&i| -y[i])
            .fold(f64::INFINITY, f64::min);
        if price <= 0. || !cap.is_finite() {
            return None;
        }
        let mut order = Vec::new();
        let mut x = vec![0.; lp.num_vars];
        let mut score: Vec<_> = self
            .groups
            .iter()
            .map(|g| g.fill(&cost, &mut order, &mut x).0)
            .collect();
        let mut ids: Vec<_> = (0..score.len()).collect();
        ids.sort_unstable_by(|&a, &b| score[a].abs().total_cmp(&score[b].abs()));
        let mut gates: Vec<_> = score.iter().map(|&c| c < 0.).collect();
        for &j in ids.iter().skip(18) {
            if gates[j] {
                cap -= self.groups[j].minimum;
            }
        }
        ids.truncate(18);
        for &j in &ids {
            score[j] -= price / 3. * self.groups[j].minimum;
        }
        let (mut value, mut mask) = (0., 0u32);
        let mut best = if cap >= 0. { 0. } else { f64::INFINITY };
        let mut winner = 0;
        for t in 1u32..1 << ids.len() {
            if t % 4096 == 0 && end.is_some_and(|d| Instant::now() >= d) {
                return None;
            }
            let bit = t.trailing_zeros() as usize;
            let j = ids[bit];
            mask ^= 1 << bit;
            let sign = if mask & (1 << bit) == 0 { -1. } else { 1. };
            value += sign * score[j];
            cap -= sign * self.groups[j].minimum;
            if cap >= -1e-6 && value < best {
                best = value;
                winner = mask;
            }
        }
        if !best.is_finite() {
            return None;
        }
        for (i, &j) in ids.iter().enumerate() {
            gates[j] = winner & (1 << i) != 0;
        }
        Some(gates)
    }
    fn repair(
        &self,
        lp: &LinearProgram,
        gates: &[bool],
        result: &mut MipResult,
        end: Option<Instant>,
        warm: &mut Option<super::BasisState>,
    ) {
        if end.is_some_and(|d| Instant::now() >= d) || gates.is_empty() {
            return;
        }
        let mut lo = lp.lx.clone();
        let mut hi = lp.ux.clone();
        for (g, &open) in self.groups.iter().zip(gates) {
            if open {
                lo[g.gate] = 1.;
            } else {
                hi[g.gate] = 0.;
                for &(j, _) in &g.items {
                    hi[j] = 0.;
                }
            }
        }
        if let Some(sr) =
            super::solve_dual_simplex(lp, Some(&lo), Some(&hi), warm.as_ref(), 2000, false, end)
        {
            result.lp_iters += sr.sol.iterations as u64;
            *warm = sr.basis;
            result.offer(lp, sr.sol.x);
        }
    }
    fn price(
        &self,
        lp: &LinearProgram,
        region: &mut Region,
        deadline: Option<Instant>,
        upper: f64,
        rounds: usize,
    ) -> Vec<bool> {
        let mut y = region.y.clone();
        let mut freq = vec![0.; lp.num_vars];
        let mut samples = 0.;
        let mut candidate = y.clone();
        let mut price = lp.c.clone();
        let mut x = vec![0.; lp.num_vars];
        let mut gradient = vec![0.; lp.num_cons];
        let mut order = Vec::new();
        let mut peak = f64::NEG_INFINITY;
        let mut mean = vec![0.; lp.num_cons];
        for iter in 0..=rounds {
            if deadline.is_some_and(|d| Instant::now() >= d) {
                break;
            }
            if iter == rounds && samples > 0. {
                for &i in &self.resources {
                    y[i] = mean[i] / samples;
                }
            } else if iter >= rounds / 2 {
                for &i in &self.resources {
                    mean[i] += y[i];
                }
            }
            let constant = self.prices(lp, &y, &mut price);
            for (v, &c) in x.iter_mut().zip(&price) {
                *v = if c < 0. { 1. } else { 0. };
            }
            if iter >= rounds / 2 {
                samples += 1.;
            }
            for g in &self.groups {
                let (cost, marginal) = g.fill(&price, &mut order, &mut x);
                x[g.gate] = if cost < 0. {
                    region.upper[g.gate]
                } else {
                    region.lower[g.gate]
                };
                if iter >= rounds / 2 {
                    freq[g.gate] += x[g.gate];
                }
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
            if norm <= 1e-16 {
                break;
            }
            let target = if upper.is_finite() {
                (upper - peak) / (1. + iter as f64 / 6.)
            } else {
                ((1. + region.bound.abs()) * 2e-4) / (1. + iter as f64 / 12.)
            };
            let step = (target + peak - value) / norm;
            for &i in &self.resources {
                y[i] = (y[i] - step * gradient[i]).min(0.);
            }
        }
        region.bound =
            region
                .bound
                .max(lp.safe_dual_bound(&candidate, &region.lower, &region.upper));
        region.y = candidate;
        region.split = self
            .groups
            .iter()
            .map(|g| g.gate)
            .filter(|&j| freq[j] > 0. && freq[j] < samples)
            .min_by(|&a, &b| {
                (freq[a] - 0.5 * samples)
                    .abs()
                    .total_cmp(&(freq[b] - 0.5 * samples).abs())
            });

        self.groups
            .iter()
            .map(|g| freq[g.gate] > 0.5 * samples)
            .collect()
    }
}
