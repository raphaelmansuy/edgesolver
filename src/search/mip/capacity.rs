//! Project a shared-capacity network onto equipment counts and one
//! routing-cost epigraph per commodity. Only the dual of this relaxation
//! is used. All coefficients derived below are small exact integers.
use super::{LinearProgram, LinearRow, MipResult, Status};
use crate::time::Instant;
use std::collections::HashMap;

mod paths;

struct Arc {
    tail: usize,
    head: usize,
    cost: i64,
    // (column in the projected problem, units of capacity)
    units: Vec<(usize, i64)>,
}
struct Demand {
    source: usize,
    sink: usize,
    amount: i64,
    flow: Vec<usize>,
}
pub(super) struct Design {
    arcs: Vec<Arc>,
    demands: Vec<Demand>,
    adj: Vec<u32>,
    master: LinearProgram,
    equipment: Vec<usize>,
}

fn small(v: f64) -> bool {
    (1.0..=10000.).contains(&v) && v.fract() == 0.
}

impl Design {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        // Dropped columns and deleted flow cycles must have nonnegative cost.
        if lp.num_vars > 12000
            || lp.num_cons > 5000
            || lp.lx.iter().chain(&lp.c).any(|&v| v < 0. || !v.is_finite())
        {
            return None;
        }
        let mut arcs = vec![];
        let mut ids = vec![None; lp.num_vars];
        let mut equipment = vec![];
        let mut loads = vec![];
        let mut used = vec![false; lp.num_vars];
        for i in 0..lp.num_cons {
            let row = lp.row_ptr[i]..lp.row_ptr[i + 1];
            if lp.uc[i] != 0. || lp.lc[i].is_finite() || !(4..=144).contains(&row.len()) {
                continue;
            }
            let mut flow = vec![];
            let mut units = vec![];
            for k in row {
                let j = lp.col_idx[k];
                let a = lp.row_val[k];
                if a == 1. {
                    flow.push(j);
                } else if lp.is_int[j] && small(-a) && small(lp.c[j]) && lp.ux[j].is_finite() {
                    units.push((j, -a as i64));
                } else {
                    flow.clear();
                    break;
                }
            }
            if !(2..=128).contains(&flow.len()) || !(2..=16).contains(&units.len()) {
                continue;
            }
            let c = lp.c[flow[0]];
            if !(small(c) || c == 0.) || arcs.len() >= 96 {
                return None;
            }
            for &j in &flow {
                if used[j] || lp.c[j] != c {
                    return None;
                }
                used[j] = true;
                ids[j] = Some(arcs.len());
            }
            for (j, _) in &mut units {
                if used[*j] {
                    return None;
                }
                used[*j] = true;
                equipment.push(*j);
                *j = equipment.len() - 1;
            }
            loads.push(flow);
            arcs.push(Arc {
                tail: usize::MAX,
                head: usize::MAX,
                cost: c as i64,
                units,
            });
        }
        let first = loads.first()?;
        if loads.iter().any(|v| v.len() != first.len()) || equipment.len() > 512 {
            return None;
        }
        // A row's signed set of incident links identifies its physical vertex
        // across commodities, independently of row and column permutations.
        let mut vertices = HashMap::new();
        let mut node = vec![0; lp.num_cons];
        let mut ends = vec![[None; 2]; lp.num_vars];
        for (i, vertex) in node.iter_mut().enumerate() {
            let row = lp.row_ptr[i]..lp.row_ptr[i + 1];
            if lp.lc[i] != lp.uc[i]
                || row.is_empty()
                || !row
                    .clone()
                    .all(|k| ids[lp.col_idx[k]].is_some() && lp.row_val[k].abs() == 1.)
            {
                continue;
            }
            let mut key = vec![];
            for k in row {
                let j = lp.col_idx[k];
                let side = usize::from(lp.row_val[k] > 0.);
                if ends[j][side].replace(i).is_some() {
                    return None;
                }
                key.push((ids[j]?, side));
            }
            key.sort_unstable();
            let next = vertices.len();
            *vertex = *vertices.entry(key).or_insert(next);
        }
        let n = vertices.len();
        if !(2..=20).contains(&n) {
            return None;
        }
        let mut adj = vec![0u32; n];
        for (arc, flows) in arcs.iter_mut().zip(&loads) {
            arc.tail = node[ends[flows[0]][0]?];
            arc.head = node[ends[flows[0]][1]?];
            if arc.tail == arc.head {
                return None;
            }
            adj[arc.tail] |= 1 << arc.head;
            adj[arc.head] |= 1 << arc.tail;
            for &j in flows {
                if node[ends[j][0]?] != arc.tail || node[ends[j][1]?] != arc.head {
                    return None;
                }
            }
        }
        // Traverse actual flow incidences, requiring one source, one sink
        // and exactly one copy of each directed arc per commodity.
        let mut demands = vec![];
        let mut seen = vec![false; lp.num_cons];
        for &j in first {
            let mut stack = vec![ends[j][0]?];
            let mut visited = 0u32;
            let mut flow = vec![usize::MAX; arcs.len()];
            let mut source = None;
            let mut sink = None;
            while let Some(i) = stack.pop() {
                if seen[i] {
                    continue;
                }
                seen[i] = true;
                if visited & (1 << node[i]) != 0 {
                    return None;
                }
                visited |= 1 << node[i];
                let b = lp.lc[i];
                if b != 0. {
                    if !small(b.abs()) {
                        return None;
                    }
                    let endpoint = if b < 0. { &mut source } else { &mut sink };
                    if endpoint.replace(i).is_some() {
                        return None;
                    }
                }
                for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                    if lp.row_val[k] < 0. {
                        let j = lp.col_idx[k];
                        let col = &mut flow[ids[j]?];
                        if *col != usize::MAX {
                            return None;
                        }
                        *col = j;
                    }
                    stack.push(ends[lp.col_idx[k]][usize::from(lp.row_val[k] < 0.)]?);
                }
            }
            let (s, t) = (source?, sink?);
            if flow.contains(&usize::MAX)
                || visited.count_ones() as usize != n
                || lp.lc[s] != -lp.lc[t]
            {
                return None;
            }
            demands.push(Demand {
                flow,
                source: node[s],
                sink: node[t],
                amount: lp.lc[t] as i64,
            });
        }
        if demands.iter().map(|d| d.amount).sum::<i64>() > 10000 {
            return None;
        }
        let max_cost = arcs.iter().map(|a| a.cost).max()?;
        let mut c: Vec<_> = equipment.iter().map(|&j| lp.c[j]).collect();
        let mut ux: Vec<_> = equipment.iter().map(|&j| lp.ux[j]).collect();
        for d in &demands {
            c.push(1.);
            // Simple paths have at most n-1 edges. Removing circulations
            // preserves balances, relaxes capacities and cannot increase cost.
            ux.push(((n as i64 - 1) * max_cost * d.amount) as f64);
        }
        let m = c.len();
        let master = LinearProgram::from_triplets(
            m,
            0,
            lp.c0,
            c,
            vec![0.; m],
            ux,
            vec![],
            vec![],
            vec![false; m],
            vec![],
            vec![],
        );
        Some(Self {
            arcs,
            demands,
            adj,
            master,
            equipment,
        })
    }

    fn connected(&self, set: u32) -> bool {
        let mut seen = 0;
        let mut todo = set & set.wrapping_neg();
        while todo != 0 {
            let i = todo.trailing_zeros() as usize;
            seen |= 1 << i;
            todo = (todo | self.adj[i]) & set & !seen;
        }
        seen == set
    }

    fn covers(&self, end: Option<Instant>) -> Vec<LinearRow> {
        let mut rows = vec![];
        let all = (1u32 << self.adj.len()) - 1;
        for shore in 1..=all / 2 {
            if rows.len() >= 4096 || (shore % 1024 == 0 && end.is_some_and(|d| Instant::now() >= d))
            {
                break;
            }
            if !self.connected(shore) || !self.connected(all ^ shore) {
                continue;
            }
            for set in [shore, all ^ shore] {
                let crosses = |u: usize, v: usize| set & (1 << u) == 0 && set & (1 << v) != 0;
                let d: i64 = self
                    .demands
                    .iter()
                    .filter(|a| crosses(a.source, a.sink))
                    .map(|a| a.amount)
                    .sum();
                if d == 0 {
                    continue;
                }
                let gates: Vec<_> = self
                    .arcs
                    .iter()
                    .filter(|a| crosses(a.tail, a.head))
                    .flat_map(|a| a.units.iter().copied())
                    .collect();
                if gates.is_empty() {
                    continue;
                }
                rounding(&gates, d, &mut rows);
                // Unbounded integer covering DP on crossing equipment.
                // Ignoring availability limits only relaxes the subproblem.
                let price = equipment_cost(&gates, &self.master.c, d as usize);
                rows.push((
                    gates.iter().map(|&(j, _)| (j, self.master.c[j])).collect(),
                    price[d as usize].0 as f64,
                    f64::INFINITY,
                ));
            }
        }
        rows
    }
    // Shortest residual paths choose potentials p. For any p, summing
    // flow balances gives sum (p_head - p_tail) x = demand * (p_t-p_s).
    // Each positive excess over arc cost is priced at the implied bound
    // x <= sum min(demand, capacity_j) y_j. The potentials need not be
    // optimal, so even incomplete or degenerate path searches yield cuts.
    fn route(&self, k: usize, x: &[f64]) -> LinearRow {
        let d = &self.demands[k];
        let n = self.adj.len();
        let mut flow = vec![0.; self.arcs.len()];
        let cap: Vec<f64> = self
            .arcs
            .iter()
            .map(|a| {
                a.units
                    .iter()
                    .map(|&(j, c)| x[j] * c.min(d.amount) as f64)
                    .sum()
            })
            .collect();
        let mut left = d.amount as f64;
        let inf = 1_000_000;
        let mut p = vec![inf; n];
        for _ in 0..=self.arcs.len() {
            p.fill(inf);
            p[d.source] = 0;
            let mut pred = vec![None; n];
            for _ in 1..n {
                let mut change = false;
                for (i, a) in self.arcs.iter().enumerate() {
                    for (u, v, c, res, sign) in [
                        (a.tail, a.head, a.cost, cap[i] - flow[i], 1.),
                        (a.head, a.tail, -a.cost, flow[i], -1.),
                    ] {
                        if res > 1e-8 && p[u] < inf && p[u] + c < p[v] {
                            change = true;
                            p[v] = p[u] + c;
                            pred[v] = Some((u, i, sign, res));
                        }
                    }
                }
                if !change {
                    break;
                }
            }
            let mut path = vec![];
            let mut v = d.sink;
            let mut amt = left;
            while v != d.source && path.len() < n {
                let Some((u, i, sign, res)) = pred[v] else {
                    break;
                };
                path.push((i, sign));
                amt = amt.min(res);
                v = u;
            }
            if v != d.source || amt >= left - 1e-8 {
                break;
            }
            left -= amt;
            for (i, sign) in path {
                flow[i] += sign * amt;
            }
        }
        let mut terms = vec![(self.master.num_vars - self.demands.len() + k, 1.)];
        for a in &self.arcs {
            let excess = p[a.head] - p[a.tail] - a.cost;
            if excess > 0 {
                terms.extend(
                    a.units
                        .iter()
                        .map(|&(j, c)| (j, (excess * c.min(d.amount)) as f64)),
                );
            }
        }
        (
            terms,
            ((p[d.sink] - p[d.source]) * d.amount) as f64,
            f64::INFINITY,
        )
    }

    pub(super) fn improve(&self, lp: &LinearProgram, result: &mut MipResult, end: Option<Instant>) {
        if !matches!(result.status, Status::Feasible | Status::Unknown) {
            return;
        }
        let pool = self.covers(end);
        super::cut_pool::optimize((32, 40), self.master.clone(), result, end, |x| {
            let mut candidates = violated(&pool, x);
            candidates.extend((0..self.demands.len()).map(|k| self.route(k, x)));
            candidates
        });
        self.reconstruct(lp, result, end);
    }
}

// Minimum unbounded covering cost and the last chosen equipment column.
// This gives a valid relaxation for cuts and a candidate plan for repair.
fn equipment_cost(gates: &[(usize, i64)], cost: &[f64], d: usize) -> Vec<(i64, usize)> {
    let mut choices: Vec<_> = gates
        .iter()
        .map(|&(j, c)| (c as usize, cost[j] as i64, j))
        .collect();
    choices.sort_unstable();
    choices.dedup_by_key(|t| t.0);
    let mut price = vec![(0, 0); d + 1];
    for t in 1..=d {
        price[t] = choices
            .iter()
            .map(|&(u, p, j)| (p + price[t.saturating_sub(u)].0, j))
            .min()
            .unwrap();
    }
    price
}

fn rounding(gates: &[(usize, i64)], d: i64, rows: &mut Vec<LinearRow>) {
    // For sum C_j y_j >= d, write C_j = q_j u + s_j. If
    // sum q_j y_j <= floor(d/u), the remaining capacity
    // must cover r plus u for every additional missing unit.
    for cut in scales(gates, d) {
        let terms = gates
            .iter()
            .map(|&(j, c)| (j, cut.coefficient(c)))
            .collect();
        rows.push((terms, cut.rhs as f64, f64::INFINITY));
    }
}
struct Round {
    u: i64,
    r: i64,
    rhs: i64,
}
impl Round {
    fn coefficient(&self, c: i64) -> f64 {
        (c / self.u * self.r + (c % self.u).min(self.r)).min(self.rhs) as f64
    }
}
fn scales(gates: &[(usize, i64)], d: i64) -> impl Iterator<Item = Round> {
    let mut scales = vec![d];
    scales.extend(gates.iter().map(|&(_, u)| u));
    scales.sort_unstable();
    scales.dedup();
    scales.into_iter().map(move |u| {
        let r = (d - 1) % u + 1;
        Round {
            u,
            r,
            rhs: ((d - 1) / u + 1) * r,
        }
    })
}

fn violated(pool: &[LinearRow], x: &[f64]) -> Vec<LinearRow> {
    pool.iter()
        .filter(|(terms, b, _)| terms.iter().map(|&(j, a)| x[j] * a).sum::<f64>() < *b - 1e-6)
        .cloned()
        .collect()
}

// Two opposing flows can share equipment. A shore needs enough installed
// capacity to cover its absolute net imbalance. Only charge each link once.
type Link = (usize, usize, Vec<(usize, i64)>);
pub(super) struct Shared {
    edges: Vec<Link>,
    flows: Vec<[usize; 2]>,
    rhs: Vec<i64>,
    upper: Vec<f64>,
}

impl Shared {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        if lp.num_cons > 400 || lp.num_vars > 3000 || lp.lx.iter().any(|v| *v < 0.) {
            return None;
        }
        let mut rhs = vec![];
        let mut ends = vec![[None; 2]; lp.num_vars];
        for i in 0..lp.num_cons {
            if lp.lc[i] != lp.uc[i] {
                continue;
            }
            let b = lp.lc[i];
            if (b != 0. && !small(b.abs())) || rhs.len() >= 64 {
                return None;
            }
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                let a = lp.row_val[k];
                if a.abs() != 1.
                    || ends[lp.col_idx[k]][usize::from(a > 0.)]
                        .replace(rhs.len())
                        .is_some()
                {
                    return None;
                }
            }
            rhs.push(b as i64);
        }
        if rhs.len() < 2 {
            return None;
        }
        let mut edges = vec![];
        let mut directions = vec![];
        let mut upper = lp.ux.clone();
        let mut used = vec![false; lp.num_vars];
        for i in 0..lp.num_cons {
            if lp.lc[i] == lp.uc[i] {
                continue;
            }
            let row = lp.row_ptr[i]..lp.row_ptr[i + 1];
            if lp.uc[i] != 0. || !(4..=18).contains(&row.len()) {
                return None;
            }
            let mut flows = vec![];
            let mut units = vec![];
            let mut max_load = 0.;
            for k in row {
                let j = lp.col_idx[k];
                let a = lp.row_val[k];
                if used[j] {
                    return None;
                }
                used[j] = true;
                if a == 1. {
                    flows.push(j);
                } else if small(-a) && lp.is_int[j] && (0.0..=1e6).contains(&lp.ux[j]) {
                    let u = -a as i64;
                    units.push((j, u));
                    max_load += lp.ux[j].floor() * u as f64;
                } else {
                    return None;
                }
            }
            let &[x, y] = flows.as_slice() else {
                return None;
            };
            let [a, b] = ends[x];
            if ends[y] != [b, a] || a == b {
                return None;
            }
            edges.push((a?, b?, units));
            directions.push([x, y]);
            upper[x] = upper[x].min(max_load);
            upper[y] = upper[y].min(max_load);
        }
        if edges.is_empty()
            || used.contains(&false)
            || edges
                .iter()
                .any(|(_, _, units)| units.iter().any(|&(j, _)| ends[j] != [None; 2]))
        {
            return None;
        }
        Some(Self {
            edges,
            rhs,
            upper,
            flows: directions,
        })
    }

    pub(super) fn improve(&self, lp: &LinearProgram, result: &mut MipResult, end: Option<Instant>) {
        if !matches!(result.status, Status::Feasible | Status::Unknown) {
            return;
        }
        self.reroute(lp, result, end);
        let mut active = lp.clone();
        active.ux.clone_from(&self.upper);
        super::cut_pool::optimize_compact((12, 40), active, result, end, |x| self.separate(x, end));
    }

    fn separate(&self, x: &[f64], end: Option<Instant>) -> Vec<LinearRow> {
        // Grow connected shores on the current flow support. All links
        // crossing each selected shore still contribute to its inequality.
        let mut pool = vec![];
        let mut count = 0;
        let mut visits = 0;
        let mut sets: Vec<_> = (0..self.rhs.len()).map(|i| 1u64 << i).collect();
        for _ in 0..10 {
            let mut next = vec![];
            for &set in &sets {
                visits += 1;
                if visits > 5000 || count >= 8000 || end.is_some_and(|d| Instant::now() >= d) {
                    break;
                }
                let d = self
                    .rhs
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| set & (1 << i) != 0)
                    .map(|(_, b)| b)
                    .sum::<i64>();
                let mut gates = vec![];
                let mut crossing = vec![];
                for (e, &(u, v, ref units)) in self.edges.iter().enumerate() {
                    let pair = (1 << u) | (1 << v);
                    if (set & pair).count_ones() == 1 {
                        // Positive balance requires inflow. flow[0] travels u -> v.
                        let rev = (set >> u & 1 != 0) == (d > 0);
                        crossing.push((e, self.flows[e][usize::from(rev)]));
                        if x[self.flows[e][0]] + x[self.flows[e][1]] > 0.001 {
                            next.push(set | pair);
                        }
                        gates.extend_from_slice(units);
                    }
                }
                if d != 0 && !gates.is_empty() {
                    let cuts: Vec<_> = scales(&gates, d.abs()).collect();
                    count += cuts.len();
                    pool.push((crossing, cuts));
                }
            }
            next.sort_unstable();
            next.dedup();
            sets = next;
        }
        let mut out = vec![];
        let mut chosen = vec![];
        // For each crossing independently use the inbound flow or its
        // installed capacity as an upper bound on net inflow. Mixed
        // rounding leaves continuous flow at coefficient one. Taking
        // the cheaper term separates all 2^k substitutions at once.
        for (idx, (crossing, cuts)) in pool.iter().enumerate() {
            if idx.is_multiple_of(64) && end.is_some_and(|d| Instant::now() >= d) {
                break;
            }
            for cut in cuts {
                let mut lhs = 0.;
                chosen.clear();
                for &(e, f) in crossing {
                    let units = &self.edges[e].2;
                    let mut cost = 0.;
                    for &(j, c) in units {
                        if x[j] != 0. {
                            cost += x[j] * cut.coefficient(c);
                        }
                    }
                    if x[f] < cost {
                        chosen.push(true);
                        lhs += x[f];
                    } else {
                        chosen.push(false);
                        lhs += cost;
                    }
                    if lhs >= cut.rhs as f64 - 1e-6 {
                        break;
                    }
                }
                if lhs < cut.rhs as f64 - 1e-6 {
                    let mut terms = vec![];
                    for (&(e, f), &use_flow) in crossing.iter().zip(&chosen) {
                        if use_flow {
                            terms.push((f, 1.));
                        } else {
                            terms.extend(
                                self.edges[e]
                                    .2
                                    .iter()
                                    .map(|&(j, c)| (j, cut.coefficient(c))),
                            );
                        }
                    }
                    out.push((terms, cut.rhs as f64, f64::INFINITY));
                }
            }
        }
        out
    }
}
