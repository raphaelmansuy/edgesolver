//! Lagrangian lower bound for multi-item production planning. Recognize
//! disjoint stock balances, drop finite upper bounds, and dualize shared
//! capacity. Prices are heuristic, but every bound uses exact integer sums.
mod frontier;
use super::LinearProgram;
use crate::time::Instant;
const Q: i128 = 4096;
#[derive(Clone, Copy)]
struct Period {
    demand: i128,
    hold: i128,
    stock: usize,
    setup: usize,
    production: usize,
}

fn small(x: f64) -> bool {
    (0.0..=1e6).contains(&x) && x.fract() == 0.
}

pub(super) struct Relaxation {
    pub lower: f64,
    pub closed: bool,
    pub incumbent: Option<(f64, Vec<f64>)>,
}

/// A common production resource per period permits cheap primal recovery.
/// Move excess volume to an earlier period, charging intervening holding
/// costs and both changes of setup. A failed repair never affects the dual.
struct Resource {
    capacity: Vec<i128>,
    setup_load: Vec<i128>,
}
impl Resource {
    fn detect(lp: &LinearProgram, rows: &[usize], chains: &[Vec<Period>]) -> Option<Self> {
        if lp.num_vars > 2400 || chains.iter().any(|c| c.len() != rows.len()) {
            return None;
        }
        let mut index = vec![None; lp.num_vars];
        for c in chains {
            for (t, p) in c.iter().enumerate() {
                index[p.production] = Some((t, false));
                index[p.setup] = Some((t, true));
            }
        }
        let mut capacity = vec![0; rows.len()];
        let mut seen = vec![false; rows.len()];
        let mut setup_load = vec![0; lp.num_vars];
        for &i in rows {
            let mut time = None;
            let mut count = 0;
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                let j = lp.col_idx[k];
                let (t, setup) = index[j]?;
                if time.replace(t).is_some_and(|u| u != t) {
                    return None;
                }
                if setup {
                    setup_load[j] = lp.row_val[k] as i128;
                } else if lp.row_val[k] == 1. {
                    count += 1;
                } else {
                    return None;
                }
            }
            let t = time?;
            if count != chains.len() || seen[t] {
                return None;
            }
            seen[t] = true;
            capacity[t] = lp.uc[i] as i128;
        }
        Some(Self {
            capacity,
            setup_load,
        })
    }

    fn recover(
        &self,
        lp: &LinearProgram,
        chains: &[Vec<Period>],
        mut x: Vec<i128>,
        deadline: Option<Instant>,
    ) -> Option<(f64, Vec<f64>)> {
        let mut free = self.capacity.clone();
        for chain in chains {
            for (t, p) in chain.iter().enumerate() {
                free[t] -= x[p.production] + self.setup_load[p.setup] * x[p.setup];
            }
        }
        for t in (0..free.len()).rev() {
            while free[t] < 0 {
                if deadline.is_some_and(|d| Instant::now() >= d) {
                    return None;
                }
                let mut best = None;
                let mut score = f64::INFINITY;
                for chain in chains {
                    let src = chain[t];
                    let units = x[src.production];
                    if units == 0 {
                        continue;
                    }
                    let mut carry = 0;
                    for u in (0..t).rev() {
                        let dst = chain[u];
                        carry += dst.hold;
                        let open = 1 - x[dst.setup];
                        let avail = free[u] - open * self.setup_load[dst.setup];
                        if avail <= 0 {
                            continue;
                        }
                        let marginal =
                            carry + lp.c[dst.production] as i128 - lp.c[src.production] as i128;
                        for q in [units.min(avail).min(-free[t]), units.min(avail)] {
                            let close = i128::from(q == units);
                            let delta = marginal * q + open * lp.c[dst.setup] as i128
                                - close * lp.c[src.setup] as i128;
                            let gain = (q + close * self.setup_load[src.setup]).min(-free[t]);
                            let rate = delta as f64 / gain as f64;
                            if rate < score {
                                score = rate;
                                best = Some((src, dst, u, q));
                            }
                        }
                    }
                }
                let (src, dst, u, q) = best?;
                free[u] -= q + (1 - x[dst.setup]) * self.setup_load[dst.setup];
                x[dst.setup] = 1;
                x[dst.production] += q;
                x[src.production] -= q;
                x[src.setup] = i128::from(x[src.production] > 0);
                free[t] += q + (1 - x[src.setup]) * self.setup_load[src.setup];
            }
        }
        for chain in chains {
            let mut inventory = 0;
            for p in chain {
                inventory += x[p.production] - p.demand;
                x[p.stock] = inventory;
            }
        }
        let values: Vec<_> = x.into_iter().map(|v| v as f64).collect();
        let (err, obj) = super::eval_primal(lp, &values);
        (err == 0. && obj.is_finite()).then_some((obj, values))
    }
}

pub(super) fn bound(
    lp: &LinearProgram,
    deadline: Option<Instant>,
    remaining: &mut u64,
) -> Option<Relaxation> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n > 12_000
        || m > 12_000
        || n < 6
        || lp.c0 != 0.
        || lp.c.iter().any(|&x| !small(x))
        || lp.lx.iter().any(|&x| x < 0.)
        || lp.is_int.iter().filter(|&&i| i).count() * 3 != n
    {
        return None;
    }
    let mut setup = vec![None; n];
    let mut capacities = vec![];
    let mut balances = vec![];
    for i in 0..m {
        let k = lp.row_ptr[i];
        let end = lp.row_ptr[i + 1];
        if lp.lc[i] == lp.uc[i] {
            if !small(lp.uc[i]) || !(2..=3).contains(&(end - k)) {
                return None;
            }
            balances.push(i);
        } else if lp.uc[i] == 0. && end == k + 2 {
            let (a, b) = if lp.row_val[k] == 1. {
                (k, k + 1)
            } else {
                (k + 1, k)
            };
            let (x, y) = (lp.col_idx[a], lp.col_idx[b]);
            if lp.row_val[a] != 1.
                || lp.row_val[b] >= 0.
                || lp.is_int[x]
                || !lp.is_int[y]
                || setup[x].replace(y).is_some()
            {
                return None;
            }
        } else if small(lp.uc[i]) && lp.row_val[k..end].iter().all(|&v| small(v)) {
            capacities.push(i);
        } else {
            return None;
        }
    }
    // Each flow and switch must belong to exactly one period. A closing
    // stock can feed at most one later period, with no external supply.
    if balances.len() * 3 != n || capacities.is_empty() || capacities.len() > 256 {
        return None;
    }
    let mut closed = vec![None; n];
    let mut feeds = vec![None; n];
    let mut roots = vec![];
    let mut used = vec![false; n];
    for i in balances {
        let (mut output, mut production, mut input) = (None, None, None);
        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
            let j = lp.col_idx[k];
            if lp.is_int[j] {
                return None;
            }
            match (lp.row_val[k], setup[j]) {
                (1., Some(y)) if production.is_none() => production = Some((j, y)),
                (1., None) if input.is_none() => input = Some(j),
                (-1., None) if output.is_none() => output = Some(j),
                _ => return None,
            }
        }
        let stock = output?;
        let (x, y) = production?;
        for j in [stock, x, y] {
            if std::mem::replace(&mut used[j], true) {
                return None;
            }
        }
        closed[stock] = Some(Period {
            demand: lp.uc[i] as i128,
            stock,
            hold: lp.c[stock] as i128,
            setup: y,
            production: x,
        });
        if let Some(prev) = input {
            if feeds[prev].replace(stock).is_some() {
                return None;
            }
        } else {
            roots.push(stock);
        }
    }
    let mut chains = vec![];
    for root in roots {
        let mut chain = vec![];
        let mut cursor = Some(root);
        while let Some(j) = cursor {
            chain.push(closed[j].take()?);
            if chain.len() > 128 {
                return None;
            }
            cursor = feeds[j];
        }
        chains.push(chain);
    }
    if closed.iter().any(Option::is_some) {
        return None;
    }
    // With unlimited production, each demand can use its cheapest open
    // predecessor. Relative costs of two open periods are independent of
    // the delivery date. An optimum therefore partitions time into lots.
    let mut prices = vec![0i128; capacities.len()];
    let mut cost = vec![0i128; n];
    let mut chosen = vec![0i128; n];
    let resource = Resource::detect(lp, &capacities, &chains);
    let mut incumbent: Option<(f64, Vec<f64>)> = None;
    let mut best = 0;
    for it in 0..80 {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        chosen.fill(0);
        for (v, &c) in cost.iter_mut().zip(&lp.c) {
            *v = c as i128 * Q;
        }
        let mut lower = 0;
        for (&i, &price) in capacities.iter().zip(&prices) {
            lower -= price * lp.uc[i] as i128;
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                cost[lp.col_idx[k]] += price * lp.row_val[k] as i128;
            }
        }
        for periods in &chains {
            let mut dp = [0i128; 129];
            let mut stop = [0usize; 128];
            for (i, p) in periods.iter().enumerate().rev() {
                dp[i] = if p.demand == 0 { dp[i + 1] } else { i128::MAX };
                let mut unit = cost[p.production];
                let mut lot = cost[p.setup];
                for (j, q) in periods.iter().enumerate().skip(i) {
                    lot += q.demand * unit;
                    if lot + dp[j + 1] < dp[i] {
                        dp[i] = lot + dp[j + 1];
                        stop[i] = j + 1;
                    }
                    // Omit nonnegative capacity prices on inventory. This
                    // further relaxes the priced problem and remains safe.
                    unit += q.hold * Q;
                }
            }
            lower += dp[0];
            let mut i = 0;
            while i < periods.len() {
                if stop[i] == 0 {
                    i += 1;
                    continue;
                }
                let p = periods[i];
                chosen[p.setup] = 1;
                chosen[p.production] = periods[i..stop[i]].iter().map(|p| p.demand).sum();
                i = stop[i];
            }
        }
        if let Some(r) = &resource
            && let Some(candidate) = r.recover(lp, &chains, chosen.clone(), deadline)
            && incumbent.as_ref().is_none_or(|(obj, _)| candidate.0 < *obj)
        {
            incumbent = Some(candidate);
        }
        best = best.max(lower);
        for (&i, p) in capacities.iter().zip(&mut prices) {
            let load: i128 = (lp.row_ptr[i]..lp.row_ptr[i + 1])
                .map(|k| chosen[lp.col_idx[k]] * lp.row_val[k] as i128)
                .sum();
            let cap = lp.uc[i] as i128;
            *p = (*p + (load - cap) * Q * 8 / (cap.max(1) * (it + 1))).clamp(0, Q * 1_000_000);
        }
    }
    if let Some(r) = &resource {
        let end = deadline.map(|d| {
            let now = Instant::now();
            now + d.saturating_duration_since(now) / 2
        });
        best = best.max(frontier::strengthen(
            lp,
            &chains,
            r,
            end,
            remaining,
            &mut incumbent,
        ));
    }
    // The relaxation with integer demands and costs has an integral
    // unpriced lot optimum, but shared resources can admit fractional flows.
    // Preserve the fractional bound, rounding downward on conversion.
    // Exact equality of scaled integers is required to close a proof.
    // Recovered integral vectors are checked again in the original LP.
    let closed = incumbent.as_ref().is_some_and(|(z, _)| {
        *z <= (1u64 << 52) as f64 && z.fract() == 0. && best == *z as i128 * Q
    });
    Some(Relaxation {
        closed,
        lower: (best as f64 / Q as f64).next_down(),
        incumbent,
    })
}
