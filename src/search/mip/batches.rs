//! Finite fixed-charge quantities. Project private integer recipes onto
//! their attainable amounts. Only shared resource rows enter the LP.
use super::{LinearProgram, LpStatus, MipResult, Status, solve_dual_simplex};
use crate::time::Instant;
use std::{cmp::Reverse, collections::BinaryHeap};

type Level = (f64, Vec<(usize, f64)>);
type Domain = Vec<(u8, u8)>;
type Frontier = BinaryHeap<Reverse<(u64, Domain)>>;

fn branch(queue: &mut Frontier, mut domain: Domain, i: usize, m: u8, lb: f64) {
    let bits = if lb > 0. { lb.to_bits() } else { 0 };
    let mut left = domain.clone();
    left[i].1 = m;
    domain[i].0 = m + 1;
    queue.push(Reverse((bits, left)));
    queue.push(Reverse((bits, domain)));
}

struct Batch {
    amount: usize,
    gate: usize,
    levels: Vec<Level>,
}

fn detect(p: &LinearProgram) -> Option<(Vec<Batch>, Vec<usize>, LinearProgram)> {
    if p.num_vars > 2000
        || p.num_cons > 2000
        || p.row_val.len() > 50000
        || p.c0 < 0.
        || !p.c0.is_finite()
        || p.lx.iter().any(|&v| v < 0.)
        || p.c.iter().any(|&c| !(0.0..=1e12).contains(&c))
    {
        return None;
    }
    let mut hidden = vec![false; p.num_vars];
    let mut omit = vec![false; p.num_cons];
    let mut groups = vec![];
    for i in 0..p.num_cons {
        let range = p.row_ptr[i]..p.row_ptr[i + 1];
        if !(2..=5).contains(&range.len()) || p.lc[i] != 0. || p.uc[i] != 0. {
            continue;
        }
        let mut amounts = range
            .clone()
            .filter(|&k| !p.is_int[p.col_idx[k]] && p.row_val[k] == 1.);
        let Some(k) = amounts.next() else {
            continue;
        };
        let amount = p.col_idx[k];
        if amounts.next().is_some() || p.c[amount] != 0. || p.lx[amount] != 0. {
            continue;
        }
        // At most four terms of size 64 * 10^9. All sums are
        // exact integers in binary64. Keep one lifting plan per value.
        let mut levels = vec![(0., Vec::new())];
        for t in range.filter(|&t| t != k) {
            let j = p.col_idx[t];
            let a = -p.row_val[t];
            if !p.is_int[j]
                || hidden[j]
                || p.c[j] != 0.
                || p.lx[j] != 0.
                || !(1.0..=1e9).contains(&a)
                || a.fract() != 0.
                || !(0.0..=64.).contains(&p.ux[j])
                || p.ux[j].fract() != 0.
                || (p.ux[j] as usize + 1) * levels.len() > 128
            {
                return None;
            }
            hidden[j] = true;
            let old = levels.len();
            for v in 1..=p.ux[j] as usize {
                for r in 0..old {
                    let (q, mut plan) = levels[r].clone();
                    plan.push((j, v as f64));
                    levels.push((q + a * v as f64, plan));
                }
            }
        }
        levels.sort_by(|a, b| a.0.total_cmp(&b.0));
        levels.dedup_by(|a, b| a.0 == b.0);
        let (gate, row) = (p.col_ptr[amount]..p.col_ptr[amount + 1]).find_map(|t| {
            let r = p.row_idx[t];
            let b = p.row_ptr[r];
            if p.row_ptr[r + 1] - b != 2 || p.uc[r] != 0. || p.col_val[t] <= 0. {
                return None;
            }
            let h = b + usize::from(p.col_idx[b] == amount);
            let y = p.col_idx[h];
            (p.row_val[h] < 0. && p.is_int[y] && p.lx[y] == 0. && p.ux[y] == 1. && p.c[y] > 0.)
                .then_some((y, r))
        })?;
        if hidden[gate] || groups.iter().any(|g: &Batch| g.amount == amount) {
            return None;
        }
        hidden[gate] = true;
        omit[row] = true;
        omit[i] = true;
        groups.push(Batch {
            amount,
            gate,
            levels,
        });
    }
    if groups.is_empty() || groups.len() > 256 {
        return None;
    }
    let mut keep: Vec<_> = groups.iter().map(|g| g.amount).collect();
    let mut idx = vec![usize::MAX; p.num_vars];
    for (j, &col) in keep.iter().enumerate() {
        idx[col] = j;
    }
    for j in 0..p.num_vars {
        if hidden[j] || idx[j] != usize::MAX {
            continue;
        }
        if p.is_int[j] {
            if p.lx[j] != 0. {
                return None;
            }
            continue;
        }
        if !p.ux[j].is_finite() || p.c[j] != 0. {
            return None;
        }
        idx[j] = keep.len();
        keep.push(j);
    }
    let (mut lo, mut hi, mut triples) = (vec![], vec![], vec![]);
    for (r, &skip) in omit.iter().enumerate() {
        if skip {
            continue;
        }
        let row = p.row_ptr[r]..p.row_ptr[r + 1];
        // Dropping a private singleton only relaxes the lower bound.
        // Every lifted incumbent is checked against all original rows.
        if row.len() == 1 && idx[p.col_idx[row.start]] == usize::MAX {
            continue;
        }
        for k in row {
            let j = idx[p.col_idx[k]];
            if j == usize::MAX {
                return None;
            }
            triples.push((lo.len(), j, p.row_val[k]));
        }
        lo.push(p.lc[r]);
        hi.push(p.uc[r]);
    }
    if lo.is_empty() || lo.len() > 48 {
        return None;
    }
    let pick = |v: &[f64]| keep.iter().map(|&j| v[j]).collect();
    let lp = LinearProgram::from_triplets(
        keep.len(),
        lo.len(),
        p.c0,
        pick(&p.c),
        pick(&p.lx),
        pick(&p.ux),
        lo,
        hi,
        vec![false; keep.len()],
        vec![],
        triples,
    );
    Some((groups, keep, lp))
}

pub(super) fn solve(p: &LinearProgram, end: Option<Instant>, limit: u64) -> Option<MipResult> {
    let (groups, keep, mut lp) = detect(p)?;
    let mut result = MipResult::unknown(p.num_vars);
    let ranges: Vec<_> = groups
        .iter()
        .map(|g| (0u8, (g.levels.len() - 1) as u8))
        .collect();
    // Every objective term is nonnegative. Positive floating point bit
    // patterns sort exactly like their values, including the zero root.
    let mut queue = BinaryHeap::from([Reverse((0u64, ranges))]);
    // Retain every terminal lower bound, including nodes where
    // a numerical failure prevents further branching or lifting.
    let mut closed = f64::INFINITY;
    while result.nodes < limit.min(60000) && end.is_none_or(|d| Instant::now() < d) {
        let Some(Reverse((bits, domain))) = queue.pop() else {
            break;
        };
        let parent = f64::from_bits(bits);
        if parent >= result.primal_obj {
            break;
        }
        lp.c0 = p.c0;
        for (i, g) in groups.iter().enumerate() {
            let (l, u) = domain[i];
            lp.lx[i] = g.levels[l as usize].0;
            lp.ux[i] = g.levels[u as usize].0.min(p.ux[g.amount]);
            if l > 0 {
                // Activation is mandatory throughout the interval.
                lp.c0 = (lp.c0 + p.c[g.gate]).next_down();
                lp.c[i] = 0.;
            } else if u > 0 {
                // Convex envelope of a fixed fee over [0,maximum].
                lp.c[i] = (p.c[g.gate] / g.levels[u as usize].0).next_down().max(0.);
            } else {
                lp.c[i] = 0.;
            }
        }
        result.nodes += 1;
        if lp.lx.iter().zip(&lp.ux).any(|(l, u)| l > u) {
            continue;
        }
        let Some(sr) = solve_dual_simplex(&lp, None, None, None, 1000, false, end) else {
            closed = closed.min(parent);
            continue;
        };
        result.lp_iters += sr.sol.iterations as u64;
        if sr.sol.status == LpStatus::Infeasible {
            // A failed basis or numerical status cannot discard a branch.
            let mut impossible = false;
            if let Some(mut ray) = sr.farkas_y {
                lp.c.fill(0.);
                lp.c0 = 0.;
                for factor in [1., -1.] {
                    for v in &mut ray {
                        *v *= factor;
                    }
                    let z = lp.safe_dual_bound(&ray, &lp.lx, &lp.ux);
                    if z.is_finite() && z > 0. {
                        impossible = true;
                        break;
                    }
                }
            }
            if !impossible {
                if let Some((i, &(l, u))) = domain
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| d.1 > d.0)
                    .max_by_key(|(_, d)| d.1 - d.0)
                {
                    let m = l + (u - l) / 2;
                    branch(&mut queue, domain, i, m, parent);
                } else {
                    closed = closed.min(parent);
                }
            }
            continue;
        }
        let mut lb = parent;
        if sr.sol.safe_dual_bound.is_finite() {
            lb = lb.max(sr.sol.safe_dual_bound);
        }
        if lb >= result.primal_obj {
            continue;
        }
        if sr.sol.status != LpStatus::Optimal {
            closed = closed.min(lb);
            break;
        }
        let mut split = None;
        let mut best = 0.;
        for (i, g) in groups.iter().enumerate() {
            let (l, u) = domain[i];
            if l == u {
                continue;
            }
            let x = sr.sol.x[i];
            let a = g.levels[l as usize].0;
            let b = g.levels[u as usize].0;
            if !x.is_finite() || x <= a + 1e-8 || x >= b - 1e-8 {
                continue;
            }
            let mid = if l == 0 {
                0
            } else {
                g.levels.partition_point(|v| v.0 <= x) as u8 - 1
            };
            if l > 0 && (x - g.levels[mid as usize].0).abs() < 1e-8 {
                continue;
            }
            let score = p.c[g.gate] * ((x - a).min(b - x) / (b - a));
            if score > best {
                best = score;
                split = Some((i, mid));
            }
        }
        if let Some((i, m)) = split {
            branch(&mut queue, domain, i, m, lb);
        } else {
            closed = closed.min(lb);
            let mut x = vec![0.; p.num_vars];
            for (&col, &v) in keep.iter().zip(&sr.sol.x) {
                x[col] = v;
            }
            for g in &groups {
                let v = x[g.amount];
                let (q, plan) = g
                    .levels
                    .iter()
                    .min_by(|a, b| (a.0 - v).abs().total_cmp(&(b.0 - v).abs()))?;
                x[g.amount] = *q;
                x[g.gate] = f64::from(*q > 0.);
                for &(col, z) in plan {
                    x[col] = z;
                }
            }
            if x.iter().all(|v| v.is_finite()) {
                result.offer(p, x);
            }
        }
    }
    let live = queue
        .peek()
        .map_or(result.primal_obj, |n| f64::from_bits(n.0.0));
    result.retain_bound(live.min(closed).min(result.primal_obj));
    if result.status == Status::Feasible && result.primal_obj - result.dual_bound <= 1e-7 {
        result.status = Status::Optimal;
    }
    Some(result)
}
