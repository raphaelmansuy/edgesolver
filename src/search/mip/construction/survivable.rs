//! Single-edge failure networks. Each commodity has two edge-disjoint
//! unit flows. The reserve rows charge a backup arc when the primary
//! traverses the failed edge. Across every cut, after losing any one
//! open edge, enough directed capacity must remain for each direction.
//! Only a complete enumeration of the resulting small binary relaxation
//! and an exactly matching original-space solution can close the model.
use super::{Instant, LinearProgram, Rng, positive, row, valid};

struct Network {
    edges: usize,
    open: Vec<usize>,
    n: usize,
    cap: i32,
    demand: Vec<i32>,
    terminals: Vec<(usize, usize)>,
    endpoints: Vec<(usize, usize)>,
    flow: Vec<[usize; 4]>,
    toll: Vec<Vec<usize>>,
    adjacency: Vec<u32>,
    reserve: Vec<(usize, usize, usize, usize)>,
}

// The four arcs in a disjointness constraint identify one edge and one
// commodity. Failure capacity constraints label the two primary arcs.
// Balance equations connect these groups without relying on file order.
struct Group {
    cols: [usize; 4],
    edge: usize,
    commodity: Option<usize>,
}

struct Topology {
    open: Vec<usize>,
    toll: Vec<Vec<usize>>,
    adjacency: Vec<u32>,
    endpoints: Vec<(usize, usize)>,
}

impl Topology {
    fn read(lp: &LinearProgram, open: Vec<usize>) -> Option<Self> {
        let mut adjacency = vec![];
        let mut toll = vec![];
        let mut used = vec![false; lp.num_vars];
        for i in 0..lp.num_cons {
            if lp.lc[i] != -1. || lp.uc[i] == -1. {
                continue;
            }
            let mut mask = 0u32;
            let mut fees = vec![];
            for (j, a) in row(lp, i) {
                if a == -1. {
                    mask |= 1 << open.binary_search(&j).ok()?;
                } else {
                    valid(a == 1. && lp.c[j] > 1. && !std::mem::replace(&mut used[j], true))?;
                    fees.push(j);
                }
            }
            valid(mask != 0 && !adjacency.contains(&mask) && adjacency.len() < 15)?;
            fees.sort_by_key(|&j| lp.c[j] as i32);
            adjacency.push(mask);
            toll.push(fees);
        }
        valid(adjacency.len() >= 3)?;
        let mut endpoints = vec![];
        for edge in 0..open.len() {
            let mut nodes = (0..adjacency.len()).filter(|&i| adjacency[i] & (1 << edge) != 0);
            endpoints.push((nodes.next()?, nodes.next()?));
            valid(nodes.next().is_none())?;
        }
        Some(Self {
            open,
            adjacency,
            toll,
            endpoints,
        })
    }
}

impl Network {
    fn read(lp: &LinearProgram) -> Option<Self> {
        let e = lp.c.iter().filter(|&&v| v == 1.).take(21).count();
        valid((3..=20).contains(&e) && lp.c0 == 0. && lp.lx.iter().all(|&v| v == 0.))?;
        let mut open = vec![];
        let mut arcs = 0;
        for j in 0..lp.num_vars {
            if lp.is_int[j] {
                valid(lp.ux[j] == 1.)?;
                if lp.c[j] == 0. {
                    arcs += 1
                } else {
                    positive(lp.c[j])?;
                    if lp.c[j] == 1. {
                        open.push(j)
                    }
                }
            } else {
                valid(lp.c[j] == 0.)?
            }
        }
        let q = arcs / (4 * e);
        valid((1..=64).contains(&q) && arcs == 4 * e * q && super::unique_columns(lp))?;
        let topo = Topology::read(lp, open)?;
        let n = topo.adjacency.len();
        let mut groups = vec![];
        let mut group = vec![None; lp.num_vars];
        let mut primary = vec![None; lp.num_vars];
        let mut capacities = vec![];
        let mut cap = None;
        for i in 0..lp.num_cons {
            if lp.uc[i] == 1.
                && lp.row_ptr[i + 1] - lp.row_ptr[i] == 4
                && row(lp, i).all(|(j, v)| v == 1. && lp.is_int[j] && lp.c[j] == 0.)
            {
                let mut cols = [0; 4];
                for (k, (j, _)) in row(lp, i).enumerate() {
                    valid(group[j].replace(groups.len()).is_none())?;
                    cols[k] = j;
                }
                groups.push(Group {
                    cols,
                    edge: e,
                    commodity: None,
                });
            } else if lp.uc[i] == 0.
                && lp.lc[i] != 0.
                && lp.row_ptr[i + 1] - lp.row_ptr[i] == 2 * q + 1
            {
                let (gate, a) = row(lp, i).find(|&(_, a)| a < 0.)?;
                let edge = topo.open.binary_search(&gate).ok()?;
                let c = positive(-a)?;
                valid(cap.replace(c).is_none_or(|v| v == c))?;
                for (j, v) in row(lp, i).filter(|&(j, _)| j != gate && lp.is_int[j]) {
                    valid(
                        lp.c[j] == 0.
                            && primary[j].replace(edge).is_none_or(|z| z == edge)
                            && v > 0.,
                    )?;
                }
                capacities.push((i, edge, gate));
            }
        }
        valid(groups.len() == e * q && capacities.len() == 2 * e * (e - 1))?;
        for g in &mut groups {
            let mut labels = g.cols.iter().filter_map(|&j| primary[j]);
            g.edge = labels.next()?;
            valid(labels.next() == Some(g.edge) && labels.next().is_none())?;
        }

        // Connected components of the balance/group incidence graph.
        let mut count = 0;
        for root in 0..groups.len() {
            if groups[root].commodity.is_some() {
                continue;
            }
            valid(count < q)?;
            let mut pending = vec![root];
            groups[root].commodity = Some(count);
            let mut edges = 0u32;
            while let Some(h) = pending.pop() {
                let bit = 1 << groups[h].edge;
                valid(edges & bit == 0)?;
                edges |= bit;
                for j in groups[h].cols {
                    for i in super::incident(lp, j).filter(|&i| lp.lc[i] == lp.uc[i]) {
                        for (k, _) in row(lp, i) {
                            let g = &mut groups[group[k]?];
                            if g.commodity.is_none() {
                                g.commodity = Some(count);
                                pending.push(group[k]?)
                            }
                        }
                    }
                }
            }
            valid(edges.count_ones() == e as u32)?;
            count += 1;
        }
        valid(count == q)?;
        let mut flow = vec![[usize::MAX; 4]; e * q];
        let mut idx = vec![None; lp.num_vars];
        let mut balance = vec![None; 2 * n * q];
        for r in (0..lp.num_cons).filter(|&i| lp.lc[i] == lp.uc[i]) {
            let (first, _) = row(lp, r).next()?;
            let k = groups[group[first]?].commodity?;
            let kind = usize::from(primary[first].is_none());
            let mut mask = 0u32;
            for (j, _) in row(lp, r) {
                mask |= 1 << groups[group[j]?].edge
            }
            let node = topo.adjacency.iter().position(|&m| m == mask)?;
            valid(
                balance[(kind * n + node) * q + k]
                    .replace(lp.lc[r])
                    .is_none(),
            )?;
            let mut directions = [0u32; 2];
            for (j, a) in row(lp, r) {
                let g = &groups[group[j]?];
                valid(
                    g.commodity == Some(k) && primary[j].is_none() == (kind == 1) && a.abs() == 1.,
                )?;
                let d = usize::from((a == 1.) != (node == topo.endpoints[g.edge].0));
                let slot = d + 2 * kind;
                directions[d] |= 1 << g.edge;
                let entry = &mut flow[g.edge * q + k][slot];
                valid(*entry == usize::MAX || *entry == j)?;
                *entry = j;
                let tag = (g.edge, k, slot);
                valid(idx[j].replace(tag).is_none_or(|old| old == tag))?;
            }
            valid(directions == [mask; 2])?;
        }
        let mut terminals = vec![];
        for k in 0..q {
            let (mut src, mut dst) = (None, None);
            for i in 0..n {
                let b = balance[i * q + k]?;
                valid(balance[(n + i) * q + k] == Some(b))?;
                match b {
                    1. if src.is_none() => src = Some(i),
                    -1. if dst.is_none() => dst = Some(i),
                    0. => (),
                    _ => return None,
                }
            }
            terminals.push((src?, dst?))
        }
        let mut demand = vec![0; q];
        let mut reserve = vec![];
        let mut seen = vec![false; 2 * e * e];
        for (r, edge, gate) in capacities {
            let mut arc = None;
            let mut actual = 0u64;
            for (j, v) in row(lp, r).filter(|&(j, _)| j != gate && lp.is_int[j]) {
                let (a, k, s) = idx[j]?;
                valid(a == edge && s < 2 && arc.replace(s).is_none_or(|d| d == s))?;
                if demand[k] == 0 {
                    demand[k] = positive(v)?
                }
                valid(v == demand[k] as f64)?;
                actual |= 1 << k;
            }
            valid(actual.count_ones() == q as u32)?;
            let d = arc?;
            let mut failed = None;
            let mut backup = 0u64;
            for (j, v) in row(lp, r).filter(|&(j, _)| !lp.is_int[j]) {
                valid(v == 1. && lp.col_ptr[j + 1] - lp.col_ptr[j] == 2)?;
                let i = super::incident(lp, j).find(|&i| i != r)?;
                let w = lp.uc[i];
                let (y, _) = row(lp, i).find(|&(x, _)| idx[x].is_some_and(|t| t.2 >= 2))?;
                let (a, k, s) = idx[y]?;
                valid(a == edge && s == d + 2 && w == demand[k] as f64 && backup & (1 << k) == 0)?;
                let (x, _) = row(lp, i).find(|&(x, _)| idx[x].is_some_and(|t| t.2 == 0))?;
                let (f, c, _) = idx[x]?;
                valid(c == k && f != edge && failed.replace(f).is_none_or(|z| z == f))?;
                let other = flow[f * q + k][1];
                valid(super::matches_row(
                    lp,
                    i,
                    &[(x, w), (other, w), (y, w), (j, -1.)],
                ))?;
                backup |= 1 << k;
                reserve.push((j, x, other, y));
            }
            valid(backup == actual)?;
            let key = (2 * edge + d) * e + failed?;
            valid(!std::mem::replace(&mut seen[key], true))?;
        }
        Some(Self {
            edges: e,
            open: topo.open,
            n,
            cap: cap?,
            demand,
            terminals,
            endpoints: topo.endpoints,
            flow,
            toll: topo.toll,
            adjacency: topo.adjacency,
            reserve,
        })
    }
    fn designs(&self, lp: &LinearProgram, end: Instant) -> Option<(i32, Vec<u32>)> {
        let mut cuts = vec![];
        for side in 1..1u32 << (self.n - 1) {
            let mut cut = 0;
            for (i, &incident) in self.adjacency.iter().enumerate() {
                if side & (1 << i) != 0 {
                    cut ^= incident
                }
            }
            let mut load = [0; 2];
            for (&(u, v), &d) in self.terminals.iter().zip(&self.demand) {
                let a = (side >> u) & 1;
                if a != (side >> v) & 1 {
                    load[a as usize] += d
                }
            }
            let d = load[0].max(load[1]);
            if d > 0 {
                cuts.push((cut, 1 + ((d + self.cap - 1) / self.cap) as u32))
            }
        }
        cuts.sort_by_key(|(mask, k)| mask.count_ones() as i32 - *k as i32);
        let mut best = i32::MAX;
        let mut candidates = vec![];
        for design in 0..1u32 << self.edges {
            if design % 1024 == 0 && Instant::now() >= end {
                return None;
            }
            if cuts
                .iter()
                .any(|&(mask, k)| (design & mask).count_ones() < k)
            {
                continue;
            }
            let mut cost = design.count_ones() as i32;
            for (&adj, fees) in self.adjacency.iter().zip(&self.toll) {
                let k = (adj & design).count_ones().saturating_sub(1) as usize;
                if k > fees.len() {
                    cost = i32::MAX;
                    break;
                }
                cost += fees[..k].iter().map(|&j| lp.c[j] as i32).sum::<i32>();
            }
            if cost < best {
                best = cost;
                candidates.clear()
            }
            if cost == best && candidates.len() < 512 {
                candidates.push(design)
            }
        }
        (best < i32::MAX).then_some((best, candidates))
    }
    fn paths(&self, open: u32, u: usize, dest: usize, visited: u32, path: u64, out: &mut Vec<u64>) {
        if u == dest {
            out.push(path);
            return;
        }
        let mut mask = self.adjacency[u] & open;
        while mask != 0 && out.len() < 128 {
            let e = mask.trailing_zeros() as usize;
            mask &= mask - 1;
            let (a, b) = self.endpoints[e];
            let v = a ^ b ^ u;
            if visited & (1 << v) == 0 {
                let arc = 2 * e + usize::from(u == b);
                self.paths(open, v, dest, visited | 1 << v, path | 1 << arc, out)
            }
        }
    }
    fn route(&self, lp: &LinearProgram, open: u32, end: Instant) -> Option<Vec<f64>> {
        let q = self.demand.len();
        let e = self.edges;
        let mut choices = vec![];
        let mut entries = 0;
        for &(u, v) in &self.terminals {
            let mut paths = vec![];
            self.paths(open, u, v, 1 << u, 0, &mut paths);
            let mut options = vec![];
            for &a in &paths {
                let fail = (a | (a >> 1)) & 0x5555555555555555;
                for &b in &paths {
                    if (b | (b >> 1)) & fail != 0 {
                        continue;
                    }
                    let mut loads = vec![];
                    for arc in 0..2 * e {
                        if (a | b) & (1 << arc) == 0 {
                            continue;
                        }
                        for f in 0..e {
                            if f != arc / 2 && (a & (1 << arc) != 0 || fail & (1 << (2 * f)) != 0) {
                                loads.push(arc * e + f)
                            }
                        }
                    }
                    entries += loads.len();
                    if entries > 2_000_000 || Instant::now() >= end {
                        return None;
                    }
                    options.push((a, b, loads));
                }
            }
            if options.is_empty() || Instant::now() >= end {
                return None;
            }
            choices.push(options)
        }
        let mut rng = Rng(open as u64);
        let mut order: Vec<_> = (0..q).collect();
        let mut loads = vec![0; 2 * e * e];
        let mut plan: Vec<Option<usize>> = vec![None; q];
        for step in 0..250 {
            if Instant::now() >= end {
                return None;
            }
            rng.shuffle(&mut order);
            for &k in &order {
                let d = i64::from(self.demand[k]);
                let options = &choices[k];
                if let Some(old) = plan[k] {
                    for &j in &options[old].2 {
                        loads[j] -= d
                    }
                }
                let mut best = f64::INFINITY;
                for (idx, (_, _, use_of_arc)) in options.iter().enumerate() {
                    let mut value = rng.unit() * if step % 7 == 6 { 8000. } else { 80. };
                    for &j in use_of_arc {
                        let l: i64 = loads[j];
                        value += (l * d
                            + 10000
                                * ((l + d - i64::from(self.cap)).max(0).pow(2)
                                    - (l - i64::from(self.cap)).max(0).pow(2)))
                            as f64;
                    }
                    if value < best {
                        best = value;
                        plan[k] = Some(idx)
                    }
                }
                for &j in &options[plan[k]?].2 {
                    loads[j] += d
                }
            }
            if loads.iter().all(|&l| l <= i64::from(self.cap)) {
                let mut x = vec![0.; lp.num_vars];
                for (i, &j) in self.open.iter().enumerate() {
                    x[j] = ((open >> i) & 1) as f64
                }
                for (&mask, fees) in self.adjacency.iter().zip(&self.toll) {
                    for &j in fees
                        .iter()
                        .take((mask & open).count_ones().saturating_sub(1) as usize)
                    {
                        x[j] = 1.
                    }
                }
                for k in 0..q {
                    let (a, b, _) = choices[k][plan[k]?];
                    for arc in 0..2 * e {
                        let c = self.flow[arc / 2 * q + k];
                        x[c[arc % 2]] = ((a >> arc) & 1) as f64;
                        x[c[2 + arc % 2]] = ((b >> arc) & 1) as f64;
                    }
                }
                for &(j, a, b, y) in &self.reserve {
                    x[j] = lp.ux[j] * (x[a] + x[b]) * x[y]
                }
                return Some(x);
            }
        }
        None
    }
}

pub(in crate::search::mip) fn solve(
    lp: &LinearProgram,
    deadline: Option<Instant>,
) -> Option<super::super::MipResult> {
    let net = Network::read(lp)?;
    let now = Instant::now();
    let end = now
        + deadline.map_or(std::time::Duration::from_secs(1), |d| {
            d.saturating_duration_since(now) / 3
        });
    let (cost, options) = net.designs(lp, end)?;
    for design in options {
        if let Some(x) = net.route(lp, design, end)
            && let Some(r) = super::super::checked_optimum(lp, x, cost as f64)
        {
            return Some(r);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_single_outage_requires_a_cycle_and_enough_capacity() {
        let mut net = Network {
            edges: 3,
            open: vec![0, 1, 2],
            n: 3,
            cap: 3,
            demand: vec![2],
            terminals: vec![(0, 2)],
            endpoints: vec![(0, 1), (1, 2), (0, 2)],
            flow: vec![],
            toll: vec![vec![3], vec![4], vec![5]],
            adjacency: vec![5, 3, 6],
            reserve: vec![],
        };
        let p = crate::lp_fmt::parse("Min a + b + c + 3 d + 4 e + 5 f\nBinary a b c d e f\nEnd")
            .unwrap();
        let end = Instant::now() + std::time::Duration::from_secs(1);
        assert_eq!(net.designs(&p.lp, end), Some((15, vec![7])));
        net.demand[0] = 4;
        assert!(net.designs(&p.lp, end).is_none());
    }
}

#[test]
fn arbitrary_gate_order_and_wrong_reserve_are_distinguished() {
    let mut text = String::from(
        "Min 4 f1 + e2 + e1 + 5 f2 + 3 f0 + e0\nSubject To\n f2 - e2 - e1 >= -1\n f0 - e2 - e0 >= -1\n f1 - e0 - e1 >= -1\n",
    );
    for kind in ["p", "b"] {
        text += &format!(
            " {kind}0 - {kind}1 + {kind}4 - {kind}5 = 1\n {kind}1 - {kind}0 + {kind}2 - {kind}3 = 0\n {kind}5 - {kind}4 + {kind}3 - {kind}2 = -1\n"
        );
    }
    let mut bounds = String::from("Bounds\n");
    for e in 0..3 {
        let u = 2 * e;
        let v = u + 1;
        text += &format!(" b{v} + p{u} + p{v} + b{u} <= 1\n");
        for f in (0..3).filter(|&f| f != e) {
            let a = 2 * f;
            let b = a + 1;
            for j in [v, u] {
                text += &format!(
                    " 2 p{j} + r{j}_{f} - 3 e{e} <= 0\n 2 b{j} + 2 p{a} - r{j}_{f} + 2 p{b} <= 2\n"
                );
                bounds += &format!(" r{j}_{f} <= 2\n");
            }
        }
    }
    text += &bounds;
    text += "Binary e0 e1 e2 f0 f1 f2 p0 p1 p2 p3 p4 p5 b0 b1 b2 b3 b4 b5\nEnd";
    let parse = |s: &str| crate::lp_fmt::parse(s).unwrap().lp;
    assert_eq!(solve(&parse(&text), None).unwrap().primal_obj, 15.);
    for bad in [
        text.replace("2 b1 + 2 p2", "2 b0 + 2 p2"),
        text.replace("p0 - p1 + p4", "p0 + p1 + p4"),
        text.replace("r0_1 - 3 e0", "r0_1 - 4 e0"),
    ] {
        assert!(Network::read(&parse(&bad)).is_none());
    }
}
