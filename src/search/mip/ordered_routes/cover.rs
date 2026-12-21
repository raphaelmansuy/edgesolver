//! Primal recovery only. Enumerate cheap elementary paths, find a disjoint
//! cover and try parallel arc copies in column order. The order is only a
//! guess. Check every original constraint before accepting a cover.
use super::windows::{Pair, SCALE, Windows};
use super::{Instant, LinearProgram, MipResult, Status};
use std::collections::BTreeMap;

struct Path {
    mask: u64,
    cost: i64,
    stops: Vec<usize>,
}
struct Pool<'a> {
    graph: &'a Windows,
    prices: &'a [i64],
    suffix: &'a [Vec<Pair>],
    end: Option<Instant>,
    work: usize,
    paths: BTreeMap<u64, Path>,
}
impl Pool<'_> {
    fn exhausted(&mut self) -> bool {
        self.work += 1;
        self.work > 100_000
            || self.paths.len() > 12000
            || self.end.is_some_and(|d| Instant::now() >= d)
    }
    fn extend(&mut self, path: &mut Path, t: usize, budget: i64) {
        if self.exhausted() {
            return;
        }
        let a = *path.stops.last().unwrap();
        let total = path.cost + self.graph.finish[a];
        if total <= budget
            && self
                .paths
                .get(&path.mask)
                .is_none_or(|old| old.cost > total)
        {
            self.paths.insert(
                path.mask,
                Path {
                    mask: path.mask,
                    cost: total,
                    stops: path.stops.clone(),
                },
            );
        }
        for &(b, d, c) in &self.graph.next[a] {
            let at = (t + d).max(self.graph.open[b]);
            let delta = c - self.prices[b];
            if path.mask >> b & 1 != 0
                || at > self.graph.close[b]
                || path.cost + delta + self.suffix[at][b].except(a).0 > budget
            {
                continue;
            }
            path.mask |= 1 << b;
            path.stops.push(b);
            path.cost += delta;
            self.extend(path, at, budget);
            path.cost -= delta;
            path.stops.pop();
            path.mask ^= 1 << b;
        }
    }
}

struct Cover<'a> {
    by_stop: Vec<Vec<&'a Path>>,
    graph: &'a Windows,
    lp: &'a LinearProgram,
    end: Option<Instant>,
    work: usize,
}
impl<'a> Cover<'a> {
    fn search(
        &mut self,
        left: u64,
        budget: i64,
        chosen: &mut Vec<&'a Path>,
    ) -> Option<(Vec<f64>, f64)> {
        if self.work >= 100000 || self.end.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        self.work += 1;
        if left == 0 {
            let mut x = self.lp.lx.clone();
            let depot = self.by_stop.len();
            for (layer, path) in chosen.iter().enumerate() {
                let mut a = depot;
                for &b in path.stops.iter().chain([&depot]) {
                    let j = *self.graph.copies[a][b].get(layer)?;
                    x[j] = 1.;
                    // Propagate selected order and transit implications.
                    for k in self.lp.col_ptr[j]..self.lp.col_ptr[j + 1] {
                        let i = self.lp.row_idx[k];
                        let r = self.lp.row_ptr[i]..self.lp.row_ptr[i + 1];
                        let gate = self.lp.col_val[k];
                        if r.len() != 3 || gate.abs() <= 1. {
                            continue;
                        }
                        let sign = gate.signum();
                        let mut from = None;
                        let mut to = None;
                        for p in r {
                            if self.lp.row_val[p] == sign {
                                from = Some(self.lp.col_idx[p]);
                            }
                            if self.lp.row_val[p] == -sign {
                                to = Some(self.lp.col_idx[p]);
                            }
                        }
                        if let (Some(u), Some(v)) = (from, to) {
                            let delay = if gate > 0. {
                                gate - self.lp.uc[i]
                            } else {
                                self.lp.lc[i] - gate
                            };
                            x[v] = x[v].max(x[u] + delay);
                        }
                    }
                    a = b;
                }
            }
            let (err, obj) = super::super::eval_primal(self.lp, &x);
            return (err == 0. && obj.is_finite() && x.iter().all(|v| v.is_finite()))
                .then_some((x, obj));
        }
        let j = (0..self.by_stop.len())
            .filter(|&j| left >> j & 1 != 0)
            .min_by_key(|&j| self.by_stop[j].len())?;
        for k in 0..self.by_stop[j].len() {
            let p = self.by_stop[j][k];
            if p.cost > budget || left & p.mask != p.mask {
                continue;
            }
            chosen.push(p);
            let candidate = self.search(left ^ p.mask, budget - p.cost, chosen);
            chosen.pop();
            if candidate.is_some() {
                return candidate;
            }
        }
        None
    }
}

pub(super) fn recover(
    graph: &Windows,
    lp: &LinearProgram,
    prices: &[i64],
    suffix: &[Vec<Pair>],
    result: &mut MipResult,
    end: Option<Instant>,
) {
    let n = prices.len();
    let budget = ((result.dual_bound - lp.c0) as i64) * SCALE - prices.iter().sum::<i64>();
    let mut pool = Pool {
        graph,
        prices,
        suffix,
        end,
        work: 0,
        paths: BTreeMap::new(),
    };
    for (a, &price) in prices.iter().enumerate() {
        pool.extend(
            &mut Path {
                mask: 1 << a,
                stops: vec![a],
                cost: graph.start[a] - price,
            },
            graph.open[a],
            budget,
        );
    }
    let mut by_stop = vec![vec![]; n];
    for path in pool.paths.values() {
        for &a in &path.stops {
            by_stop[a].push(path);
        }
    }
    for options in &mut by_stop {
        options.sort_by_key(|p| std::cmp::Reverse(p.stops.len()));
    }
    let mut cover = Cover {
        by_stop,
        graph,
        lp,
        end,
        work: 0,
    };
    if let Some((x, z)) = cover.search(u64::MAX >> (64 - n), budget, &mut vec![])
        && z < result.primal_obj
    {
        result.x = x;
        result.violation = 0.;
        result.primal_obj = z;
        result.status = Status::Feasible;
    }
}
