//! Euclidean minimum-sum-of-squares clustering.
use crate::{Result, Rng, Status};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Clusters {
    pub status: Status,
    pub sse: f64,
    pub centers: Vec<Vec<f64>>,
    pub labels: Vec<usize>,
    pub sizes: Vec<usize>,
    pub seed: u64,
    pub starts: usize,
}
pub fn parse_csv(input: &str) -> Result<Vec<Vec<f64>>> {
    input
        .lines()
        .filter(|l| !l.trim().is_empty())
        .enumerate()
        .map(|(i, line)| {
            line.split(',')
                .map(|v| {
                    v.trim()
                        .parse::<f64>()
                        .ok()
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| format!("invalid number on row {}", i + 1))
                })
                .collect()
        })
        .collect()
}
fn dist(x: &[f64], sum: &[f64], n: usize) -> f64 {
    x.iter()
        .zip(sum)
        .map(|(a, b)| (a - b / n as f64).powi(2))
        .sum()
}
struct Stats {
    sum: Vec<Vec<f64>>,
    n: Vec<usize>,
}
impl Stats {
    fn new(x: &[Vec<f64>], labels: &[usize], k: usize) -> Self {
        let mut s = Self {
            sum: vec![vec![0.; x[0].len()]; k],
            n: vec![0; k],
        };
        for (row, &j) in x.iter().zip(labels) {
            s.n[j] += 1;
            for (v, a) in s.sum[j].iter_mut().zip(row) {
                *v += a
            }
        }
        s
    }
    fn contribution(&self, x: &[f64], j: usize, add: bool) -> f64 {
        let n = self.n[j];
        let new = if add { n + 1 } else { n - 1 };
        dist(x, &self.sum[j], n) * n as f64 / new as f64
    }
    fn shift(&mut self, x: &[f64], a: usize, b: usize) {
        self.n[a] -= 1;
        self.n[b] += 1;
        for (i, v) in x.iter().enumerate() {
            self.sum[a][i] -= v;
            self.sum[b][i] += v
        }
    }
    fn finish(
        mut self,
        x: &[Vec<f64>],
        labels: Vec<usize>,
        seed: u64,
        starts: usize,
    ) -> Result<Clusters> {
        for (c, &n) in self.sum.iter_mut().zip(&self.n) {
            if n == 0 {
                return Err("empty cluster".into());
            }
            for v in c {
                *v /= n as f64
            }
        }
        let sse: f64 = x
            .iter()
            .zip(&labels)
            .map(|(row, &j)| dist(row, &self.sum[j], 1))
            .sum();
        if !sse.is_finite() {
            return Err("non-finite clustering cost".into());
        }
        Ok(Clusters {
            status: Status::Feasible,
            sse,
            centers: self.sum,
            labels,
            sizes: self.n,
            seed,
            starts,
        })
    }
}
/// Random nonempty partitions followed by Hartigan-style point transfers.
pub fn solve(x: &[Vec<f64>], k: usize, seed: u64, starts: usize) -> Result<Clusters> {
    solve_until(x, k, seed, starts, || false)
}
pub(crate) fn solve_until(
    x: &[Vec<f64>],
    k: usize,
    seed: u64,
    starts: usize,
    expired: impl Fn() -> bool,
) -> Result<Clusters> {
    if k == 0 || k > x.len() || starts == 0 {
        return Err("expected 1 <= k <= rows and positive starts".into());
    }
    if x[0].is_empty()
        || x.iter()
            .any(|r| r.len() != x[0].len() || r.iter().any(|a| !a.is_finite()))
    {
        return Err("expected rectangular finite data".into());
    }
    let mut rng = Rng(seed);
    let mut order: Vec<_> = (0..x.len()).collect();
    let mut best: Option<Clusters> = None;
    let mut completed = 0;
    for start in 0..starts {
        if start > 0 && expired() {
            break;
        }
        completed += 1;
        rng.shuffle(&mut order);
        let mut labels: Vec<_> = order.iter().map(|&i| i % k).collect();
        // Alternate balanced starts with D² sampling. A selected row owns its
        // center even when several input rows have identical coordinates.
        if start % 2 == 1 && k < x.len() {
            let mut nearest = vec![f64::INFINITY; x.len()];
            let mut selected = vec![false; x.len()];
            let mut seed_row = order[0];
            for j in 0..k {
                selected[seed_row] = true;
                for (i, row) in x.iter().enumerate() {
                    let d = dist(row, &x[seed_row], 1);
                    if d < nearest[i] || i == seed_row {
                        nearest[i] = d;
                        labels[i] = j
                    }
                }
                if j + 1 < k {
                    let mut threshold = rng.unit() * nearest.iter().sum::<f64>();
                    seed_row = order
                        .iter()
                        .copied()
                        .find(|&i| {
                            threshold -= nearest[i];
                            !selected[i] && threshold < 0.
                        })
                        .unwrap_or_else(|| order.iter().copied().find(|&i| !selected[i]).unwrap());
                }
            }
        }
        let mut stats = Stats::new(x, &labels, k);
        for _ in 0..1000 {
            let mut changed = false;
            rng.shuffle(&mut order);
            for &i in &order {
                let a = labels[i];
                if stats.n[a] == 1 {
                    continue;
                }
                let saved = stats.contribution(&x[i], a, false);
                let mut cost = saved;
                let mut b = a;
                for j in 0..k {
                    if j == a {
                        continue;
                    }
                    let c = stats.contribution(&x[i], j, true);
                    if c < cost {
                        cost = c;
                        b = j
                    }
                }
                if saved - cost > 1e-12 * saved.abs() {
                    stats.shift(&x[i], a, b);
                    labels[i] = b;
                    changed = true
                }
            }
            if !changed || expired() {
                break;
            }
        }
        let result = Stats::new(x, &labels, k).finish(x, labels, seed, starts)?;
        if best.as_ref().is_none_or(|old| result.sse < old.sse) {
            best = Some(result)
        }
    }
    let mut best = best.unwrap();
    best.starts = completed;
    Ok(best)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn relocation_matches_rebuilt_means() {
        let x: Vec<_> = (0..12).map(|i| vec![i as f64, (i % 3) as f64]).collect();
        let ids: Vec<_> = (0..12).map(|i| i % 4).collect();
        let score = |labels: Vec<usize>| {
            Stats::new(&x, &labels, 4)
                .finish(&x, labels, 0, 1)
                .unwrap()
                .sse
        };
        let s = Stats::new(&x, &ids, 4);
        for (i, &a) in ids.iter().enumerate() {
            for b in 0..4 {
                if a == b {
                    continue;
                }
                let mut trial = ids.clone();
                trial[i] = b;
                let delta = s.contribution(&x[i], b, true) - s.contribution(&x[i], a, false);
                assert!((score(trial) - score(ids.clone()) - delta).abs() < 1e-10);
            }
        }
    }
}
