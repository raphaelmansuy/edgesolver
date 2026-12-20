//! Exact fixed-charge network design with a single source or sink.
//! Every feasible flow connects all terminals. Conversely every connecting
//! subgraph contains an arborescence that can carry all demands when each
//! arc can carry their sum. With nonnegative activation costs and zero unit
//! costs the two optima coincide. Reject all other models.
use super::{LinearProgram, MipResult, checked_optimum};
use std::{cmp::Reverse, collections::BinaryHeap, time::Instant};

#[derive(Clone, Copy)]
enum Step {
    Terminal,
    Split(usize),
    Arc(usize, usize),
}

pub(super) fn solve(lp: &LinearProgram, deadline: Option<Instant>) -> Option<MipResult> {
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
    for i in 0..m {
        let b = lp.lc[i];
        if lp.uc[i] == b {
            if b.fract() != 0. || b.abs() > 1e9 {
                return None;
            }
            total += b as i64;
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
                || lp.c[x] != 0.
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
    let (source, terminals, orientation) = if neg.len() == 1 {
        (neg[0], pos, 1.)
    } else if pos.len() == 1 {
        (pos[0], neg, -1.)
    } else {
        return None;
    };
    let demand = lp.lc[source].abs();
    if terminals.len() > 10 {
        return None;
    }
    let masks = 1usize << terminals.len();
    if masks * m > 1_200_000 || 3usize.pow(terminals.len() as u32) * m > 30_000_000 {
        return None;
    }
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
