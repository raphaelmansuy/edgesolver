//! A unit flow in a DAG decomposes into paths. Assignment rows add
//! one visit per group. Generate path columns for that small master,
//! then evaluate its prices on the full matrix before reporting a bound.
use super::{Instant, LinearProgram, Proposal, incident, row, valid};
use std::collections::HashSet;

struct Arc {
    col: usize,
    to: usize,
}
struct Graph {
    arcs: Vec<Vec<Arc>>,
    group: Vec<usize>,
    rows: Vec<usize>,
    order: Vec<usize>,
    source: usize,
    sink: usize,
}

impl Graph {
    fn read(lp: &LinearProgram) -> Option<Self> {
        valid(
            lp.num_vars > lp.num_cons
                && lp.num_cons <= 50000
                && lp.lc == lp.uc
                && lp.is_int.iter().all(|&v| v)
                && lp.lx.iter().all(|&v| v == 0.)
                && lp.ux.iter().all(|&v| v == 1.),
        )?;
        let mut sink = None;
        let mut units = vec![];
        for (i, &b) in lp.lc.iter().enumerate() {
            match b {
                -1. if sink.is_none() => sink = Some(i),
                1. => units.push(i),
                0. => (),
                _ => return None,
            }
        }
        let sink = sink?;
        valid((3..=64).contains(&units.len()))?;
        let mut source = None;
        let mut rows = vec![];
        let mut tag = vec![None; lp.num_cons];
        for i in units {
            // The source sends flow into more than one assignment group.
            let mut heads = HashSet::new();
            for (j, v) in row(lp, i) {
                valid(v == 1.)?;
                for k in incident(lp, j).filter(|&k| k != i && lp.lc[k] == 1.) {
                    heads.insert(k);
                }
            }
            if heads.len() > 1 {
                valid(source.replace(i).is_none())?;
            } else {
                tag[i] = Some(rows.len());
                rows.push(i);
            }
        }
        let source = source?;
        let m = lp.num_cons;
        let mut arcs: Vec<Vec<Arc>> = (0..m).map(|_| vec![]).collect();
        let mut indeg = vec![0; m];
        let mut group = vec![rows.len(); m];
        for j in 0..lp.num_vars {
            let (mut tail, mut head, mut label) = (None, None, None);
            for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                let i = lp.row_idx[k];
                let v = lp.col_val[k];
                if let Some(g) = tag[i] {
                    valid(v == 1. && label.replace(g).is_none())?
                } else if v == 1. {
                    valid(tail.replace(i).is_none())?
                } else {
                    valid(v == -1. && head.replace(i).is_none())?
                }
            }
            let (from, to) = (tail?, head?);
            valid(from != sink && to != source)?;
            if to == sink {
                valid(label.is_none())?
            } else {
                let g = label?;
                valid(group[to] == rows.len() || group[to] == g)?;
                group[to] = g;
            }
            arcs[from].push(Arc { col: j, to });
            indeg[to] += 1;
        }
        let mut order = vec![source];
        let mut next = 0;
        while next < order.len() {
            let u = order[next];
            next += 1;
            if u != sink {
                valid(!arcs[u].is_empty())?
            }
            for a in &arcs[u] {
                indeg[a.to] -= 1;
                if indeg[a.to] == 0 {
                    order.push(a.to)
                }
            }
        }
        valid(order.len() == m - rows.len() && order.last() == Some(&sink))?;
        Some(Self {
            arcs,
            group,
            rows,
            order,
            source,
            sink,
        })
    }

    // Identity artificial columns give a feasible starting basis. This
    // tiny tableau proposes multipliers only. Neither a basis solution
    // nor a reduced master objective is used to prune the original MILP.
    fn price(&self, lp: &LinearProgram, end: Instant) -> (Vec<f64>, u64) {
        let n = self.rows.len() + 1;
        let mut tab = vec![vec![0.; n + 1]; n];
        let mut y = vec![0.; lp.num_cons];
        let mut best = y.clone();
        let mut bound = f64::NEG_INFINITY;
        let mut choice = vec![0; lp.num_cons];
        let mut cost = vec![lp.c.iter().fold(1f64, |z, v| z.max(v.abs())) * n as f64; n];
        for (k, r) in tab.iter_mut().enumerate() {
            r[k] = 1.;
            r[n] = 1.
        }
        let mut iters = 0;
        let mut pool: Vec<(Vec<f64>, f64)> = Vec::new();
        for _ in 0..20000 {
            if Instant::now() >= end {
                break;
            }
            iters += 1;
            let mut price = vec![0.; n];
            for (r, &c) in tab.iter().zip(&cost) {
                for (p, &v) in price.iter_mut().zip(r) {
                    *p += v * c
                }
            }
            if !price.iter().all(|p| p.is_finite()) {
                break;
            }
            // Re-optimize the small restricted master before paying for another
            // full graph scan. A previously displaced path may improve again.
            let entering = pool
                .iter()
                .enumerate()
                .map(|(i, (path, c))| {
                    let rc = path.iter().zip(&price).fold(*c, |z, (a, p)| z - a * p);
                    (i, rc)
                })
                .filter(|&(_, rc)| rc < -1e-7)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let (path, obj) = if let Some((i, _)) = entering {
                pool[i].clone()
            } else {
                for (&i, &p) in self.rows.iter().zip(&price) {
                    y[i] = p
                }
                let intercept = price[n - 1];
                price[n - 1] = 0.;
                self.distances(lp, &price, &mut y, &mut choice);
                let value = y[self.source] + price.iter().sum::<f64>();
                if value > bound {
                    bound = value;
                    best.copy_from_slice(&y)
                }
                if y[self.source] >= intercept - 1e-9 {
                    break;
                }
                let mut u = self.source;
                let mut path = vec![0.; n];
                let mut obj = 0.;
                while u != self.sink {
                    let a = &self.arcs[u][choice[u]];
                    obj += lp.c[a.col];
                    u = a.to;
                    path[self.group[u]] += 1.;
                }
                if pool.len() < 1000 {
                    pool.push((path.clone(), obj));
                }
                (path, obj)
            };
            let col: Vec<f64> = tab
                .iter()
                .map(|r| r.iter().zip(&path).map(|(a, b)| a * b).sum())
                .collect();
            let Some(pivot) = (0..n).filter(|&i| col[i] > 1e-8).min_by(|&i, &j| {
                (tab[i][n].max(0.) / col[i])
                    .total_cmp(&(tab[j][n].max(0.) / col[j]))
                    .then_with(|| col[j].total_cmp(&col[i]))
            }) else {
                break;
            };
            cost[pivot] = obj;
            for v in &mut tab[pivot] {
                *v /= col[pivot]
            }
            let direction = tab[pivot].clone();
            for (i, r) in tab.iter_mut().enumerate() {
                if i != pivot {
                    for (v, a) in r.iter_mut().zip(&direction) {
                        *v -= col[i] * a
                    }
                }
            }
        }
        (best, iters)
    }

    fn distances(&self, lp: &LinearProgram, price: &[f64], y: &mut [f64], choice: &mut [usize]) {
        y[self.sink] = 0.;
        for &u in self.order.iter().rev().skip(1) {
            let mut d = f64::INFINITY;
            for (k, a) in self.arcs[u].iter().enumerate() {
                let z = lp.c[a.col] - price[self.group[a.to]] + y[a.to];
                if z < d {
                    d = z;
                    choice[u] = k
                }
            }
            y[u] = d;
        }
    }

    // Reverse all transitions. Charging each group upon entering it
    // leaves complete path costs unchanged, but changes which prefixes
    // survive truncation. Only the forward potentials feed the bound.
    fn reverse(&mut self, lp: &LinearProgram, y: &mut [f64]) {
        let mut arcs: Vec<Vec<Arc>> = (0..self.arcs.len()).map(|_| vec![]).collect();
        for (u, out) in self.arcs.iter().enumerate() {
            for a in out {
                arcs[a.to].push(Arc { to: u, col: a.col });
            }
        }
        self.arcs = arcs;
        self.order.reverse();
        std::mem::swap(&mut self.source, &mut self.sink);
        let mut price: Vec<_> = self.rows.iter().map(|&i| y[i]).collect();
        price.push(0.);
        self.distances(lp, &price, y, &mut vec![0; lp.num_cons]);
    }

    fn search(
        &self,
        lp: &LinearProgram,
        y: &[f64],
        width: usize,
        diverse: bool,
        end: Instant,
    ) -> Option<Vec<f64>> {
        struct State {
            u: usize,
            mask: u64,
            cost: f64,
            prev: usize,
            col: usize,
        }
        let mut pool = vec![State {
            u: self.source,
            mask: 0,
            cost: 0.,
            prev: 0,
            col: 0,
        }];
        let mut layer = 0..1;
        let mut seen = HashSet::new();
        for d in 0..=self.rows.len() {
            let mut options = vec![];
            for prev in layer {
                let s = &pool[prev];
                if Instant::now() >= end {
                    return None;
                }
                for a in &self.arcs[s.u] {
                    if (a.to == self.sink) != (d == self.rows.len()) {
                        continue;
                    }
                    let g = self.group[a.to];
                    let bit = 1u64 << g;
                    if s.mask & bit != 0 {
                        continue;
                    }
                    let p = if a.to == self.sink {
                        0.
                    } else {
                        y[self.rows[g]]
                    };
                    let cost = s.cost + lp.c[a.col] - p + y[a.to] - y[s.u];
                    options.push(State {
                        u: a.to,
                        mask: s.mask | bit,
                        cost,
                        prev,
                        col: a.col,
                    });
                    if options.len() > 500_000 {
                        return None;
                    }
                }
            }
            options.sort_unstable_by(|a, b| a.cost.total_cmp(&b.cost));
            let start = pool.len();
            seen.clear();
            // Keep a share of the beam available for other terminal groups.
            let mut counts = vec![0; self.rows.len() + 1];
            let cap = if diverse {
                width.div_ceil(self.rows.len())
            } else {
                width
            };
            for s in options {
                let count = &mut counts[self.group[s.u]];
                if *count < cap && seen.insert((s.u, s.mask)) {
                    *count += 1;
                    pool.push(s);
                    if pool.len() == start + width {
                        break;
                    }
                }
            }
            if pool.len() == start {
                return None;
            }
            layer = start..pool.len();
        }
        let mut k = layer.start;
        let mut x = vec![0.; lp.num_vars];
        while k != 0 {
            x[pool[k].col] = 1.;
            k = pool[k].prev
        }
        Some(x)
    }
}

pub(super) fn build(lp: &LinearProgram, end: Instant) -> Option<Proposal> {
    let mut g = Graph::read(lp)?;
    let now = Instant::now();
    let (mut prices, iters) = g.price(lp, now + end.saturating_duration_since(now) / 2);
    let bound = lp.safe_dual_bound(&prices, &lp.lx, &lp.ux);
    let mut point = None;
    let mut best = f64::INFINITY;
    for (width, reverse) in [(64, false), (2048, false), (16384, false), (4096, true)] {
        if Instant::now() >= end {
            break;
        }
        if reverse {
            g.reverse(lp, &mut prices);
        }
        if let Some(x) = g.search(lp, &prices, width, width >= 4096, end) {
            let cost = lp.c.iter().zip(&x).map(|(c, v)| c * v).sum::<f64>();
            if cost < best {
                best = cost;
                point = Some(x)
            }
        }
    }
    Some(Proposal {
        point,
        bound,
        iters,
    })
}

#[test]
fn path_prices_and_both_search_directions_agree_with_enumeration() {
    use super::super::eval_primal;
    let text = "Min 2 a + 4 b + 5 c + 3 d + e + 2 f + g + h + 4 i + 5 j
Subject To
 a + b + c + d = 1
 - a + e + g = 0
 - b + f + h = 0
 - c - f + i = 0
 - d - e + j = 0
 - g - h - i - j = -1
 a + c + f = 1
 b + d + e = 1
Binary a b c d e f g h i j
End";
    for cost in [-9., 0., 3., 12.] {
        let mut lp = crate::lp_fmt::parse(text).unwrap().lp;
        lp.c[0] = cost;
        let exact = (0..1usize << lp.num_vars)
            .filter_map(|mask| {
                let x: Vec<_> = (0..lp.num_vars).map(|j| ((mask >> j) & 1) as f64).collect();
                let (err, z) = eval_primal(&lp, &x);
                (err == 0.).then_some(z)
            })
            .reduce(f64::min)
            .unwrap();
        let end = Instant::now() + std::time::Duration::from_secs(1);
        let mut g = Graph::read(&lp).unwrap();
        let (mut y, _) = g.price(&lp, end);
        let b = lp.safe_dual_bound(&y, &lp.lx, &lp.ux);
        assert!(b.is_finite() && b <= exact);
        for reverse in [false, true] {
            if reverse {
                g.reverse(&lp, &mut y);
            }
            let x = g.search(&lp, &y, 64, reverse, end).unwrap();
            assert_eq!(eval_primal(&lp, &x), (0., exact));
        }
        lp.ux[0] = 2.;
        assert!(Graph::read(&lp).is_none());
    }
    // Redirect the later visits to form a cycle. All labels still agree.
    let cyclic = text
        .replace("- a + e", "- a - f + e")
        .replace("- b + f", "- b - e + f")
        .replace("- c - f", "- c")
        .replace("- d - e", "- d");
    assert!(Graph::read(&crate::lp_fmt::parse(&cyclic).unwrap().lp).is_none());
}
