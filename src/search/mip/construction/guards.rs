//! Eliminate private binary switches from bounded integer disjunctions.
//! A small connected set of rows becomes a unary or pairwise cost
//! table. Minimize over the switches locally and restore them on lifting.
use super::super::{MipResult, Status};
use super::{Instant, LinearProgram, incident, row, unique_columns, valid};
use std::collections::BTreeMap;

const INF: i32 = 1 << 27;
type Terms = Vec<(usize, i64)>;
struct Side {
    terms: Terms,
    lo: i64,
    hi: i64,
}
struct Guard {
    rows: Vec<Side>,
    bits: Vec<usize>,
    options: Vec<(i32, usize)>,
}
impl Guard {
    fn best(&self, x: &[i64]) -> Option<(i32, usize)> {
        self.options.iter().copied().find(|&(_, mask)| {
            self.rows.iter().all(|r| {
                let a = r
                    .terms
                    .iter()
                    .map(|&(j, c)| {
                        let v = self
                            .bits
                            .iter()
                            .position(|&b| b == j)
                            .map_or(x[j], |i| ((mask >> i) & 1) as i64);
                        c * v
                    })
                    .sum::<i64>();
                a >= r.lo && a <= r.hi
            })
        })
    }
}

struct Group {
    cols: Vec<usize>,
    choices: Vec<Vec<i64>>,
    costs: Vec<i32>,
}
impl Group {
    fn set(&self, x: &mut [i64], k: usize) {
        for (&j, &v) in self.cols.iter().zip(&self.choices[k]) {
            x[j] = v;
        }
    }
}

struct Edge {
    a: usize,
    b: usize,
    width: usize,
    costs: Vec<i32>,
}
struct Model {
    x: Vec<i64>,
    guards: Vec<Guard>,
    groups: Vec<Group>,
    edges: Vec<Edge>,
    offset: i32,
}

fn side(v: f64) -> Option<i64> {
    if v.is_infinite() {
        return Some(v as i64);
    }
    valid(v.fract() == 0. && v.abs() <= 1e9)?;
    Some(v as i64)
}

impl Model {
    fn read(lp: &LinearProgram, end: Instant) -> Option<Self> {
        valid(
            lp.num_vars <= 50000
                && lp.num_cons <= 100000
                && lp.c0 == 0.
                && lp.is_int.iter().all(|&v| v)
                && lp.ux.iter().any(|&v| v > 1.)
                && lp.lx.iter().all(|&v| v == 0.)
                && (0..lp.num_vars).all(|j| {
                    lp.ux[j].fract() == 0.
                        && (1. ..=64.).contains(&lp.ux[j])
                        && (lp.c[j] == 0. || (lp.ux[j] == 1. && lp.c[j] == 1.))
                })
                && lp.row_val.len() <= 800000
                && unique_columns(lp),
        )?;
        let n = lp.num_vars;
        let mut low = vec![0i64; n];
        let mut high: Vec<_> = lp.ux.iter().map(|&v| v as i64).collect();
        let mut used = vec![false; lp.num_cons];
        for (i, done) in used.iter_mut().enumerate() {
            valid(lp.row_ptr[i + 1] - lp.row_ptr[i] <= 12)?;
            if lp.row_ptr[i + 1] - lp.row_ptr[i] == 1 {
                let (j, c) = row(lp, i).next()?;
                let ok = |&v: &i64| (lp.lc[i]..=lp.uc[i]).contains(&(v as f64 * c));
                valid(c.fract() == 0. && c.abs() <= 1e6)?;
                low[j] = (low[j]..=high[j]).find(ok)?;
                high[j] = (low[j]..=high[j]).rfind(ok)?;
                *done = true;
            }
        }
        let switch = |j: usize| lp.ux[j] == 1. && low[j] != high[j];
        let mut label: Vec<_> = (0..n).collect();
        let mut guards = vec![];
        for i in 0..lp.num_cons {
            if i % 256 == 0 {
                valid(Instant::now() < end)?;
            }
            if used[i] {
                continue;
            }
            let mut ids = vec![i];
            used[i] = true;
            let mut rows = vec![];
            let mut bits = vec![];
            let mut k = 0;
            while k < ids.len() {
                let r = ids[k];
                k += 1;
                let mut terms = vec![];
                let mut first = [None; 2];
                for (j, c) in row(lp, r) {
                    valid(c.fract() == 0. && c.abs() <= 1e6)?;
                    terms.push((j, c as i64));
                    if switch(j) {
                        if !bits.contains(&j) {
                            bits.push(j);
                            valid(bits.len() <= 2)?;
                            for h in incident(lp, j) {
                                if !std::mem::replace(&mut used[h], true) {
                                    ids.push(h);
                                    valid(ids.len() <= 4)?;
                                }
                            }
                        }
                    } else if low[j] != high[j] {
                        // Link the coordinates of each affine time code.
                        let p = usize::from(c < 0. && lp.lc[r] != lp.uc[r]);
                        let other = *first[p].get_or_insert(j);
                        let old = label[j];
                        let new = label[other];
                        if old != new {
                            for a in &mut label {
                                if *a == old {
                                    *a = new
                                }
                            }
                        }
                    }
                }
                rows.push(Side {
                    terms,
                    lo: side(lp.lc[r])?,
                    hi: side(lp.uc[r])?,
                });
            }
            let mut options: Vec<_> = (0..1usize << bits.len())
                .map(|mask| {
                    let fee = bits
                        .iter()
                        .enumerate()
                        .map(|(p, &j)| lp.c[j] as i32 * ((mask >> p) & 1) as i32)
                        .sum();
                    (fee, mask)
                })
                .collect();
            options.sort_unstable();
            guards.push(Guard {
                rows,
                bits,
                options,
            });
        }
        valid(guards.iter().any(|g| !g.bits.is_empty()) && Instant::now() < end)?;
        let mut groups: Vec<Group> = vec![];
        let mut by_id = BTreeMap::new();
        for j in 0..n {
            if low[j] != high[j] && !switch(j) {
                let id = *by_id.entry(label[j]).or_insert_with(|| {
                    groups.push(Group {
                        cols: vec![],
                        choices: vec![],
                        costs: vec![],
                    });
                    groups.len() - 1
                });
                groups[id].cols.push(j);
                valid(groups.len() <= 128)?;
            }
        }
        let mut local = vec![vec![]; groups.len()];
        let mut pairs = BTreeMap::<_, Vec<usize>>::new();
        let mut offset = (0..n).map(|j| lp.c[j] as i32 * low[j] as i32).sum::<i32>();
        let mut x = low.clone();
        for (k, g) in guards.iter().enumerate() {
            let mut ids = vec![];
            for &(j, _) in g.rows.iter().flat_map(|r| &r.terms) {
                if low[j] != high[j] && !switch(j) {
                    ids.push(by_id[&label[j]])
                }
            }
            ids.sort_unstable();
            ids.dedup();
            match ids.as_slice() {
                [] => offset += g.best(&x)?.0,
                &[a] => local[a].push(k),
                &[a, b] => pairs.entry((a, b)).or_default().push(k),
                _ => return None,
            }
        }
        let price = |list: &[usize], x: &[i64]| {
            list.iter()
                .try_fold(0, |s, &i| Some(s + guards[i].best(x)?.0))
        };
        valid(!groups.is_empty())?;
        let mut count = 0;
        for (g, list) in groups.iter_mut().zip(local) {
            let size = g
                .cols
                .iter()
                .try_fold(1i64, |s, &j| s.checked_mul(high[j] - low[j] + 1))?;
            valid(size <= 100000 && g.cols.len() <= 10)?;
            for mut code in 0..size {
                if code % 256 == 0 {
                    valid(Instant::now() < end)?;
                }
                for &j in &g.cols {
                    let radix = high[j] - low[j] + 1;
                    x[j] = low[j] + code % radix;
                    code /= radix;
                }
                if let Some(c) = price(&list, &x) {
                    count += 1;
                    valid(count <= 50000)?;
                    g.choices.push(g.cols.iter().map(|&j| x[j]).collect());
                    g.costs.push(c);
                }
            }
            valid(!g.costs.is_empty())?;
        }
        let mut edges = vec![];
        let mut cells = 0usize;
        for ((a, b), list) in pairs {
            let width = groups[b].costs.len();
            let size = width.checked_mul(groups[a].costs.len())?;
            cells += size;
            valid(cells <= 8_000_000 && Instant::now() < end)?;
            let mut costs = Vec::with_capacity(size);
            for u in 0..groups[a].costs.len() {
                valid(Instant::now() < end)?;
                groups[a].set(&mut x, u);
                for v in 0..width {
                    groups[b].set(&mut x, v);
                    costs.push(price(&list, &x).unwrap_or(INF));
                }
            }
            if costs.iter().any(|&c| c > 0) {
                edges.push(Edge { a, b, width, costs });
            }
        }
        Some(Self {
            x,
            guards,
            groups,
            edges,
            offset,
        })
    }
    fn lift(&self, state: &[usize]) -> Option<Vec<f64>> {
        let mut x = self.x.clone();
        for (g, &v) in self.groups.iter().zip(state) {
            g.set(&mut x, v);
        }
        for guard in &self.guards {
            let (_, mask) = guard.best(&x)?;
            for (p, &j) in guard.bits.iter().enumerate() {
                x[j] = ((mask >> p) & 1) as i64;
            }
        }
        Some(x.into_iter().map(|v| v as f64).collect())
    }
}

struct Links {
    // For each local choice, list only the nonzero interactions.
    charges: Vec<Vec<Vec<(usize, usize, i32)>>>,
}
impl Links {
    fn apply(&self, values: &mut [Vec<i32>], i: usize, v: usize, sign: i32) {
        for &(j, w, c) in &self.charges[i][v] {
            values[j][w] += sign * c;
        }
    }
}

impl Model {
    fn search(&self, end: Instant, budget: u64, rng: &mut super::Rng) -> (i32, Vec<usize>, u64) {
        let base: Vec<Vec<_>> = self.groups.iter().map(|g| g.costs.clone()).collect();
        let minima: Vec<_> = base.iter().map(|v| *v.iter().min().unwrap()).collect();
        let bound = self.offset + minima.iter().sum::<i32>() + self.conflicts(&minima, end);
        let mut values = base.clone();
        let mut state = vec![0; values.len()];
        let mut graph = Links {
            charges: values.iter().map(|v| vec![vec![]; v.len()]).collect(),
        };
        // Finite move penalties permit crossing an infeasible state. Check
        // the original hard exclusions before retaining an assignment.
        let hard = 4;
        let mut links = 0usize;
        for e in &self.edges {
            if Instant::now() >= end {
                return (bound, vec![], 0);
            }
            for (k, &fee) in e.costs.iter().enumerate() {
                if fee == 0 {
                    continue;
                }
                links += 1;
                if links > 1_000_000 {
                    return (bound, vec![], 0);
                }
                let (u, v) = (k / e.width, k % e.width);
                let cost = if fee == INF { hard } else { fee };
                graph.charges[e.a][u].push((e.b, v, cost));
                graph.charges[e.b][v].push((e.a, u, cost));
            }
        }
        let mut best = i32::MAX;
        let mut answer = vec![];
        let mut order: Vec<_> = (0..state.len()).collect();
        let mut tabu: Vec<_> = base.iter().map(|v| vec![0; v.len()]).collect();
        let mut nodes = 0;
        while nodes < budget && Instant::now() < end {
            values.clone_from(&base);
            rng.shuffle(&mut order);
            order.sort_by_key(|&j| base[j].len());
            let mut score = self.offset;
            for &i in &order {
                let v = (0..base[i].len())
                    .min_by_key(|&v| (values[i][v], rng.next()))
                    .unwrap();
                score += values[i][v];
                state[i] = v;
                graph.apply(&mut values, i, v, 1);
            }
            for _ in 0..1000 {
                if nodes >= budget || Instant::now() >= end {
                    break;
                }
                nodes += 1;
                if score < best
                    && self
                        .edges
                        .iter()
                        .all(|e| e.costs[state[e.a] * e.width + state[e.b]] != INF)
                {
                    best = score;
                    answer.clone_from(&state);
                    if best == bound {
                        return (bound, answer, nodes);
                    }
                }
                let mut pick = None;
                let mut change = i32::MAX;
                let mut ties = 0;
                for (i, &v) in state.iter().enumerate() {
                    if values[i][v] == minima[i] {
                        continue;
                    }
                    for (w, &price) in values[i].iter().enumerate() {
                        let d = price - values[i][v];
                        if w == v || d > change || (tabu[i][w] > nodes && score + d >= best) {
                            continue;
                        }
                        if d < change {
                            change = d;
                            ties = 0;
                        }
                        ties += 1;
                        if rng.index(ties) == 0 {
                            pick = Some((i, w));
                        }
                    }
                }
                let Some((i, w)) = pick else { break };
                tabu[i][state[i]] = nodes.saturating_add(3 + rng.index(11) as u64);
                graph.apply(&mut values, i, state[i], -1);
                state[i] = w;
                graph.apply(&mut values, i, w, 1);
                score += change;
            }
        }
        (bound, answer, nodes)
    }
}

impl Model {
    // Each disjoint subgraph with no zero-cost labeling adds at least
    // one integral unit above the sum of unary minima. A deleted value
    // records the groups needed to justify its lack of support.
    fn conflicts(&self, minima: &[i32], end: Instant) -> i32 {
        let mut used = 0u128;
        let mut extra = 0;
        'core: loop {
            let mut reason: Vec<Vec<u128>> = self
                .groups
                .iter()
                .enumerate()
                .map(|(i, g)| {
                    g.costs
                        .iter()
                        .map(|&v| if v == minima[i] { 0 } else { 1 << i })
                        .collect()
                })
                .collect();
            loop {
                let mut changed = false;
                for e in &self.edges {
                    if used & ((1 << e.a) | (1 << e.b)) != 0 {
                        continue;
                    }
                    if Instant::now() >= end {
                        return extra;
                    }
                    for (a, b) in [(e.a, e.b), (e.b, e.a)] {
                        for u in 0..reason[a].len() {
                            if reason[a][u] != 0 {
                                continue;
                            }
                            let mut need = (1u128 << a) | (1u128 << b);
                            for (v, &why) in reason[b].iter().enumerate() {
                                let k = if a == e.a {
                                    u * e.width + v
                                } else {
                                    v * e.width + u
                                };
                                if e.costs[k] == 0 {
                                    if why == 0 {
                                        need = 0;
                                        break;
                                    }
                                    need |= why;
                                }
                            }
                            if need != 0 {
                                reason[a][u] = need;
                                changed = true;
                            }
                        }
                        if !reason[a].contains(&0) {
                            used |= reason[a].iter().fold(0, |acc, &r| acc | r);
                            extra += 1;
                            continue 'core;
                        }
                    }
                }
                if !changed {
                    return extra;
                }
            }
        }
    }
}

pub(in crate::search::mip) fn solve(
    lp: &LinearProgram,
    deadline: Option<Instant>,
    budget: u64,
    seed: u64,
) -> Option<MipResult> {
    let end = deadline.unwrap_or_else(|| Instant::now() + std::time::Duration::from_secs(1));
    let model = Model::read(lp, end)?;
    let (bound, state, nodes) = model.search(end, budget, &mut super::Rng(seed));
    let mut r = MipResult::unknown(lp.num_vars);
    r.nodes = nodes;
    if !state.is_empty()
        && let Some(x) = model.lift(&state)
    {
        r.offer(lp, x);
    }
    r.retain_bound(bound as f64);
    if r.status == Status::Feasible && r.primal_obj == bound as f64 && r.violation == 0. {
        r.status = Status::Optimal;
    }
    Some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disjoint_conflicts_and_shared_endpoints() {
        // Each coordinate is free at zero and costs one to make positive.
        // Each edge requires unequal endpoint labels. Compare the
        // relaxation against exhaustive label enumeration.
        for edges in [
            vec![(0, 1), (2, 3)],
            vec![(0, 1), (1, 2), (1, 3)],
            vec![(0, 1), (1, 2), (0, 2)],
        ] {
            let mut text = String::from("Min p0 + p1 + p2 + p3\nSubject To\n");
            for i in 0..4 {
                text.push_str(&format!(" x{i} - 2 p{i} <= 0\n"));
            }
            for &(i, j) in &edges {
                text.push_str(&format!(
                    " x{i} - x{j} + 4 b{i}{j} <= 3\n - x{i} + x{j} - 4 b{i}{j} <= -1\n"
                ));
            }
            text.push_str("Bounds\n x0 <= 2\n x1 <= 2\n x2 <= 2\n x3 <= 2\nGeneral x0 x1 x2 x3\nBinary p0 p1 p2 p3");
            for &(i, j) in &edges {
                text.push_str(&format!(" b{i}{j}"));
            }
            text.push_str("\nEnd");
            let lp = crate::lp_fmt::parse(&text).unwrap().lp;
            // Different neighboring labels are required, so a triangle
            // needs all three labels, two of them nonzero.
            let optimum = (0..81)
                .filter_map(|code| {
                    let x = [1, 3, 9, 27].map(|d| code / d % 3);
                    edges
                        .iter()
                        .all(|&(i, j)| x[i] != x[j])
                        .then(|| x.iter().filter(|&&v| v != 0).count())
                })
                .min()
                .unwrap() as f64;
            let r = solve(&lp, None, 500, 5).unwrap();
            assert!(r.dual_bound <= optimum && r.nodes <= 500);
            assert_eq!(r.primal_obj, optimum);
            assert_eq!(r.dual_bound, if edges.len() == 2 { 2. } else { 1. });
            assert_eq!(r.status == Status::Optimal, r.dual_bound == optimum);
            let partial = solve(&lp, None, 0, 7).unwrap();
            assert_eq!(partial.status, Status::Unknown);
            assert!(partial.dual_bound <= optimum);
        }
    }

    #[test]
    fn unsupported_coefficients_reject_the_projection() {
        let lp = crate::lp_fmt::parse(
            "Min p\nSubject To\n x - 0.5 p <= 1\nBounds\n x <= 3\nGeneral x\nBinary p\nEnd",
        )
        .unwrap()
        .lp;
        assert!(solve(&lp, None, 100, 0).is_none());
    }
}
