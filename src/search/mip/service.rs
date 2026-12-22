//! Project a covering or flow system onto clients and fixed-price suppliers.
//! Each client must be served by some open supplier. We may discard capacities,
//! side rows and gate requirements. We must account for every possible source,
//! including ungated ones. Costs and demands round DOWN on a dyadic grid.
//! The resulting certificate concerns only the original objective.
pub(super) mod location;
use super::{Instant, LinearProgram};
use std::{cmp::Reverse, collections::BinaryHeap, time::Duration};

const SCALE: i64 = 4096;
type Options = Vec<(usize, i64)>;

fn expired(end: Instant) -> bool {
    Instant::now() >= end
}

// For any client prices p >= 0, each supplier j must pay at most F_j
// towards sum_i (p_i - service_ij)+. A sequential raise stops at the
// next distance or the first tight supplier. Reserve slack across ties.
fn price(cost: &[i64], clients: &[Options], end: Instant) -> Option<Vec<i64>> {
    let mut slack = cost.to_vec();
    if clients.is_empty() {
        return None;
    }
    let mut prices = vec![0; clients.len()];
    let mut active: Vec<_> = (0..clients.len()).collect();
    let mut count = vec![0i64; slack.len()];
    for round in 0..128 {
        if active.is_empty() || expired(end) {
            break;
        }
        if round == 0 {
            for &i in &active {
                for &(j, d) in &clients[i] {
                    if d <= prices[i] {
                        count[j] += 1
                    }
                }
            }
        }
        let mut next = Vec::new();
        for (k, &i) in active.iter().enumerate() {
            if k % 64 == 0 && expired(end) {
                return Some(prices);
            }
            let p = prices[i];
            let mut raise = i64::MAX;
            let mut blocked = false;
            for &(j, d) in &clients[i] {
                if d > p {
                    raise = raise.min(d - p)
                } else {
                    let cap = if round == 0 {
                        slack[j] / count[j]
                    } else {
                        slack[j]
                    };
                    raise = raise.min(cap);
                    blocked |= slack[j] == 0;
                }
            }
            if blocked {
                continue;
            }
            prices[i] = p.checked_add(raise)?;
            for &(j, d) in &clients[i] {
                if d <= p {
                    slack[j] -= raise;
                    if round == 0 {
                        count[j] -= 1;
                    }
                }
            }
            next.push(i);
        }
        active = next;
    }
    Some(prices)
}

// Independently reprice every option before publishing, including after
// interruption. Search state (active set, slack and tie counts) is untrusted.
fn certify(mut cost: Vec<i64>, clients: &[Options], prices: &[i64]) -> Option<f64> {
    if clients.len() != prices.len() {
        return None;
    }
    let mut total = 0i64;
    for (&p, options) in prices.iter().zip(clients) {
        if p < 0 || options.is_empty() {
            return None;
        }
        total = total.checked_add(p)?;
        for &(j, d) in options {
            cost[j] = cost[j].checked_sub((p - d).max(0))?;
            if cost[j] < 0 {
                return None;
            }
        }
    }
    (total > 0 && total <= 1 << 53).then_some(total as f64 / SCALE as f64)
}

fn binary(lp: &LinearProgram, j: usize) -> bool {
    lp.is_int[j] && lp.ux[j] <= 1.
}
fn entries(lp: &LinearProgram, i: usize) -> std::ops::Range<usize> {
    lp.row_ptr[i]..lp.row_ptr[i + 1]
}

// A positive RHS requires at least one positive term, even with arbitrary
// coefficients, extra negative terms and upper sides.
fn covers(lp: &LinearProgram, end: Instant) -> Option<Vec<Options>> {
    let mut clients = vec![];
    for i in 0..lp.num_cons {
        if i % 256 == 0 && expired(end) {
            return None;
        }
        let sign = if lp.lc[i] > 0. {
            1.
        } else if lp.uc[i] < 0. {
            -1.
        } else {
            continue;
        };
        let mut choices = vec![];
        for k in entries(lp, i) {
            if sign * lp.row_val[k] > 0. {
                let j = lp.col_idx[k];
                if !binary(lp, j) {
                    choices.clear();
                    break;
                }
                choices.push((j, 0));
            }
        }
        if !choices.is_empty() {
            clients.push(choices)
        }
    }
    Some(clients)
}

// Follow implications x > 0 => y > 0, including continuous intermediates.
// Every retained label is a necessary binary switch. A bounded number of
// passes suffices for validity even with cycles or long paths.
fn gates(lp: &LinearProgram, cost: &[i64]) -> Vec<usize> {
    let free = lp.num_vars;
    let mut gate: Vec<_> = (0..free)
        .map(|j| if binary(lp, j) { j } else { free })
        .collect();
    let mut links = vec![];
    for i in 0..lp.num_cons {
        if entries(lp, i).len() != 2 {
            continue;
        }
        let k = lp.row_ptr[i];
        for (a, b) in [(k, k + 1), (k + 1, k)] {
            if (lp.uc[i] <= 0. && lp.row_val[a] > 0. && lp.row_val[b] < 0.)
                || (lp.lc[i] >= 0. && lp.row_val[a] < 0. && lp.row_val[b] > 0.)
            {
                links.push((lp.col_idx[a], lp.col_idx[b]));
            }
        }
    }
    for _ in 0..8 {
        let mut changed = false;
        for &(x, y) in &links {
            if cost[gate[y]] > cost[gate[x]] {
                gate[x] = gate[y];
                changed = true
            }
        }
        if !changed {
            break;
        }
    }
    gate
}

// Normalize a common row scale. Division can round a value just below
// an integer up to that integer. The fused residual checks the sign
// exactly here, since the integer product and RHS are both multiples
// of the smallest subnormal. We may always discard some demand.
fn demand(rhs: f64, scale: f64) -> Option<i64> {
    let q = rhs / scale;
    if !(1.0..=1e7).contains(&q) {
        return None;
    }
    let mut units = q.floor();
    if units.mul_add(scale, -rhs) > 0. {
        units -= 1.;
    }
    (units > 0.).then_some(units as i64)
}

// Keep uniformly scaled balances in which each flow supplies at most one node.
// Dropping a negative occurrence only relaxes a lower side. Keep at most
// one such occurrence, choosing between a local switch and upstream supply.
fn flows(lp: &LinearProgram, cost: &[i64], end: Instant) -> Option<Vec<Options>> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    let gate = gates(lp, cost);
    if !(0..n).any(|j| !binary(lp, j) && cost[gate[j]] > 0) {
        return None;
    }
    let mut head = vec![m; n];
    let mut tail = vec![m; n];
    let mut strength = vec![0; m + 1];
    let mut demands = vec![];
    let mut rows = vec![];
    for (i, score) in strength.iter_mut().enumerate().take(m) {
        let sign = if lp.lc[i] >= 0. {
            1.
        } else if lp.uc[i] <= 0. {
            -1.
        } else {
            continue;
        };
        let Some(first) = entries(lp, i).next() else {
            continue;
        };
        let scale = lp.row_val[first].abs();
        if scale == 0.
            || !scale.is_finite()
            || entries(lp, i).any(|k| {
                let j = lp.col_idx[k];
                lp.row_val[k].abs() != scale
                    || binary(lp, j)
                    || (sign * lp.row_val[k] > 0. && head[j] != m)
            })
        {
            continue;
        }
        let rhs = if sign > 0. { lp.lc[i] } else { -lp.uc[i] };
        if let Some(units) = demand(rhs, scale) {
            demands.push((i, units))
        }
        for k in entries(lp, i) {
            if sign * lp.row_val[k] > 0. {
                let j = lp.col_idx[k];
                head[j] = i;
                *score = (*score).max(cost[gate[j]]);
            }
        }
        rows.push((i, sign));
    }
    if demands.is_empty() {
        return None;
    }
    for (i, sign) in rows {
        for k in entries(lp, i) {
            let j = lp.col_idx[k];
            if sign * lp.row_val[k] < 0. && (tail[j] == m || strength[i] > strength[tail[j]]) {
                tail[j] = i;
            }
        }
    }
    let mut incoming = vec![vec![]; m];
    for j in 0..n {
        if head[j] != m {
            if cost[gate[j]] > strength[tail[j]] {
                tail[j] = m
            }
            incoming[head[j]].push(j);
        }
    }
    // Reverse shortest paths. Zero-cost cycles are harmless. The dummy
    // supplier n is always open. Ignoring unreachable demand is safe.
    let mut dist = vec![i64::MAX; m];
    let mut best = vec![i64::MAX; n + 1];
    let mut queue = BinaryHeap::new();
    let mut touched = vec![];
    let mut clients = vec![];
    let mut work = 4_000_000usize;
    for (start, units) in demands {
        if expired(end) {
            return None;
        }
        work = work.checked_sub(m)?;
        dist.fill(i64::MAX);
        dist[start] = 0;
        queue.push(Reverse((0, start)));
        while let Some(Reverse((d, i))) = queue.pop() {
            if d != dist[i] {
                continue;
            }
            work = work.checked_sub(incoming[i].len())?;
            for &j in &incoming[i] {
                let v = d.checked_add(cost[j])?;
                let t = tail[j];
                if t == m {
                    let g = gate[j];
                    if best[g] == i64::MAX {
                        touched.push(g)
                    }
                    best[g] = best[g].min(v);
                } else if v < dist[t] {
                    dist[t] = v;
                    queue.push(Reverse((v, t)));
                }
            }
        }
        if !touched.is_empty() {
            let mut options = vec![];
            for g in touched.drain(..) {
                options.push((g, best[g].checked_mul(units)?));
                best[g] = i64::MAX;
            }
            clients.push(options);
        }
    }
    Some(clients)
}

pub(super) fn bound(lp: &LinearProgram, deadline: Option<Instant>) -> Option<f64> {
    let n = lp.num_vars;
    if lp.c0 != 0.
        || n > 250_000
        || lp.num_cons > 100_000
        || lp.row_val.len() > 1_000_000
        || lp.lx.iter().any(|&v| v < 0. || !v.is_finite())
        || lp.c.iter().any(|&v| !(0.0..=1e8).contains(&v))
    {
        return None;
    }
    let now = Instant::now();
    let end = now
        + deadline.map_or(Duration::from_millis(80), |d| {
            (d.saturating_duration_since(now) / 20).min(Duration::from_millis(80))
        });
    if expired(end) {
        return None;
    }
    let cost: Vec<i64> =
        lp.c.iter()
            .map(|&v| (v * SCALE as f64) as i64)
            .chain([0])
            .collect();
    let clients = if (0..n).all(|j| binary(lp, j)) {
        covers(lp, end)?
    } else {
        if lp.row_val.len() > 150_000 {
            return None;
        }
        flows(lp, &cost, end)?
    };
    let prices = price(&cost, &clients, end)?;
    certify(cost, &clients, &prices)
}

#[cfg(test)]
mod tests;
