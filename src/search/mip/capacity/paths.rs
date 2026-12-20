//! Unsplittable routing is a primal restriction only. Given every other
//! route, shortest paths with marginal installation costs optimize one
//! commodity for the unbounded equipment model.
use super::{Design, LinearProgram, MipResult, Status, equipment_cost};
use crate::{Rng, search::mip::eval_primal};
use std::time::Instant;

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
