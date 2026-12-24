//! Bounds based on intersections in 0/1 incidence matrices.
use super::{LinearProgram, LinearRow};

/// Each row can cover at most one selected column. Of the columns
/// hitting a triple of rows at least twice, at most one can be used.
pub(super) fn partition(lp: &LinearProgram) -> Option<Vec<u64>> {
    if !(3..=48).contains(&lp.num_cons)
        || !(128..=12000).contains(&lp.num_vars)
        || lp.row_val.iter().any(|&v| v != 1.)
        || lp.lc != lp.uc
        || lp.uc.iter().any(|&v| v != 1.)
        || (0..lp.num_vars).any(|j| !lp.is_int[j] || lp.lx[j] != 0. || lp.ux[j] != 1.)
    {
        return None;
    }
    Some(
        (0..lp.num_vars)
            .map(|j| {
                lp.row_idx[lp.col_ptr[j]..lp.col_ptr[j + 1]]
                    .iter()
                    .fold(0u64, |m, &i| m | (1 << i))
            })
            .collect(),
    )
}

pub(super) fn triples(m: usize, masks: &[u64], x: &[f64]) -> Vec<LinearRow> {
    let support: Vec<_> = masks.iter().zip(x).filter(|(_, v)| **v > 1e-8).collect();
    let mut candidates = Vec::new();
    for i in 0..m {
        for j in 0..i {
            for k in 0..j {
                let t = (1u64 << i) | (1 << j) | (1 << k);
                let value = support
                    .iter()
                    .filter(|(a, _)| (**a & t).count_ones() >= 2)
                    .map(|(_, v)| **v)
                    .sum::<f64>();
                if value > 1.00001 {
                    candidates.push((value, t));
                }
            }
        }
    }
    candidates.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    candidates
        .iter()
        .take(16)
        .map(|&(_, t)| {
            let terms = masks
                .iter()
                .enumerate()
                .filter(|(_, a)| (**a & t).count_ones() >= 2)
                .map(|(j, _)| (j, 1.))
                .collect();
            (terms, f64::NEG_INFINITY, 1.)
        })
        .collect()
}

/// Embed the packing graph in a sign cube. Distances in the graph of
/// maximum overlap only propose coordinates. Check all nonconflicting
/// pairs directly, so no assumption of regularity enters the proof.
pub(super) fn packing(lp: &LinearProgram) -> Option<f64> {
    let n = lp.num_vars;
    if !(16..=2048).contains(&n)
        || lp.num_cons != n
        || lp.c0 != 0.
        || lp.c.iter().any(|&v| v != -1.)
        || lp.row_val.iter().any(|&v| v != 1.)
        || lp.uc.iter().any(|&v| v != 1.)
        || (0..n).any(|j| {
            !lp.is_int[j]
                || lp.lx[j] != 0.
                || lp.ux[j] != 1.
                || lp.row_ptr[j + 1] - lp.row_ptr[j] > 96
        })
    {
        return None;
    }
    let mut overlap = vec![0u16; n * n];
    for i in 0..n {
        let cols = &lp.col_idx[lp.row_ptr[i]..lp.row_ptr[i + 1]];
        for &j in cols {
            for &k in cols {
                if j != k {
                    overlap[j * n + k] += 1;
                }
            }
        }
    }
    let peak = *overlap.iter().max()?;
    if peak == 0 {
        return None;
    }
    let distances = |root: usize| {
        let mut d = vec![n; n];
        let mut queue = vec![root];
        d[root] = 0;
        let mut head = 0;
        while head < queue.len() {
            let j = queue[head];
            head += 1;
            for k in 0..n {
                if d[k] == n && overlap[j * n + k] == peak {
                    d[k] = d[j] + 1;
                    queue.push(k);
                }
            }
        }
        d
    };
    let origin = distances(0);
    let radius = *origin.iter().max()?;
    let anchors: Vec<_> = (0..n).filter(|&j| origin[j] == radius).collect();
    let width = anchors.len();
    if radius == n || !(2..=64).contains(&width) {
        return None;
    }
    let mut labels = vec![0u64; n];
    for (b, j) in anchors.into_iter().enumerate() {
        let d = distances(j);
        for k in 0..n {
            if d[k] + origin[k] > radius {
                labels[k] |= 1 << b;
            }
        }
    }
    let mut delta = width;
    for i in 0..n {
        for j in 0..i {
            if overlap[i * n + j] == 0 {
                delta = delta.min((labels[i] ^ labels[j]).count_ones() as usize);
                if 2 * delta <= width {
                    return None;
                }
            }
        }
    }
    // Across s selected columns, each coordinate separates at most
    // s^2/4 pairs. Hence delta*s*(s-1)/2 <= width*s^2/4.
    Some(-((2 * delta / (2 * delta - width)) as f64))
}

/// Every completion covers each remaining row exactly once. Thus reduced
/// costs compare complete covers up to an additive constant. On partial
/// covers they give a cheap ranking for a bounded beam of distinct masks.
pub(super) fn improve(
    lp: &LinearProgram,
    masks: &[u64],
    result: &mut super::MipResult,
    end: Option<crate::time::Instant>,
) {
    let y = super::cut_pool::optimize((11, 10), lp.clone(), result, end, |x| {
        triples(lp.num_cons, masks, x)
    });
    if y.is_empty() {
        return;
    }
    let prices: Vec<_> = (0..lp.num_vars)
        .map(|j| lp.reduced_interval(j, &y).0)
        .collect();
    let all = (1u64 << lp.num_cons) - 1;
    // Meet in the middle on four-column covers. Disjoint pairs sharing
    // a union mask have identical completion sets, so keep the cheapest.
    if masks.iter().map(|m| m.count_ones()).max().unwrap_or(0) * 4 >= lp.num_cons as u32 {
        let mut pairs = std::collections::HashMap::<u64, (f64, usize, usize)>::new();
        let mut best = f64::INFINITY;
        let mut chosen = None;
        for (i, &a) in masks.iter().enumerate() {
            if pairs.len() >= 650_000 || end.is_some_and(|d| crate::time::Instant::now() >= d) {
                break;
            }
            for (j, &b) in masks[..i].iter().enumerate() {
                if a & b != 0 || a == 0 || b == 0 {
                    continue;
                }
                let cost = lp.c[i] + lp.c[j];
                if let Some(&(c, k, l)) = pairs.get(&(all ^ (a | b)))
                    && c + cost < best
                {
                    best = c + cost;
                    chosen = Some([i, j, k, l]);
                }
                let old = pairs.entry(a | b).or_insert((cost, i, j));
                if cost < old.0 {
                    *old = (cost, i, j);
                }
            }
        }
        if let Some(set) = chosen {
            let mut x = vec![0.; lp.num_vars];
            for j in set {
                x[j] = 1.;
            }
            result.offer(lp, x);
        }
    }
    let mut beam = vec![(0u64, 0., Vec::<usize>::new())];
    for _ in 0..lp.num_cons {
        let mut next = Vec::new();
        for (id, (covered, cost, _)) in beam.iter().enumerate() {
            if end.is_some_and(|d| crate::time::Instant::now() >= d) {
                return;
            }
            let i = covered.trailing_ones() as usize;
            for &j in &lp.col_idx[lp.row_ptr[i]..lp.row_ptr[i + 1]] {
                if masks[j] & covered == 0 {
                    next.push((covered | masks[j], cost + prices[j], id, j));
                }
            }
        }
        next.sort_unstable_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.total_cmp(&b.1)));
        next.dedup_by_key(|v| v.0);
        if let Some(&(mask, _, id, j)) = next.last()
            && mask == all
        {
            let mut x = vec![0.; lp.num_vars];
            for &k in &beam[id].2 {
                x[k] = 1.;
            }
            x[j] = 1.;
            result.offer(lp, x);
            next.pop();
        }
        if next.is_empty() {
            break;
        }
        if next.len() > 320 {
            next.select_nth_unstable_by(320, |a, b| a.1.total_cmp(&b.1));
            next.truncate(320);
        }
        beam = next
            .into_iter()
            .map(|(mask, cost, id, j)| {
                let mut cols = beam[id].2.clone();
                cols.push(j);
                (mask, cost, cols)
            })
            .collect();
    }
}
