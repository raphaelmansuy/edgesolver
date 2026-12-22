//! Price terminal cuts on the directed activation graph. Recover a
//! certificate of equality by entering every paid cut exactly once.
use super::{Instant, LinearProgram, MipResult, checked_optimum};
use crate::Rng;
use std::{collections::BTreeMap, time::Duration};

struct Arc {
    from: usize,
    to: usize,
    flow: usize,
    cost: u64,
}
struct Network {
    arcs: Vec<Arc>,
    into: Vec<Vec<usize>>,
    reverse: Vec<usize>,
}
struct Prices {
    value: u64,
    slack: Vec<u64>,
    cuts: Vec<Vec<usize>>,
}

impl Network {
    // Symmetric, simple graphs can be rerooted at any terminal. We
    // reconstruct in the original orientation even when pricing elsewhere.
    fn read(incoming: &[Vec<(usize, usize, u64)>]) -> Option<Self> {
        let mut arcs = vec![];
        let mut into = vec![vec![]; incoming.len()];
        let mut map = BTreeMap::new();
        for (to, row) in incoming.iter().enumerate() {
            for &(from, flow, cost) in row {
                if cost == 0 || from == to || map.insert((from, to, cost), arcs.len()).is_some() {
                    return None;
                }
                into[to].push(arcs.len());
                arcs.push(Arc {
                    from,
                    to,
                    flow,
                    cost,
                });
            }
        }
        let reverse = arcs
            .iter()
            .map(|a| map.get(&(a.to, a.from, a.cost)).copied())
            .collect::<Option<_>>()?;
        Some(Self {
            arcs,
            into,
            reverse,
        })
    }

    fn price(&self, root: usize, terminals: &[usize], end: Instant) -> Option<Prices> {
        let mut slack: Vec<_> = self.arcs.iter().map(|a| a.cost).collect();
        let mut active = vec![false; self.into.len()];
        for &v in terminals {
            active[v] = true;
        }
        let mut cuts = vec![];
        let mut value = 0;
        let mut inside = vec![0; self.into.len()];
        let mut stamp = 0;
        let mut queue = vec![];
        let mut size = 0;
        while active.iter().filter(|&&v| v).count() > 1 {
            for &t in terminals {
                if t == root || !active[t] {
                    continue;
                }
                if Instant::now() >= end {
                    return None;
                }
                stamp += 1;
                queue.clear();
                queue.push(t);
                inside[t] = stamp;
                let mut k = 0;
                // Reverse reachability through saturated arcs. The root
                // is never deactivated, so no priced set contains it.
                while k < queue.len() && active[t] {
                    let v = queue[k];
                    k += 1;
                    for &i in &self.into[v] {
                        let u = self.arcs[i].from;
                        if slack[i] == 0 && inside[u] != stamp {
                            if active[u] {
                                active[t] = false;
                                break;
                            }
                            inside[u] = stamp;
                            queue.push(u);
                        }
                    }
                }
                if !active[t] {
                    continue;
                }
                let cut: Vec<_> = queue
                    .iter()
                    .flat_map(|&v| self.into[v].iter().copied())
                    .filter(|&i| inside[self.arcs[i].from] != stamp)
                    .collect();
                let delta = cut.iter().map(|&i| slack[i]).min()?;
                for &i in &cut {
                    slack[i] -= delta;
                }
                value += delta;
                size += cut.len();
                if size > 500_000 {
                    return None;
                }
                cuts.push(cut);
            }
        }
        Some(Prices { value, slack, cuts })
    }
}

#[derive(Clone)]
struct State {
    free: Vec<bool>,
    parent: Vec<Option<usize>>,
    required: Vec<bool>,
    covered: Vec<bool>,
}
struct Match<'a> {
    graph: &'a Network,
    prices: &'a Prices,
    covers: Vec<Vec<usize>>,
    source: usize,
    end: Instant,
    left: u64,
}
impl Match<'_> {
    fn select(&self, s: &mut State, i: usize) -> Option<()> {
        let a = &self.graph.arcs[i];
        let mut v = a.from;
        while let Some(k) = s.parent[v] {
            v = self.graph.arcs[k].from;
        }
        if v == a.to {
            return None;
        }
        s.parent[a.to] = Some(i);
        s.required[a.from] = a.from != self.source && s.parent[a.from].is_none();
        s.required[a.to] = false;
        for &j in &self.graph.into[a.to] {
            s.free[j] = false;
        }
        for &k in &self.covers[i] {
            s.covered[k] = true;
            for &j in &self.prices.cuts[k] {
                s.free[j] = false;
            }
        }
        Some(())
    }
    fn find(&mut self, mut s: State, depth: usize) -> Option<State> {
        if depth > 96 || self.left == 0 {
            return None;
        }
        self.left -= 1;
        loop {
            if Instant::now() >= self.end {
                return None;
            }
            let rows = self
                .graph
                .into
                .iter()
                .zip(&s.required)
                .filter_map(|(r, &b)| b.then_some(r))
                .chain(
                    self.prices
                        .cuts
                        .iter()
                        .zip(&s.covered)
                        .filter_map(|(r, &b)| (!b).then_some(r)),
                );
            let mut width = usize::MAX;
            let mut choices = vec![];
            for row in rows {
                let count = row.iter().filter(|&&i| s.free[i]).take(width).count();
                if count == 0 {
                    return None;
                }
                if count < width {
                    width = count;
                    choices.clear();
                    choices.extend(row.iter().copied().filter(|&i| s.free[i]));
                    if width == 1 {
                        break;
                    }
                }
            }
            if choices.is_empty() {
                return Some(s);
            }
            if width == 1 {
                self.select(&mut s, choices[0])?;
                continue;
            }
            choices.sort_by_key(|&i| std::cmp::Reverse(self.covers[i].len()));
            for i in choices {
                let mut next = s.clone();
                if self.select(&mut next, i).is_some()
                    && let Some(x) = self.find(next, depth + 1)
                {
                    return Some(x);
                }
                if self.left == 0 || Instant::now() >= self.end {
                    return None;
                }
            }
            return None;
        }
    }
}

pub(super) fn solve(
    lp: &LinearProgram,
    incoming: &[Vec<(usize, usize, u64)>],
    switch: &[usize],
    source: usize,
    mut terminals: Vec<usize>,
    deadline: Option<Instant>,
    remaining: &mut u64,
) -> Option<MipResult> {
    if terminals.len() > 256 || lp.num_vars > 10000 || *remaining < 2 {
        return None;
    }
    let start = Instant::now();
    let end = start
        + deadline
            .map_or(Duration::from_millis(400), |d| {
                d.saturating_duration_since(start) / 4
            })
            .min(Duration::from_millis(400));
    let graph = Network::read(incoming)?;
    terminals.push(source);
    let mut rng = Rng(1);
    let mut best = graph.price(source, &terminals, end)?;
    for _ in 0..4 {
        rng.shuffle(&mut terminals);
        let p = graph.price(source, &terminals, end)?;
        if p.value > best.value {
            best = p
        }
    }
    // Any matching tree must use tight arcs. An undirected edge must
    // have at least one tight orientation in each equally strong pricing.
    let mut free: Vec<_> = graph
        .arcs
        .iter()
        .enumerate()
        .map(|(i, a)| a.to != source && best.slack[i] == 0)
        .collect();
    let roots = terminals.clone();
    for t in roots {
        if t == source {
            continue;
        }
        rng.shuffle(&mut terminals);
        let p = graph.price(t, &terminals, end)?;
        if p.value == best.value {
            for (i, ok) in free.iter_mut().enumerate() {
                *ok &= p.slack[i] == 0 || p.slack[graph.reverse[i]] == 0;
            }
        }
    }
    let mut covers = vec![vec![]; graph.arcs.len()];
    for (k, cut) in best.cuts.iter().enumerate() {
        for &i in cut {
            covers[i].push(k);
        }
    }
    let mut required = vec![false; incoming.len()];
    for &v in &terminals {
        required[v] = v != source;
    }
    let state = State {
        free,
        parent: vec![None; incoming.len()],
        required,
        covered: vec![false; best.cuts.len()],
    };
    let limit = (*remaining / 2).min(20000);
    let mut search = Match {
        graph: &graph,
        prices: &best,
        covers,
        source,
        end,
        left: limit,
    };
    let answer = search.find(state, 0);
    let spent = limit - search.left;
    *remaining -= spent;
    let tree = answer?;
    let mut x = vec![0.; lp.num_vars];
    for t in terminals {
        let mut v = t;
        while v != source {
            let a = &graph.arcs[tree.parent[v]?];
            x[a.flow] += lp.lc[t].abs();
            x[switch[a.flow]] = 1.;
            v = a.from;
        }
    }
    let mut result = checked_optimum(lp, x, best.value as f64)?;
    result.nodes = spent;
    Some(result)
}
