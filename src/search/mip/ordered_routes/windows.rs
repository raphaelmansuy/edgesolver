//! Price walks in a time-expanded DAG. Every feasible solution partitions
//! the customers into paths. Relax elementarity, except for immediate
//! reversals. Integer prices make the final dual evaluation independent
//! of the floating-point LP used to propose those prices.
use super::super::{LpStatus, solve_dual_simplex};
use super::{Instant, LinearProgram, MipResult};

pub(super) const SCALE: i64 = 1_000_000;
const INF: i64 = i64::MAX / 2;

pub(super) struct Windows {
    pub(super) copies: Vec<Vec<Vec<usize>>>,
    pub(super) open: Vec<usize>,
    pub(super) close: Vec<usize>,
    pub(super) start: Vec<i64>,
    pub(super) finish: Vec<i64>,
    pub(super) next: Vec<Vec<(usize, usize, i64)>>,
}

impl Windows {
    pub(super) fn detect(
        lp: &LinearProgram,
        ends: &[[Option<usize>; 2]],
        layers: &[usize],
        n: usize,
    ) -> Option<Self> {
        let mut clocks = vec![None; lp.num_cons];
        let mut duration = vec![None; lp.num_vars];
        let small = |v: f64| v.fract() == 0. && (0.0..=10000.).contains(&v);
        if !small(lp.c0) {
            return None;
        }
        // M x + time_u - time_v <= M - delta.
        for i in 0..lp.num_cons {
            let range = lp.row_ptr[i]..lp.row_ptr[i + 1];
            if range.len() != 3 || !small(lp.uc[i]) {
                continue;
            }
            let (mut arc, mut src, mut dst) = (None, None, None);
            for k in range {
                let j = lp.col_idx[k];
                match lp.row_val[k] {
                    1. => src = Some(j),
                    -1. => dst = Some(j),
                    a if a > lp.uc[i] && small(a) => arc = Some((j, (a - lp.uc[i]) as usize)),
                    _ => {}
                }
            }
            if let (Some((j, d)), Some(u), Some(v)) = (arc, src, dst)
                && let [Some(a), Some(b)] = ends[j]
            {
                for (layer, t) in [(a, u), (b, v)] {
                    if clocks[layer].replace(t).is_some_and(|old| old != t) {
                        return None;
                    }
                }
                duration[j] = Some(d);
            }
        }
        let mut open = vec![usize::MAX; n];
        let mut close = vec![0; n];
        for (i, &a) in layers.iter().enumerate() {
            if a == n {
                continue;
            }
            let t = clocks[i]?;
            if !small(lp.lx[t]) || !small(lp.ux[t]) || lp.ux[t] > 1500. || lp.lx[t] > lp.ux[t] {
                return None;
            }
            open[a] = open[a].min(lp.lx[t] as usize);
            close[a] = close[a].max(lp.ux[t] as usize);
        }
        let mut start = vec![INF; n];
        let mut finish = vec![INF; n];
        let mut copies = vec![vec![vec![]; n + 1]; n + 1];
        let mut step = vec![vec![(usize::MAX, INF); n]; n];
        for (j, &e) in ends.iter().enumerate() {
            if e == [None, None] {
                continue;
            }
            if !small(lp.c[j]) {
                return None;
            }
            let [a, b] = e.map(|v| v.map_or(n, |i| layers[i]));
            copies[a][b].push(j);
            let c = lp.c[j] as i64 * SCALE;
            match e {
                [None, Some(i)] => start[layers[i]] = start[layers[i]].min(c),
                [Some(i), None] => finish[layers[i]] = finish[layers[i]].min(c),
                [Some(i), Some(k)] => {
                    // A missing gate is safe only if the boxes themselves
                    // imply a strictly positive transit time.
                    let d = duration[j].unwrap_or_else(|| {
                        (lp.lx[clocks[k].unwrap()] - lp.ux[clocks[i].unwrap()]) as usize
                    });
                    if d == 0 {
                        return None;
                    }
                    let edge = &mut step[layers[i]][layers[k]];
                    edge.0 = edge.0.min(d);
                    edge.1 = edge.1.min(c);
                }
                _ => unreachable!(),
            }
        }
        if start.contains(&INF) || finish.contains(&INF) {
            return None;
        }
        let next = step
            .into_iter()
            .map(|row| {
                row.into_iter()
                    .enumerate()
                    .filter_map(|(j, (d, c))| (c != INF).then_some((j, d, c)))
                    .collect()
            })
            .collect();
        Some(Self {
            copies,
            open,
            close,
            start,
            finish,
            next,
        })
    }

    // Two cheapest distinct next stops suffice. At most one is forbidden
    // by the no-immediate-reversal rule. Increasing time makes this acyclic.
    fn suffixes(&self, prices: &[i64]) -> Vec<Vec<Pair>> {
        let n = self.open.len();
        let mut table = vec![vec![Pair::default(); n]; self.close.iter().max().unwrap() + 1];
        for t in (0..table.len()).rev() {
            for a in 0..n {
                if t < self.open[a] || t > self.close[a] {
                    continue;
                }
                let mut pair = Pair::default();
                pair.add((self.finish[a], n, t));
                for &(b, d, c) in &self.next[a] {
                    let at = (t + d).max(self.open[b]);
                    if at <= self.close[b] {
                        let cost = c - prices[b] + table[at][b].except(a).0;
                        pair.add((cost, b, at));
                    }
                }
                table[t][a] = pair;
            }
        }
        table
    }
    fn price(&self, prices: &[i64], table: &[Vec<Pair>]) -> Vec<(i64, Vec<usize>)> {
        let n = self.open.len();
        (0..n)
            .map(|start| {
                let mut visits = vec![0; n];
                let (mut prev, mut a, mut t) = (usize::MAX, start, self.open[start]);
                let delta = self.start[a] - prices[a] + table[t][a].except(prev).0;
                while a != n {
                    visits[a] += 1;
                    let (_, b, at) = table[t][a].except(prev);
                    (prev, a, t) = (a, b, at);
                }
                (delta, visits)
            })
            .collect()
    }

    pub(super) fn improve(&self, lp: &LinearProgram, result: &mut MipResult, end: Option<Instant>) {
        let n = self.open.len();
        let mut costs = vec![];
        let mut columns = vec![];
        let rhs = vec![1.; n];

        for j in 0..n {
            costs.push(((self.start[j] + self.finish[j]) / SCALE) as f64);
            columns.push((j, j, 1.));
        }
        let mut warm: Option<super::super::BasisState> = None;
        for _ in 0..120 {
            if end.is_some_and(|d| Instant::now() >= d) {
                break;
            }
            let m = costs.len();
            let master = LinearProgram::from_triplets(
                m,
                n,
                0.,
                costs.clone(),
                vec![0.; m],
                vec![2.; m],
                rhs.clone(),
                rhs.clone(),
                vec![false; m],
                vec![],
                columns.clone(),
            );
            let Some(sr) = solve_dual_simplex(&master, None, None, warm.as_ref(), 3000, false, end)
            else {
                break;
            };
            result.lp_iters += sr.sol.iterations as u64;
            if sr.sol.status != LpStatus::Optimal {
                break;
            }
            let scaled = |v: f64| (v.clamp(-20000., 20000.) * SCALE as f64).round() as i64;

            let prices: Vec<_> = sr.sol.y[..n].iter().copied().map(scaled).collect();
            let table = self.suffixes(&prices);
            let walks = self.price(&prices, &table);
            let low = walks.iter().map(|r| r.0).min().unwrap();
            // Each customer price is paid once. Each path costs at
            // least low on top of its prices. There are at most n paths.
            let count = if low < 0 { n } else { 1 };
            let value = prices.iter().sum::<i64>() + low * count as i64;
            // All retained arc costs are integral and omitted costs nonnegative.
            result.retain_bound(lp.c0 + (-(-value).div_euclid(SCALE)) as f64);
            if std::env::var("EDGESOLVER_TRACE_MIP").is_ok_and(|v| v == "1") {
                eprintln!(
                    "routes {} bound {} min {} prices {:?}",
                    m, value, low, prices
                );
            }
            for (delta, visits) in walks {
                if delta + 50 >= 0 {
                    continue;
                }
                let col = costs.len();

                let mut rhs = delta;
                for (j, v) in visits.into_iter().enumerate() {
                    if v != 0 {
                        columns.push((j, col, v as f64));
                        rhs += prices[j] * v as i64;
                    }
                }
                costs.push((rhs / SCALE) as f64);
            }
            warm = sr.basis.map(|b| b.with_columns(m, costs.len() - m));
            if costs.len() == m {
                if low >= 0 {
                    super::cover::recover(self, lp, &prices, &table, result, end);
                }
                break;
            }
        }
    }
}

type Move = (i64, usize, usize);
#[derive(Clone, Copy)]
pub(super) struct Pair(Move, Move);
impl Default for Pair {
    fn default() -> Self {
        let empty = (INF, usize::MAX, 0);
        Self(empty, empty)
    }
}
impl Pair {
    fn add(&mut self, m: Move) {
        if m < self.0 {
            self.1 = self.0;
            self.0 = m;
        } else if m < self.1 {
            self.1 = m;
        }
    }
    pub(super) fn except(&self, j: usize) -> Move {
        if self.0.1 == j { self.1 } else { self.0 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffix_prices_match_exhaustive_walks_including_singletons() {
        fn best(g: &Windows, p: &[i64], prev: usize, a: usize, t: usize) -> i64 {
            let mut v = g.finish[a];
            for &(b, d, c) in &g.next[a] {
                let at = (t + d).max(g.open[b]);
                if b != prev && at <= g.close[b] {
                    v = v.min(c - p[b] + best(g, p, a, b, at));
                }
            }
            v
        }
        let g = Windows {
            open: vec![0, 1, 0, 3],
            close: vec![7, 8, 9, 8],
            start: vec![1; 4],
            finish: vec![0, 2, 3, 1],
            copies: vec![],
            next: (0..4)
                .map(|a| {
                    (0..4)
                        .filter(|&b| b != a)
                        .map(|b| (b, 1 + (a * b) % 2, ((a + b) % 3) as i64))
                        .collect()
                })
                .collect(),
        };
        for p in [[1, 2, 3, 4], [-3, -4, -5, -6], [12, 0, 8, 1]] {
            let table = g.suffixes(&p);
            for (a, (v, _)) in g.price(&p, &table).into_iter().enumerate() {
                assert_eq!(
                    v,
                    g.start[a] - p[a] + best(&g, &p, usize::MAX, a, g.open[a])
                );
            }
        }
    }
}
