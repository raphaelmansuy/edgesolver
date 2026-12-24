//! Exact fixed-charge flow. With a single source or sink and free transport,
//! every feasible flow connects all terminals. Conversely every connecting
//! subgraph contains an arborescence that can carry all demands when each
//! arc can carry their sum. With nonnegative activation costs and zero unit
//! costs the two optima coincide. Small general
//! networks use the forest recurrence below.
mod cuts;
use super::{LinearProgram, MipResult, checked_optimum};
use crate::time::Instant;
use std::{cmp::Reverse, collections::BinaryHeap};

#[derive(Clone, Copy)]
enum Step {
    Terminal,
    Split(usize),
    Arc(usize, usize),
}

pub(super) fn solve(
    lp: &LinearProgram,
    deadline: Option<Instant>,
    remaining: &mut u64,
) -> Option<MipResult> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if !(4..=60_000).contains(&n)
        || m > 60_000
        || lp.c0 != 0.
        || lp.is_int.iter().filter(|&&v| v).count() * 2 != n
        || lp.lx.iter().any(|&v| v != 0.)
    {
        return None;
    }
    // Limits keep the entire flow and objective reconstruction exact in f64.
    let mut pos = vec![];
    let mut neg = vec![];
    let mut link = vec![None; n];
    let mut total = 0_i64;
    let mut nodes = vec![];
    for i in 0..m {
        let b = lp.lc[i];
        if lp.uc[i] == b {
            if b.fract() != 0. || b.abs() > 1e9 {
                return None;
            }
            total += b as i64;
            nodes.push(i);
            if b > 0. {
                pos.push(i);
            } else if b < 0. {
                neg.push(i);
            }
        } else {
            let k = lp.row_ptr[i];
            if lp.row_ptr[i + 1] != k + 2 || b != f64::NEG_INFINITY || lp.uc[i] != 0. {
                return None;
            }
            let (a, b) = if lp.is_int[lp.col_idx[k]] {
                (k + 1, k)
            } else {
                (k, k + 1)
            };
            let (x, y) = (lp.col_idx[a], lp.col_idx[b]);
            if lp.is_int[x]
                || !lp.is_int[y]
                || lp.ux[y] != 1.
                || !(0.0..=1e9).contains(&lp.c[x])
                || lp.c[x].fract() != 0.
                || !(0.0..=1e9).contains(&lp.c[y])
                || lp.c[y].fract() != 0.
                || lp.row_val[a] != 1.
                || lp.col_ptr[y + 1] - lp.col_ptr[y] != 1
                || link[x].replace((y, -lp.row_val[b])).is_some()
            {
                return None;
            }
        }
    }
    if total != 0 || pos.is_empty() || neg.is_empty() {
        return None;
    }
    let forest =
        lp.c.iter()
            .zip(&lp.is_int)
            .any(|(&c, &int)| !int && c != 0.)
            || (neg.len() > 1 && pos.len() > 1);
    if forest && nodes.len() > 16 {
        return None;
    }
    let demand = pos.iter().map(|&i| lp.lc[i]).sum::<f64>();
    let orientation = if forest || neg.len() == 1 { 1. } else { -1. };
    let mut incoming = vec![Vec::new(); m];
    let mut switch = vec![0; n];
    for j in 0..n {
        if lp.is_int[j] {
            continue;
        }
        let (y, cap) = link[j]?;
        if cap < demand
            || lp.ux[j] < demand
            || cap.is_nan()
            || lp.ux[j].is_nan()
            || lp.col_ptr[j + 1] - lp.col_ptr[j] != 3
        {
            return None;
        }
        let (mut from, mut to) = (None, None);
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            let row = lp.row_idx[k];
            if lp.lc[row] == lp.uc[row] {
                let v = orientation * lp.col_val[k];
                if v == 1. {
                    to = Some(row);
                } else if v == -1. {
                    from = Some(row);
                } else {
                    return None;
                }
            }
        }
        incoming[to?].push((from?, j, lp.c[y] as u64));
        switch[j] = y;
    }

    if forest {
        return solve_forest(lp, &nodes, &incoming, &switch, demand, deadline);
    }
    let (source, terminals) = if neg.len() == 1 {
        (neg[0], pos)
    } else {
        (pos[0], neg)
    };
    if terminals.len() > 10 {
        return cuts::solve(
            lp, &incoming, &switch, source, terminals, deadline, remaining,
        );
    }
    let masks = 1usize << terminals.len();
    if masks * m > 1_200_000 || 3usize.pow(terminals.len() as u32) * m > 30_000_000 {
        return None;
    }
    // D[S,v] is the minimum activation cost from v to terminal subset S.
    // Split at the first branching vertex, then close under shortest paths
    // on reversed arcs. Each unordered bipartition is evaluated once.
    const INF: u64 = u64::MAX / 4;
    let mut dist = vec![INF; masks * m];
    let mut step = vec![Step::Terminal; masks * m];
    let mut queue = BinaryHeap::new();
    let mut loads = vec![0.; masks];
    for s in 1..masks {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        let base = s * m;
        let first = terminals[s.trailing_zeros() as usize];
        loads[s] = loads[s & (s - 1)] + lp.lc[first].abs();
        if s.is_power_of_two() {
            dist[base + first] = 0;
        }
        let mut a = (s - 1) & s;
        while a > 0 {
            let b = s ^ a;
            if a < b {
                break;
            }
            for v in 0..m {
                let d = dist[a * m + v] + dist[b * m + v];
                if d < dist[base + v] {
                    dist[base + v] = d;
                    step[base + v] = Step::Split(a);
                }
            }
            a = (a - 1) & s;
        }
        for v in 0..m {
            if dist[base + v] != INF {
                queue.push(Reverse((dist[base + v], v)));
            }
        }
        while let Some(Reverse((d, v))) = queue.pop() {
            if d != dist[base + v] {
                continue;
            }
            for &(u, j, cost) in &incoming[v] {
                let candidate = d + cost;
                if candidate < dist[base + u] {
                    dist[base + u] = candidate;
                    step[base + u] = Step::Arc(v, j);
                    queue.push(Reverse((candidate, u)));
                }
            }
        }
    }
    let optimum = dist[(masks - 1) * m + source];
    if optimum == INF {
        return None;
    }
    let mut x = vec![0.; n];
    let mut stack = vec![(masks - 1, source)];
    while let Some((s, v)) = stack.pop() {
        match step[s * m + v] {
            Step::Terminal => {}
            Step::Split(a) => {
                stack.push((a, v));
                stack.push((s ^ a, v));
            }
            Step::Arc(w, j) => {
                x[j] += loads[s];
                x[switch[j]] = 1.;
                stack.push((s, w));
            }
        }
    }
    checked_optimum(lp, x, optimum as f64)
}

// At fixed activations, remove flow cycles. A minimum-cost extreme flow
// without arc bounds is a forest (perturb along any undirected cycle).
// Every arc then carries at most total supply, so the checked capacities
// suffice. Nonnegative opening fees allow deleting all unused activations.
//
// D[S,v] joins S to an external vertex v. Remove v. We either have a
// partition into independent branches or a single branch rooted at w in S.
// Its signed net demand fixes the connecting flow. A balanced component
// may stand alone without a paid connection.
fn solve_forest(
    lp: &LinearProgram,
    nodes: &[usize],
    incoming: &[Vec<(usize, usize, u64)>],
    switch: &[usize],
    supply: f64,
    deadline: Option<Instant>,
) -> Option<MipResult> {
    const INF: u64 = u64::MAX / 4;
    let n = nodes.len();
    let masks = 1usize << (n - 1);
    let mut arcs = vec![vec![vec![]; n]; n];
    for (v, &row) in nodes.iter().enumerate() {
        for &(s, j, fee) in &incoming[row] {
            if (fee as f64 + lp.c[j] * supply) * n as f64 >= (1u64 << 52) as f64 {
                return None;
            }
            arcs[nodes.binary_search(&s).ok()?][v].push((j, fee, lp.c[j] as u64));
        }
    }
    let mut dp = vec![INF; masks * n];
    let mut step = vec![Step::Terminal; masks * n];
    let mut load = vec![0i64; masks];
    dp[..n].fill(0);
    for set in 1..masks {
        if set.is_multiple_of(32) && deadline.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        let first = set.trailing_zeros() as usize;
        let net = load[set & (set - 1)] + lp.lc[nodes[first]] as i64;
        load[set] = net;
        for v in 0..n {
            if set >> v & 1 != 0 {
                continue;
            }
            let slot = set * n + v;
            let mut best = INF;
            let mut how = Step::Terminal;
            let mut left = set;
            while left != 0 {
                let w = left.trailing_zeros() as usize;
                left &= left - 1;
                let prior = dp[(set ^ (1 << w)) * n + w];
                if net == 0 {
                    if prior < best {
                        best = prior;
                        how = Step::Arc(w, usize::MAX);
                    }
                } else {
                    let (a, b) = if net > 0 { (v, w) } else { (w, v) };
                    for &(j, fee, cost) in &arcs[a][b] {
                        let z = prior + fee + cost * net.unsigned_abs();
                        if z < best {
                            best = z;
                            how = Step::Arc(w, j);
                        }
                    }
                }
            }
            let mut a = (set - 1) & set;
            while a > set / 2 {
                let z = dp[a * n + v] + dp[(set ^ a) * n + v];
                if z < best {
                    best = z;
                    how = Step::Split(a);
                }
                a = (a - 1) & set;
            }
            dp[slot] = best;
            step[slot] = how;
        }
    }
    let z = *dp.last()?;
    if z == INF {
        return None;
    }
    let mut x = vec![0.; lp.num_vars];
    let mut stack = vec![(masks - 1, n - 1)];
    while let Some((s, v)) = stack.pop() {
        match step[s * n + v] {
            Step::Terminal => {}
            Step::Split(a) => {
                stack.push((a, v));
                stack.push((s ^ a, v));
            }
            Step::Arc(w, j) => {
                if j != usize::MAX {
                    x[j] = load[s].abs() as f64;
                    x[switch[j]] = 1.;
                }
                stack.push((s ^ (1 << w), w));
            }
        }
    }
    checked_optimum(lp, x, z as f64)
}
