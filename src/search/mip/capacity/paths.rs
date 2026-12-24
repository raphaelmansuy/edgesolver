//! Unsplittable routing is a primal restriction only. Given every other
//! route, shortest paths with marginal installation costs optimize one
//! commodity for the unbounded equipment model.
use super::{Design, LinearProgram, MipResult, Status, equipment_cost};
use crate::time::Instant;
use crate::{Rng, search::mip::eval_primal};

impl Design {
    pub(super) fn reconstruct(
        &self,
        lp: &LinearProgram,
        result: &mut MipResult,
        end: Option<Instant>,
    ) {
        let expired = || end.is_some_and(|d| Instant::now() >= d);
        let total = self
            .demands
            .iter()
            .map(|d| d.amount as usize)
            .sum::<usize>();
        if expired() || total * self.arcs.len() > 200_000 {
            return;
        }
        let price: Vec<_> = self
            .arcs
            .iter()
            .map(|a| equipment_cost(&a.units, &self.master.c, total))
            .collect();
        let mut capacity = vec![0; self.equipment.len()];
        for a in &self.arcs {
            for &(j, c) in &a.units {
                capacity[j] = c as usize;
            }
        }
        let mut order: Vec<_> = (0..self.demands.len()).collect();
        let mut rng = Rng(0x73b0_4065);
        let n = self.adj.len();
        let mut paths = vec![vec![]; order.len()];
        let mut load = vec![0usize; self.arcs.len()];
        let mut weights = vec![0i64; self.arcs.len()];
        let mut pred = vec![0; n];
        let mut dist = vec![0i64; n];
        for _ in 0..96 {
            load.fill(0);
            for path in &mut paths {
                path.clear();
            }
            for pass in 0..5 {
                if expired() {
                    return;
                }
                rng.shuffle(&mut order);
                let mut changed = false;
                for &k in &order {
                    let d = &self.demands[k];
                    let amount = d.amount as usize;
                    for &e in &paths[k] {
                        load[e] -= amount;
                    }
                    for (e, a) in self.arcs.iter().enumerate() {
                        weights[e] =
                            a.cost * d.amount + price[e][load[e] + amount].0 - price[e][load[e]].0;
                    }
                    dist.fill(i64::MAX / 2);
                    dist[d.source] = 0;
                    for _ in 1..n {
                        let mut update = false;
                        for (e, a) in self.arcs.iter().enumerate() {
                            let next = dist[a.tail] + weights[e];
                            if next < dist[a.head] {
                                dist[a.head] = next;
                                pred[a.head] = e;
                                update = true;
                            }
                        }
                        if !update {
                            break;
                        }
                    }
                    if dist[d.sink] == i64::MAX / 2 {
                        return;
                    }
                    if pass == 0 || dist[d.sink] < paths[k].iter().map(|&e| weights[e]).sum() {
                        paths[k].clear();
                        let mut v = d.sink;
                        while v != d.source {
                            let e = pred[v];
                            paths[k].push(e);
                            v = self.arcs[e].tail;
                        }
                        changed = true;
                    }
                    for &e in &paths[k] {
                        load[e] += amount;
                    }
                }
                if !changed {
                    break;
                }
            }
            // Original bounds, integrality, extra rows and auxiliary columns
            // can invalidate the projected plan. Accept only after full replay.
            let mut x = vec![f64::NAN; lp.num_vars];
            for (d, path) in self.demands.iter().zip(&paths) {
                for &j in &d.flow {
                    x[j] = 0.;
                }
                for &e in path {
                    x[d.flow[e]] = d.amount as f64;
                }
            }
            for &j in &self.equipment {
                x[j] = 0.;
            }
            for (p, &t) in price.iter().zip(&load) {
                let mut left = t;
                while left > 0 {
                    let j = p[left].1;
                    x[self.equipment[j]] += 1.;
                    left = left.saturating_sub(capacity[j]);
                }
            }
            for i in 0..lp.num_cons {
                if lp.lc[i] != lp.uc[i] {
                    continue;
                }
                let mut rhs = lp.lc[i];
                let mut unknown = None;
                for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                    let j = lp.col_idx[k];
                    if x[j].is_nan() {
                        if unknown.replace((j, lp.row_val[k])).is_some() {
                            unknown = None;
                            break;
                        }
                    } else {
                        rhs -= lp.row_val[k] * x[j];
                    }
                }
                if let Some((j, a)) = unknown {
                    x[j] = rhs / a;
                }
            }
            let (v, z) = eval_primal(lp, &x);
            if v == 0.
                && z.is_finite()
                && (result.status == Status::Unknown || z < result.primal_obj)
            {
                result.status = Status::Feasible;
                result.x = x;
                result.violation = v;
                result.primal_obj = z;
            }
        }
    }
}

// Bounded knapsack price and reconstruction for a shared link. Binary
// expansion makes each bundle a zero/one choice, even for large boxes.
struct Tariff {
    cost: Vec<f64>,
    bundles: Vec<(usize, usize, usize, Vec<bool>)>,
}
impl Tariff {
    fn new(units: &[(usize, i64)], lp: &LinearProgram, limit: usize) -> Self {
        let mut cost = vec![f64::INFINITY; limit + 1];
        cost[0] = 0.;
        let mut bundles = vec![];
        for &(j, u) in units {
            let mut rem = (lp.ux[j] as usize).min(limit.div_ceil(u as usize));
            let mut batch = 1;
            while rem > 0 {
                let k = rem.min(batch);
                let size = k * u as usize;
                let mut take = vec![false; limit + 1];
                for d in (1..=limit).rev() {
                    let candidate = cost[d.saturating_sub(size)] + k as f64 * lp.c[j];
                    if candidate < cost[d] {
                        cost[d] = candidate;
                        take[d] = true;
                    }
                }
                bundles.push((j, k, size, take));
                batch *= 2;
                rem -= k;
            }
        }
        Self { cost, bundles }
    }
}

impl super::Shared {
    pub(super) fn reroute(&self, lp: &LinearProgram, r: &mut MipResult, end: Option<Instant>) {
        if r.status != Status::Feasible || lp.c.iter().any(|&v| v < 0.) {
            return;
        }
        let mut flow: Vec<_> = self
            .flows
            .iter()
            .map(|&[x, y]| (r.x[x] - r.x[y]).round() as i64)
            .collect();
        let max = flow
            .iter()
            .map(|v| v.unsigned_abs() as usize)
            .max()
            .unwrap_or(0);
        let limit = max.saturating_mul(2);
        if max == 0 || limit.saturating_mul(lp.num_vars) > 6_000_000 {
            return;
        }
        let tariff: Vec<_> = self
            .edges
            .iter()
            .map(|(_, _, u)| Tariff::new(u, lp, limit))
            .collect();
        let n = self.rhs.len();
        let mut adj = vec![vec![]; n];
        for (e, &(a, b, _)) in self.edges.iter().enumerate() {
            adj[a].push((b, e, 1));
            adj[b].push((a, e, -1));
        }
        let cost = |e: usize, v: i64| {
            let t = v.unsigned_abs() as usize;
            tariff[e].cost.get(t).copied().unwrap_or(f64::INFINITY)
                + lp.c[self.flows[e][usize::from(v < 0)]] * t as f64
        };
        let mut dist = vec![0.; n];
        let mut prev = vec![(0, 0, 0); n];
        let mut done = vec![false; n];
        // Remove part of one flow. Price an alternate path at the
        // extra cost of the necessary bundles. Ignoring savings on
        // opposite arcs keeps Dijkstra valid and overprices the move.
        'passes: for _ in 0..6 {
            let mut changed = false;
            for (i, &(a, b, _)) in self.edges.iter().enumerate() {
                let v = flow[i];
                if v == 0 {
                    continue;
                }
                let (src, dst) = if v > 0 { (a, b) } else { (b, a) };
                let mut best = 1e-8;
                let mut path = vec![];
                for t in 1..=v.abs() {
                    let removed = v.signum() * t;
                    let saving = cost(i, v) - cost(i, v - removed);
                    if saving <= best || cost(i, v - removed) == cost(i, v - removed + v.signum()) {
                        continue;
                    }
                    if end.is_some_and(|d| Instant::now() >= d) {
                        break 'passes;
                    }
                    dist.fill(f64::INFINITY);
                    done.fill(false);
                    dist[src] = 0.;
                    while let Some(u) = (0..n)
                        .filter(|&u| !done[u] && dist[u] < saving - best)
                        .min_by(|&a, &b| dist[a].total_cmp(&dist[b]))
                    {
                        if u == dst {
                            break;
                        }
                        done[u] = true;
                        for &(w, e, sign) in &adj[u] {
                            if done[w] || e == i {
                                continue;
                            }
                            let extra = cost(e, flow[e] + sign * t) - cost(e, flow[e]);
                            let alt = dist[u] + extra.max(0.);
                            if alt < dist[w] {
                                dist[w] = alt;
                                prev[w] = (u, e, sign * t);
                            }
                        }
                    }
                    if saving - dist[dst] > best {
                        best = saving - dist[dst];
                        path.clear();
                        path.push((i, -removed));
                        let mut w = dst;
                        while w != src {
                            let (u, e, d) = prev[w];
                            path.push((e, d));
                            w = u;
                        }
                    }
                }
                changed |= !path.is_empty();
                for (e, d) in path {
                    flow[e] += d;
                }
            }
            if !changed {
                break;
            }
        }
        let mut x = vec![0.; lp.num_vars];
        for (e, &v) in flow.iter().enumerate() {
            let mut d = v.unsigned_abs() as usize;
            x[self.flows[e][usize::from(v < 0)]] = d as f64;
            for &(j, k, size, ref take) in tariff[e].bundles.iter().rev() {
                if take[d] {
                    x[j] += k as f64;
                    d = d.saturating_sub(size);
                }
            }
        }
        let (violation, obj) = eval_primal(lp, &x);
        if violation == 0. && obj < r.primal_obj {
            r.x = x;
            r.primal_obj = obj;
            r.violation = violation;
        }
    }
}
