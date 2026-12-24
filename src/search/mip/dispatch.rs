//! Unit assignments with capacity switches. Discard coupled columns
//! during construction and validate the full original model on return.
use super::{LinearProgram, MipResult};
use crate::Rng;
use crate::time::Instant;

struct Bin {
    gate: usize,
    capacity: f64,
    links: Vec<Option<usize>>,
}

pub(super) struct Dispatch {
    bins: Vec<Bin>,
    sizes: Vec<f64>,
    quotas: Vec<(usize, Vec<usize>)>,
}

impl Dispatch {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        if !(100..=50000).contains(&lp.num_vars)
            || lp.num_cons > 1200
            || !lp.is_int.contains(&true)
            || lp.lx.iter().any(|&v| v != 0.)
            || lp.ux.iter().any(|&v| v != 1.)
        {
            return None;
        }
        let mut gates = vec![None; lp.num_vars];
        let mut bins = vec![];
        let mut rows = vec![];
        for i in 0..lp.num_cons {
            let a = lp.row_ptr[i]..lp.row_ptr[i + 1];
            if lp.uc[i] == 0. && lp.lc[i].is_infinite() {
                let mut neg = a.clone().filter(|&k| lp.row_val[k] < 0.);
                let j = neg.next()?;
                let gate = lp.col_idx[j];
                if !lp.is_int[gate]
                    || neg.next().is_some()
                    || gates[gate].replace(bins.len()).is_some()
                {
                    return None;
                }
                bins.push(Bin {
                    gate,
                    capacity: -lp.row_val[j],
                    links: vec![],
                });
                rows.push(i);
            } else if lp.lc[i] != lp.uc[i]
                || lp.uc[i] < 1.
                || lp.uc[i].fract() != 0.
                || lp.row_val[a].iter().any(|&v| v != 1.)
            {
                return None;
            }
        }
        if !(2..=200).contains(&bins.len()) {
            return None;
        }
        let mut items = vec![None; lp.num_vars];
        let mut sizes = vec![];
        let mut quotas = vec![];
        for i in 0..lp.num_cons {
            if lp.lc[i] != lp.uc[i] {
                continue;
            }
            let cols = &lp.col_idx[lp.row_ptr[i]..lp.row_ptr[i + 1]];
            if gates[*cols.first()?].is_some() {
                if lp.uc[i] > cols.len() as f64 {
                    return None;
                }
                quotas.push((
                    lp.uc[i] as usize,
                    cols.iter().map(|&j| gates[j]).collect::<Option<_>>()?,
                ));
            } else {
                if lp.uc[i] != 1. {
                    return None;
                }
                for &j in cols {
                    if lp.col_ptr[j + 1] - lp.col_ptr[j] == 2 {
                        items[j] = Some(sizes.len());
                    }
                }
                sizes.push(0.);
            }
        }
        if !(2..=512).contains(&sizes.len()) {
            return None;
        }
        for (b, i) in bins.iter_mut().zip(rows) {
            b.links = vec![None; sizes.len()];
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                let j = lp.col_idx[k];
                if let Some(item) = items[j] {
                    if sizes[item] != 0. && sizes[item] != lp.row_val[k] {
                        return None;
                    }
                    sizes[item] = lp.row_val[k];
                    b.links[item] = Some(j);
                }
            }
        }
        let cap = bins[0].capacity;
        if sizes.iter().any(|&w| w <= 0. || w > cap) || bins.iter().any(|b| b.capacity != cap) {
            return None;
        }
        if quotas.is_empty() {
            if bins.iter().any(|b| lp.c[b.gate] <= 0.) {
                return None;
            }
        } else if sizes.iter().any(|&w| w != 1.)
            || bins
                .iter()
                .any(|b| b.links.contains(&None) || lp.c[b.gate] != 0.)
            || cap.fract() != 0.
            || cap > 512.
        {
            return None;
        }
        Some(Self {
            bins,
            sizes,
            quotas,
        })
    }
    pub(super) fn improve(self, lp: &LinearProgram, result: &mut MipResult, end: Option<Instant>) {
        let candidate = if self.quotas.is_empty() {
            self.pack(end)
        } else {
            self.assign(lp, end)
        };
        if let Some(groups) = candidate {
            let mut x = vec![0.; lp.num_vars];
            for (j, items) in groups {
                x[self.bins[j].gate] = 1.;
                for i in items {
                    let Some(link) = self.bins[j].links[i] else {
                        return;
                    };
                    x[link] = 1.;
                }
            }
            result.offer(lp, x);
        }
    }

    // Best-fit decreasing seeds a move-and-swap search minimizing
    // squared overload after removing one bin at a time.
    fn pack(&self, end: Option<Instant>) -> Option<Vec<(usize, Vec<usize>)>> {
        let mut order: Vec<_> = (0..self.sizes.len()).collect();
        order.sort_by(|&a, &b| self.sizes[b].total_cmp(&self.sizes[a]));
        let mut loads: Vec<f64> = vec![];
        let cap = self.bins[0].capacity;
        let mut groups: Vec<Vec<usize>> = vec![];
        for i in order {
            let w = self.sizes[i];
            let b = (0..loads.len())
                .filter(|&k| loads[k] + w <= cap)
                .max_by(|&a, &b| loads[a].total_cmp(&loads[b]))
                .unwrap_or_else(|| {
                    loads.push(0.);
                    groups.push(vec![]);
                    loads.len() - 1
                });
            loads[b] += w;
            groups[b].push(i);
        }
        let mut rng = Rng(51);
        let mut best = groups.clone();
        let target = (self.sizes.iter().sum::<f64>() / cap).ceil() as usize;
        while groups.len() > target {
            let items = groups.pop()?;
            loads.pop();
            for i in items {
                let b = (0..loads.len()).min_by(|&a, &b| loads[a].total_cmp(&loads[b]))?;
                loads[b] += self.sizes[i];
                groups[b].push(i);
            }
            let penalty = |v: f64| (v - cap).max(0.).powi(2);
            let mut loss = loads.iter().map(|&v| penalty(v)).sum::<f64>();
            for t in 0..1000000 {
                if loss < 1e-9 {
                    break;
                }
                if t % 1024 == 0 && end.is_some_and(|d| Instant::now() >= d) {
                    break;
                }
                let a = rng.index(groups.len());
                let b = rng.index(groups.len());
                if a == b || groups[a].is_empty() {
                    continue;
                }
                let i = rng.index(groups[a].len());
                let j = rng.index(groups[b].len() + 1);
                let mut delta = self.sizes[groups[a][i]];
                if j < groups[b].len() {
                    delta -= self.sizes[groups[b][j]];
                }
                let diff = penalty(loads[a] - delta) + penalty(loads[b] + delta)
                    - penalty(loads[a])
                    - penalty(loads[b]);
                if diff > 0. && rng.unit() > (-diff / (cap * cap * 0.00002)).exp() {
                    continue;
                }
                loss += diff;
                loads[a] -= delta;
                loads[b] += delta;
                let u = groups[a].swap_remove(i);
                if j < groups[b].len() {
                    let v = groups[b].swap_remove(j);
                    groups[a].push(v);
                }
                groups[b].push(u);
            }
            if loss >= 1e-9 {
                break;
            }
            best = groups.clone();
        }
        let mut used = vec![false; self.bins.len()];
        let mut out = vec![];
        best.sort_by_key(|g| std::cmp::Reverse(g.len()));
        for items in best {
            let j = self
                .bins
                .iter()
                .enumerate()
                .position(|(j, b)| !used[j] && items.iter().all(|&i| b.links[i].is_some()))?;
            used[j] = true;
            out.push((j, items));
        }
        Some(out)
    }

    // Facilities with identical assignment cost columns are interchangeable.
    // Optimize their counts, then realize each count vector as a binary
    // matrix with prescribed row and column sums.
    fn assign(&self, lp: &LinearProgram, end: Option<Instant>) -> Option<Vec<(usize, Vec<usize>)>> {
        let mut costs = Vec::<Vec<f64>>::new();
        let mut kind = vec![];
        for b in &self.bins {
            let c: Vec<_> = b.links.iter().map(|j| lp.c[j.unwrap()]).collect();
            let t = costs.iter().position(|v| v == &c).unwrap_or_else(|| {
                costs.push(c);
                costs.len() - 1
            });
            kind.push(t);
        }
        let m = costs.len();
        let cap = self.bins[0].capacity as usize;
        if !(2..=12).contains(&m) || self.quotas.len() > 16 {
            return None;
        }
        let mut slots = vec![];
        for (n, row) in &self.quotas {
            let mut ids = vec![None; m];
            for &j in row {
                if ids[kind[j]].replace(j).is_some() {
                    return None;
                }
            }
            slots.push((*n, ids.into_iter().collect::<Option<Vec<_>>>()?));
        }
        slots.sort_by_key(|s| std::cmp::Reverse(s.0));
        let realize = |mut counts: Vec<usize>| {
            let mut open = vec![vec![]; m];
            let mut order: Vec<_> = (0..m).collect();
            for (n, row) in &slots {
                order.sort_by_key(|&i| std::cmp::Reverse(counts[i]));
                for &i in &order[..*n] {
                    counts[i] = counts[i].checked_sub(1)?;
                    open[i].push(row[i]);
                }
            }
            Some(open)
        };
        let total = slots.iter().map(|r| r.0).sum::<usize>();
        let mut counts = vec![0; m];
        for i in 0..total {
            counts[i % m] += 1;
        }
        // Fill unused capacity with zero-cost dummy jobs. Moving one
        // switch between types now requires only cap augmentations.
        let size = total * cap;
        if size < self.sizes.len() || size > 1024 {
            return None;
        }
        for c in &mut costs {
            c.resize(size, 0.);
        }
        let mut best = transport(&costs, &counts, cap, end, None)?;
        loop {
            let mut next = counts.clone();
            let mut winner = None;
            let mut value = best.0;
            for i in 0..m {
                if counts[i] == 0 {
                    continue;
                }
                for j in 0..m {
                    if i == j {
                        continue;
                    }
                    let mut trial = counts.clone();
                    trial[i] -= 1;
                    trial[j] += 1;
                    if realize(trial.clone()).is_none() {
                        continue;
                    }
                    if end.is_some_and(|d| Instant::now() >= d) {
                        break;
                    }
                    if let Some(sol) = transport(&costs, &trial, cap, end, Some((&best.1, i, j)))
                        && sol.0 < value - 1e-10
                    {
                        value = sol.0;
                        winner = Some(sol);
                        next = trial;
                    }
                }
            }
            if next == counts {
                break;
            }
            counts = next;
            best = winner?;
        }
        let mut out = vec![];
        for (t, ids) in realize(counts)?.into_iter().enumerate() {
            for (k, j) in ids.into_iter().enumerate() {
                out.push((
                    j,
                    best.1[t]
                        .iter()
                        .skip(k * cap)
                        .take(cap)
                        .copied()
                        .filter(|&i| i < self.sizes.len())
                        .collect(),
                ));
            }
        }
        Some(out)
    }
}

// Successive shortest augmenting paths. Contract assigned jobs into
// residual moves between facility types and keep the cheapest witness.
fn transport(
    c: &[Vec<f64>],
    counts: &[usize],
    cap: usize,
    end: Option<Instant>,
    transfer: Option<(&[Vec<usize>], usize, usize)>,
) -> Option<(f64, Vec<Vec<usize>>)> {
    let m = c.len();
    let n = c[0].len();
    let mut sets = transfer.map_or_else(|| vec![Vec::new(); m], |(sets, _, _)| sets.to_vec());
    let mut dist = vec![0.; m];
    let mut prev = vec![None; m];
    for i in 0..if transfer.is_some() { cap } else { n } {
        if i % 32 == 0 && end.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        for t in 0..m {
            dist[t] = if let Some((_, from, _)) = transfer {
                if t == from { 0. } else { f64::INFINITY }
            } else {
                c[t][i]
            };
            prev[t] = None;
        }
        let mut active = vec![true; m];
        for _ in 0..m {
            let mut changed = false;
            for t in 0..m {
                if !active[t] {
                    continue;
                }
                active[t] = false;
                for (k, &j) in sets[t].iter().enumerate() {
                    let base = dist[t] - c[t][j];
                    for u in 0..m {
                        let trial = base + c[u][j];
                        if trial < dist[u] - 1e-12 {
                            dist[u] = trial;
                            prev[u] = Some((t, k));
                            active[u] = true;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        let mut a = if let Some((_, _, to)) = transfer {
            to
        } else {
            (0..m)
                .filter(|&t| sets[t].len() < counts[t] * cap)
                .min_by(|&a, &b| dist[a].total_cmp(&dist[b]))?
        };
        for _ in 0..m {
            let Some((b, k)) = prev[a] else {
                break;
            };
            if k >= sets[b].len() {
                return None;
            }
            let j = sets[b].swap_remove(k);
            sets[a].push(j);
            a = b;
        }
        if prev[a].is_some() {
            return None;
        }
        if let Some((_, from, _)) = transfer {
            if a != from {
                return None;
            }
        } else {
            sets[a].push(i);
        }
    }
    let value = sets
        .iter()
        .enumerate()
        .map(|(t, items)| items.iter().map(|&j| c[t][j]).sum::<f64>())
        .sum();
    Some((value, sets))
}
