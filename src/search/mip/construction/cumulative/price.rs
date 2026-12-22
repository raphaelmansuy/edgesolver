//! Branch on intervals of starts. Only integer arithmetic contributes to
//! a bound. The floating step and the split score affect search order.
use super::{Instant, Schedule};
use std::collections::BTreeMap;
const SCALE: i64 = 100000;
#[derive(Clone)]
struct Node {
    range: Vec<(usize, usize)>,
    rent: Vec<i64>,
}
impl Schedule {
    // A job with start in [a,b] certainly occupies [b,a+duration).
    // Omit that job's own mandatory demand when testing its alternatives.
    fn propagate(&self, node: &mut Node, load: &mut [i32]) -> bool {
        for _ in 0..8 {
            load.fill(0);
            for (j, &(a, b)) in self.jobs.iter().zip(&node.range) {
                if b < a + j.duration {
                    for v in &mut load[b..a + j.duration] {
                        *v += j.demand
                    }
                }
            }
            if load.iter().any(|&v| v > self.capacity) {
                return false;
            }
            let mut changed = false;
            for (j, range) in self.jobs.iter().zip(&mut node.range) {
                let (a, b) = *range;
                if a == b {
                    continue;
                }
                let d = j.duration;
                let bad = |t: usize| (t < b || t >= a + d) && load[t] + j.demand > self.capacity;
                let mut left = a;
                for t in a..b + d {
                    if t >= left + d {
                        break;
                    }
                    if bad(t) {
                        left = t + 1
                    }
                }
                if left > b {
                    return false;
                }
                let mut right = b;
                for t in (a..b + d).rev() {
                    if t < right {
                        break;
                    }
                    if bad(t) {
                        if t < left + d {
                            return false;
                        }
                        right = t - d;
                    }
                }
                if (left, right) != *range {
                    *range = (left, right);
                    changed = true
                }
            }
            if !changed {
                break;
            }
        }
        true
    }
    pub(super) fn price(&self, end: Instant) -> f64 {
        let m = self.levels.len();
        let n = self.jobs.len();
        let root = Node {
            range: self
                .jobs
                .iter()
                .map(|j| (j.first, j.first + j.choices.len() - 1))
                .collect(),
            rent: vec![0; m],
        };
        let mut pool = BTreeMap::from([((0, 0), root)]);
        let mut grad = vec![0i32; m];
        let mut prefix = vec![0i64; m + 1];
        let mut upper = i64::MAX;
        let mut count: usize = 0;
        while let Some(((inherited, _), mut node)) = pool.pop_first() {
            if inherited >= upper {
                break;
            }
            if Instant::now() >= end
                || count >= 16000
                || pool.len() >= 12000
                || pool.len() * (m + 2 * n) >= 4_000_000
            {
                upper = inherited;
                break;
            }
            count += 1;
            if !self.propagate(&mut node, &mut grad) {
                continue;
            }
            let mut best = inherited;
            let mut rent = node.rent.clone();
            let mut step = if count == 1 { 0.025 } else { 0.001 };
            let mut stale = 0;
            let mut hits = vec![(0usize, 0u64); n];
            let rounds = if count == 1 { 2000 } else { 60 };
            for k in 0..rounds {
                if k % 32 == 0 && Instant::now() >= end {
                    return ((inherited + SCALE - 1) / SCALE) as f64;
                }
                for (i, &r) in rent.iter().enumerate() {
                    prefix[i + 1] = prefix[i] + r;
                }
                let mut price = -prefix[m] * self.capacity as i64;
                grad.fill(0);
                for (idx, j) in self.jobs.iter().enumerate() {
                    let (a, b) = node.range[idx];
                    let mut opt = (i64::MAX, 0);
                    for t in a..=b {
                        let v = SCALE * (t - j.first) as i64
                            + j.demand as i64 * (prefix[t + j.duration] - prefix[t]);
                        if v < opt.0 {
                            opt = (v, t)
                        }
                    }
                    let (v, t) = opt;
                    price += v;
                    grad[t] += j.demand;
                    grad[t + j.duration] -= j.demand;
                    hits[idx].0 += t;
                    hits[idx].1 += (t * t) as u64;
                }
                if price > best {
                    best = price;
                    node.rent.copy_from_slice(&rent);
                    stale = 0;
                } else {
                    stale += 1
                }
                if stale == 12 {
                    step *= 0.65;
                    stale = 0
                }
                let mut load = 0;
                let gain = (step * SCALE as f64).round().max(1.) as i64;
                for (r, &g) in rent.iter_mut().zip(&grad) {
                    load += g;
                    *r = (*r + gain * (load - self.capacity) as i64).clamp(0, 1000 * SCALE);
                }
            }

            let split = (0..n)
                .filter(|&i| node.range[i].0 != node.range[i].1)
                .max_by_key(|&i| {
                    let (s, t) = hits[i];
                    (rounds as u128 * t as u128 - (s as u128).pow(2))
                        * (self.jobs[i].demand as u128).pow(2)
                });
            if let Some(i) = split {
                let (a, b) = node.range[i];
                let mid = (hits[i].0 / rounds).clamp(a, b - 1);
                let mut other = node.clone();
                node.range[i].1 = mid;
                other.range[i].0 = mid + 1;
                pool.insert((best, count * 2), node);
                pool.insert((best, count * 2 + 1), other);
            } else {
                upper = upper.min(best)
            }
        }
        if upper == i64::MAX {
            return f64::NEG_INFINITY;
        }
        ((upper + SCALE - 1) / SCALE) as f64
    }
}
