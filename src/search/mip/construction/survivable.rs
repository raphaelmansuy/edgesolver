//! Single-edge failure networks. Each commodity has two edge-disjoint
//! unit flows. The reserve rows charge a backup arc when the primary
//! traverses the failed edge. Across every cut, after losing any one
//! open edge, enough directed capacity must remain for each direction.
//! Only a complete enumeration of the resulting small binary relaxation
//! and an exactly matching original-space solution can close the model.
use super::{Instant, LinearProgram, Rng, positive, row, valid};

struct Network {
    edges: usize,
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

impl Network {
    fn read(lp: &LinearProgram) -> Option<Self> {
        // Infer block sizes, then check each coefficient used in the proof.
        let e = lp.c.iter().take_while(|&&v| v == 1.).count();
        valid((3..=20).contains(&e) && lp.c0 == 0. && lp.lx.iter().all(|&v| v == 0.))?;
        let paid = lp.c.iter().take_while(|&&v| v > 0.).count();
        valid(
            lp.c[paid..].iter().all(|&v| v == 0.)
                && lp.c[..paid].iter().all(|&v| positive(v).is_some()),
        )?;
        let gates = lp.is_int.iter().take_while(|&&b| b).count();
        valid(lp.ux[..gates].iter().all(|&v| v == 1.))?;
        let q = gates.checked_sub(paid)? / (4 * e);
        valid((1..=64).contains(&q) && gates == paid + 4 * q * e)?;
        let eq = (0..lp.num_cons)
            .take_while(|&i| lp.lc[i] == lp.uc[i])
            .count();
        let n = eq / (2 * q);
        valid((3..=15).contains(&n) && eq == 2 * n * q && eq + n < lp.num_cons)?;
        let mut adjacency = vec![0u32; n];
        let mut toll = vec![vec![]; n];
        let mut used = vec![false; paid];
        for i in 0..n {
            valid(lp.lc[eq + i] == -1.)?;
            for (j, a) in row(lp, eq + i) {
                if j < e && a == -1. {
                    adjacency[i] |= 1 << j
                } else {
                    valid(j >= e && j < paid && a == 1. && !used[j])?;
                    used[j] = true;
                    toll[i].push(j);
                }
            }
            toll[i].sort_by_key(|&j| lp.c[j] as i32);
        }
        let first = (eq + n..lp.num_cons)
            .find(|&i| lp.uc[i] == 1. && lp.row_ptr[i + 1] - lp.row_ptr[i] == 4)?;
        let caps = lp.num_cons.checked_sub(2 * e * (e - 1))?;
        valid(first + e * q <= caps)?;
        let mut flow = vec![];
        let mut idx = vec![None; gates];
        for i in first..first + e * q {
            valid(lp.uc[i] == 1.)?;
            let a: Vec<_> = row(lp, i)
                .map(|(j, v)| (j >= paid && j < gates && v == 1.).then_some(j))
                .collect::<Option<_>>()?;
            let a: [usize; 4] = a.try_into().ok()?;
            for (s, &j) in a.iter().enumerate() {
                valid(
                    idx[j]
                        .replace(((i - first) / q, (i - first) % q, s))
                        .is_none(),
                )?;
            }
            flow.push(a)
        }
        let mut endpoints = vec![];
        for edge in 0..e {
            let pair: Vec<_> = (0..n)
                .filter(|&i| adjacency[i] & (1 << edge) != 0)
                .collect();
            valid(pair.len() == 2)?;
            endpoints.push((pair[0], pair[1]));
        }
        let mut terminals = vec![];
        for k in 0..q {
            let mut source = None;
            let mut sink = None;
            for (i, mask) in adjacency.iter().enumerate() {
                let r = i * q + k;
                match lp.lc[r] {
                    1. if source.is_none() => source = Some(i),
                    -1. if sink.is_none() => sink = Some(i),
                    0. => (),
                    _ => return None,
                }
                for kind in 0..2 {
                    let b = r + kind * n * q;
                    valid(
                        lp.lc[b] == lp.lc[r]
                            && lp.row_ptr[b + 1] - lp.row_ptr[b] == 2 * mask.count_ones() as usize,
                    )?;
                    for (j, v) in row(lp, b) {
                        let (edge, c, s) = idx.get(j).copied().flatten()?;
                        let (u, w) = endpoints[edge];
                        valid(
                            c == k
                                && s / 2 == kind
                                && (u == i || w == i)
                                && v == if (s % 2 == 0) == (i == u) { 1. } else { -1. },
                        )?;
                    }
                }
            }
            terminals.push((source?, sink?))
        }
        let mut demand = vec![0; q];
        let mut cap = 0;
        let mut reserve = vec![];
        let mut seen = vec![false; 2 * e * e];
        for i in caps..lp.num_cons {
            let mut terms = row(lp, i);
            let (edge, neg) = terms.next()?;
            valid(edge < e && lp.uc[i] == 0.)?;
            if i == caps {
                cap = positive(-neg)?
            }
            valid(neg == -(cap as f64))?;
            let mut arc = None;
            let mut primary = 0u64;
            let mut backup = 0u64;
            let mut failed = None;
            for (j, v) in terms {
                if j < gates {
                    let (a, k, s) = idx[j]?;
                    valid(a == edge && s < 2 && arc.is_none_or(|d| d == s))?;
                    arc = Some(s);
                    if i == caps {
                        demand[k] = positive(v)?
                    }
                    valid(v == demand[k] as f64)?;
                    primary |= 1 << k;
                } else {
                    valid(v == 1. && lp.col_ptr[j + 1] - lp.col_ptr[j] == 2)?;
                    let r = lp.row_idx[lp.col_ptr[j]];
                    valid(r >= first + e * q && r < caps)?;
                    let mut gate = row(lp, r);
                    let (x, w) = gate.next()?;
                    let (f, k, s) = idx.get(x).copied().flatten()?;
                    let d = arc? + 2;
                    valid(
                        f != edge
                            && failed.is_none_or(|z| z == f)
                            && s == 0
                            && w == demand[k] as f64
                            && lp.uc[r] == w,
                    )?;
                    failed = Some(f);
                    let a = flow[f * q + k];
                    let y = flow[edge * q + k][d];
                    valid(gate.eq([(a[1], w), (y, w), (j, -1.)]))?;
                    valid(backup & (1 << k) == 0)?;
                    backup |= 1 << k;
                    reserve.push((j, x, a[1], y));
                }
            }
            valid(primary.count_ones() == q as u32 && backup == primary)?;
            let key = (2 * edge + arc?) * e + failed?;
            valid(!std::mem::replace(&mut seen[key], true))?;
        }
        Some(Self {
            edges: e,
            n,
            cap,
            demand,
            terminals,
            endpoints,
            flow,
            toll,
            adjacency,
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
                for (i, v) in x[..e].iter_mut().enumerate() {
                    *v = ((open >> i) & 1) as f64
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
