//! Uncapacitated p-median on OR-Library graph files.
use crate::{Result, Rng, Status};
use serde::Serialize;

#[derive(Debug)]
pub struct Graph {
    pub(crate) d: Vec<Vec<i64>>,
    pub(crate) p: usize,
}
#[derive(Debug, Serialize)]
pub struct Location {
    pub status: Status,
    pub cost: i64,
    pub sites: Vec<usize>,
    pub assignments: Vec<usize>,
    pub seed: u64,
    pub starts: usize,
    pub swaps: usize,
}
fn close_small(d: &mut [u16], n: usize) {
    let mut via = vec![0; n];
    for k in 0..n {
        via.copy_from_slice(&d[k * n..(k + 1) * n]);
        for row in d.chunks_exact_mut(n) {
            let head = row[k];
            if head != u16::MAX {
                for (x, &tail) in row.iter_mut().zip(&via) {
                    *x = (*x).min(head.saturating_add(tail));
                }
            }
        }
    }
}

impl Graph {
    /// Parallel edges use the last entry in file order, as specified by OR-Library.
    pub fn parse(input: &str) -> Result<Self> {
        Self::parse_with(input, |d, n| {
            close_small(d, n);
            Ok(())
        })
    }

    /// Supply a shortest-path backend for graphs with 16-bit edge lengths.
    /// The backend must compute the all-pairs min-plus closure in place,
    /// using saturated addition with u16::MAX as infinity. If any distances
    /// saturate, recompute from the input using the wide CPU path.
    pub fn parse_with(
        input: &str,
        closure: impl FnOnce(&mut [u16], usize) -> Result<()>,
    ) -> Result<Self> {
        let mut tokens = input.split_whitespace();
        let mut read = || {
            tokens
                .next()
                .ok_or("missing graph field")?
                .parse::<usize>()
                .map_err(|_| "invalid graph field")
        };
        let (n, m, p) = (read()?, read()?, read()?);
        if !(1..=2000).contains(&n) || !(1..=n).contains(&p) {
            return Err("expected 1 <= p <= n <= 2000".into());
        }
        const INF: i64 = i64::MAX / 4;
        let mut d = vec![vec![INF; n]; n];
        for (i, row) in d.iter_mut().enumerate() {
            row[i] = 0
        }
        for _ in 0..m {
            let (a, b, w) = (read()?, read()?, read()?);
            if !(1..=n).contains(&a) || !(1..=n).contains(&b) || a == b || w > 1_000_000_000 {
                return Err("invalid edge".into());
            }
            d[a - 1][b - 1] = w as i64;
            d[b - 1][a - 1] = w as i64;
        }
        if tokens.next().is_some() {
            return Err("trailing graph fields".into());
        }
        if d.iter().flatten().all(|&x| x == INF || x < u16::MAX as i64) {
            let mut compact: Vec<_> = d.iter().flatten().map(|&x| x as u16).collect();
            closure(&mut compact, n)?;
            if !compact.contains(&u16::MAX) {
                for (cell, v) in d.iter_mut().flatten().zip(compact) {
                    *cell = i64::from(v)
                }
                return Ok(Self { d, p });
            }
        }
        let mut via = vec![0; n];
        for k in 0..n {
            via.copy_from_slice(&d[k]);
            for row in &mut d {
                let first = row[k];
                if first == INF {
                    continue;
                }
                for (x, &last) in row.iter_mut().zip(&via) {
                    *x = (*x).min(first + last)
                }
            }
        }
        if d[0].contains(&INF) {
            return Err("disconnected graph".into());
        }
        Ok(Self { d, p })
    }
    // Pre-sort clients' sites once. Once the second open site is
    // reached, every remaining opening contributes only the removal cost.
    fn exchange(
        &self,
        rank: &[u32],
        open: &[usize],
        remove: &mut [i64],
        base: &mut [i64],
        correction: &mut [i64],
    ) {
        remove.fill(0);
        base.fill(0);
        correction.fill(0);
        let n = open.len();
        for (row, sites) in self.d.iter().zip(rank.chunks_exact(n)) {
            let mut chosen = sites
                .iter()
                .map(|&s| s as usize)
                .filter(|&s| open[s] != usize::MAX);
            let first = chosen.next().unwrap();
            let a = row[first];
            let b = chosen
                .next()
                .map_or_else(|| row[sites[n - 1] as usize], |s| row[s]);
            let slot = open[first];
            remove[slot] += b - a;
            for &site in sites {
                let s = site as usize;
                let t = row[s];
                if t >= b {
                    break;
                }
                if s == first {
                    continue;
                }
                base[s] += t.min(a) - a;
                correction[s * self.p + slot] += t.max(a) - b;
            }
        }
    }

    fn assign(&self, sites: &[usize]) -> (i64, Vec<usize>) {
        let mut cost = 0;
        let clients = self
            .d
            .iter()
            .map(|row| {
                let j = *sites.iter().min_by_key(|&&j| row[j]).unwrap();
                cost += row[j];
                j + 1
            })
            .collect();
        (cost, clients)
    }
    /// Multistart steepest one-exchange descent. Public site labels are one-based.
    pub fn solve(&self, seed: u64, starts: usize) -> Result<Location> {
        self.solve_until(seed, starts, || false)
    }
    pub(crate) fn solve_until(
        &self,
        seed: u64,
        starts: usize,
        expired: impl Fn() -> bool,
    ) -> Result<Location> {
        if starts == 0 {
            return Err("starts must be positive".into());
        }
        let mut rng = Rng(seed);
        let mut order: Vec<_> = (0..self.d.len()).collect();
        let mut best = i64::MAX;
        let mut sites = vec![];
        let mut swaps = 0;
        let n = self.d.len();
        let mut rank = Vec::with_capacity(n * n);
        for row in &self.d {
            rank.extend(0..n as u32);
            let start = rank.len() - n;
            rank[start..].sort_unstable_by_key(|&s| row[s as usize]);
        }
        let mut open = vec![usize::MAX; n];
        let mut remove = vec![0; self.p];
        let mut base = vec![0; n];
        let mut correction = vec![0; n * self.p];
        let mut completed = 0;
        for _ in 0..starts {
            if completed > 0 && expired() {
                break;
            }
            completed += 1;
            rng.shuffle(&mut order);
            let mut cost = self.assign(&order[..self.p]).0;
            loop {
                open.fill(usize::MAX);
                for (slot, &s) in order[..self.p].iter().enumerate() {
                    open[s] = slot
                }
                self.exchange(&rank, &open, &mut remove, &mut base, &mut correction);
                let mut choice = (0, 0, 0);
                for (i, &j) in order.iter().enumerate().skip(self.p) {
                    for (s, &loss) in remove.iter().enumerate() {
                        let d = base[j] + loss + correction[j * self.p + s];
                        if d < choice.0 {
                            choice = (d, i, s)
                        }
                    }
                }
                if choice.0 == 0 || expired() {
                    break;
                }
                order.swap(choice.1, choice.2);
                cost += choice.0;
                swaps += 1;
            }
            if cost < best {
                best = cost;
                sites = order[..self.p].to_vec()
            }
        }
        sites.sort_unstable();
        let (cost, assignments) = self.assign(&sites);
        if cost != best {
            return Err("exchange verification failed".into());
        }
        for j in &mut sites {
            *j += 1
        }
        Ok(Location {
            status: Status::Feasible,
            cost,
            sites,
            assignments,
            seed,
            starts: completed,
            swaps,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_swap_matches_reassignment() {
        let mut rng = Rng(123);
        for n in 2..14 {
            let mut ids: Vec<_> = (0..n).collect();
            for p in 1..n {
                rng.shuffle(&mut ids);
                let g = Graph {
                    p,
                    d: (0..n)
                        .map(|_| (0..n).map(|_| rng.index(5) as i64).collect())
                        .collect(),
                };
                let sites = &ids[..p];
                let before = g.assign(sites).0;
                let mut open = vec![usize::MAX; n];
                for (slot, &s) in sites.iter().enumerate() {
                    open[s] = slot
                }
                let mut rank = vec![];
                for row in &g.d {
                    let mut a: Vec<_> = (0..n).collect();
                    a.sort_unstable_by_key(|&s| row[s]);
                    rank.extend(a.into_iter().map(|s| s as u32));
                }
                let (mut remove, mut base, mut correction) =
                    (vec![0; p], vec![0; n], vec![0; n * p]);
                g.exchange(&rank, &open, &mut remove, &mut base, &mut correction);
                for &j in &ids[p..] {
                    for s in 0..p {
                        let mut v = sites.to_vec();
                        v[s] = j;
                        assert_eq!(
                            g.assign(&v).0 - before,
                            base[j] + remove[s] + correction[j * p + s]
                        )
                    }
                }
            }
        }
    }
}
