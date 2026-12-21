//! Project paired assignment indicators onto legal start times. Each start
//! occupies a set of resource slots plus a mutual exclusion (spread) row.
//! Reconstruct the auxiliary variables by propagation on the original LP.
use super::super::{eval_primal, fbbt};
use super::{Instant, LinearProgram, Rng, row};
struct Choice {
    col: usize,
    slots: Vec<usize>,
}

pub(super) fn build(lp: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<Vec<f64>> {
    if !lp.is_int.iter().all(|&b| b) || lp.c.iter().filter(|&&v| v != 0.).count() != 1 {
        return None;
    }
    let mut start = vec![false; lp.num_vars];
    for i in 0..lp.num_cons {
        if lp.lc[i] == 0. && lp.uc[i] == 0. && lp.row_ptr[i + 1] - lp.row_ptr[i] == 3 {
            let mut it = row(lp, i);
            if let (Some((_, 1.)), Some((_, 1.)), Some((j, -2.))) =
                (it.next(), it.next(), it.next())
            {
                start[j] = true
            }
        }
    }
    if start.iter().filter(|&&b| b).count() < 20 {
        return None;
    }
    let mut lo = lp.lx.clone();
    let mut hi = lp.ux.clone();
    if !fbbt(lp, &mut lo, &mut hi) {
        return None;
    }
    let mut kind = vec![None; lp.num_vars];
    let mut slots = vec![vec![]; lp.num_vars];
    let mut jobs = vec![];
    for i in 0..lp.num_cons {
        let a = lp.row_ptr[i];
        let b = lp.row_ptr[i + 1];
        if a == b || !start[lp.col_idx[a]] {
            continue;
        }
        let j = lp.col_idx[b - 1];
        if !start[j] && lp.uc[i] == 0. && lp.col_idx[a..b - 1].iter().all(|&k| start[k]) {
            if lp.row_val[b - 1] == -1. && lp.row_val[a..b - 1].iter().all(|&v| v == 1.) {
                for (k, _) in row(lp, i).take(b - a - 1) {
                    kind[k] = Some(i)
                }
            } else if lp.row_val[b - 1] == 1. && lp.row_val[a..b - 1].iter().all(|&v| v == -1.) {
                for (k, _) in row(lp, i).take(b - a - 1) {
                    slots[k].push(i);
                    if hi[j] == 0. {
                        hi[k] = 0.
                    }
                }
            }
        } else if lp.uc[i] == 1. && row(lp, i).all(|(k, v)| start[k] && v == 1.) {
            for (k, _) in row(lp, i) {
                slots[k].push(i)
            }
        } else if lp.uc[i] == lp.lc[i]
            && lp.uc[i] < 0.
            && row(lp, i).all(|(k, v)| start[k] && matches!(v, -1. | -2.))
        {
            jobs.push(i)
        }
    }
    if jobs.is_empty() {
        return None;
    }
    // Match each "day used" OR to its two one-hot entry and exit
    // equations. An occupied day starts at its first occupied slot and
    // ends at its last. The intermediate idle states then propagate.
    let mut days = vec![];
    for i in 1..lp.num_cons {
        if lp.lc[i] != 0. || lp.uc[i] != 0. || lp.lc[i - 1] != 1. || lp.uc[i - 1] != 1. {
            continue;
        }
        let Some((p, 1.)) = row(lp, i).next() else {
            continue;
        };
        let input: Vec<_> = row(lp, i).skip(1).map(|(k, _)| k).collect();
        let output: Vec<_> = row(lp, i - 1).skip(1).map(|(k, _)| k).collect();
        if input.len() < 2 || output.len() != input.len() {
            continue;
        }
        for &a in &lp.row_idx[lp.col_ptr[p]..lp.col_ptr[p + 1]] {
            if lp.uc[a] == 0.
                && lp.lc[a].is_infinite()
                && lp.row_ptr[a + 1] - lp.row_ptr[a] == input.len() + 1
                && row(lp, a).all(|(k, c)| c == if k == p { 1. } else { -1. })
            {
                let slots: Vec<_> = row(lp, a)
                    .filter_map(|(k, _)| (k != p).then_some(k))
                    .collect();
                days.push((slots, input, output));
                break;
            }
        }
    }
    let mut tasks = vec![];
    for i in jobs {
        let mut remaining = -lp.uc[i];
        let mut options = std::collections::BTreeMap::new();
        for (k, v) in row(lp, i) {
            if hi[k] >= 1. && !slots[k].is_empty() {
                options
                    .entry((v as i32, kind[k]?))
                    .or_insert_with(Vec::new)
                    .push(Choice {
                        col: k,
                        slots: slots[k].clone(),
                    });
            }
        }
        for ((v, _), group) in options {
            if remaining >= -f64::from(v) {
                tasks.push(group);
                remaining += f64::from(v)
            }
        }
        if remaining != 0. {
            return None;
        }
    }
    if tasks.is_empty() {
        return None;
    }
    let mut loads = vec![0i32; lp.num_cons];
    let mut plan = vec![0; tasks.len()];
    let mut best = None;
    let mut best_cost = f64::INFINITY;
    let mut conflicts = vec![];
    for step in 0..1_000_000 {
        if step % 256 == 0 && Instant::now() >= end {
            break;
        }
        if step % 10000 == 0 {
            loads.fill(0);
            for (t, g) in tasks.iter().enumerate() {
                plan[t] = rng.index(g.len());
                for &s in &g[plan[t]].slots {
                    loads[s] += 1
                }
            }
        }
        conflicts.clear();
        for (t, g) in tasks.iter().enumerate() {
            if g[plan[t]].slots.iter().any(|&s| loads[s] > 1) {
                conflicts.push(t)
            }
        }
        if conflicts.is_empty() {
            let mut l = lo.clone();
            let mut u = hi.clone();
            for (j, &b) in start.iter().enumerate() {
                if b {
                    l[j] = 0.;
                    u[j] = 0.
                }
            }
            for (t, g) in tasks.iter().enumerate() {
                let j = g[plan[t]].col;
                l[j] = 1.;
                u[j] = 1.;
            }
            if !fbbt(lp, &mut l, &mut u) {
                return best;
            }
            for (day, begin, finish) in &days {
                if let Some(a) = day.iter().position(|&j| l[j] == 1.) {
                    let b = day.iter().rposition(|&j| l[j] == 1.)?;
                    for j in [begin[a], finish[b]] {
                        l[j] = 1.;
                        u[j] = 1.;
                    }
                }
            }
            if !fbbt(lp, &mut l, &mut u) {
                return best;
            }
            let (error, cost) = eval_primal(lp, &l);
            if error <= 1e-7 && cost < best_cost {
                best_cost = cost;
                best = Some(l);
            }
            if error > 1e-7 {
                return best;
            }
            conflicts.push(rng.index(tasks.len()));
        }
        let t = conflicts[rng.index(conflicts.len())];
        let group = &tasks[t];
        for &s in &group[plan[t]].slots {
            loads[s] -= 1
        }
        let mut score = f64::INFINITY;
        let mut next = plan[t];
        let noise = if rng.unit() < 0.04 { 4. } else { 0.95 };
        for (k, option) in group.iter().enumerate() {
            if k == plan[t] {
                continue;
            }
            let d = option.slots.iter().map(|&s| loads[s]).sum::<i32>() as f64 + noise * rng.unit();
            if d < score {
                score = d;
                next = k
            }
        }
        plan[t] = next;
        for &s in &group[next].slots {
            loads[s] += 1
        }
    }
    best
}
