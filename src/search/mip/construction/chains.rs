//! For chains z[k] >= z[k-1] + x[k] - 1, nonnegative minimum
//! slacks encode a prefix AND. Selecting the zeroes of x is a p-median
//! problem. Cache the first and second cheapest choice for each chain.
mod median;
use super::{Instant, LinearProgram, Proposal, Rng, row, unique_columns};

pub(super) fn build(
    lp: &LinearProgram,
    rng: &mut Rng,
    end: Instant,
    extended: Instant,
) -> Option<Proposal> {
    if lp.num_cons == 0
        || lp.num_vars != lp.num_cons + lp.is_int.iter().filter(|&&b| b).count() - 1
        || lp.c.iter().any(|&c| c <= 0.)
    {
        return None;
    }
    let eq = (0..lp.num_cons).find(|&i| lp.lc[i] == lp.uc[i])?;
    let vars: Vec<_> = row(lp, eq)
        .map(|(j, a)| (a == 1. && lp.is_int[j]).then_some(j))
        .collect::<Option<_>>()?;
    let n = vars.len();
    let p = n.checked_sub(lp.uc[eq] as usize)?;
    if !(4..=300).contains(&n) || !(1..n).contains(&p) {
        return None;
    }
    let mut pos = vec![usize::MAX; lp.num_vars];
    for (i, &j) in vars.iter().enumerate() {
        pos[j] = i
    }
    let mut successor = vec![None; lp.num_vars];
    let mut chains = vec![];
    for i in 0..lp.num_cons {
        if i == eq {
            continue;
        }
        if lp.uc[i] != 1. || lp.row_ptr[i + 1] - lp.row_ptr[i] != 3 {
            return None;
        }
        let mut z = None;
        let mut prev = None;
        let mut sites = vec![];
        for (j, a) in row(lp, i) {
            if a == 1. && pos[j] != usize::MAX {
                sites.push(pos[j])
            } else if a == 1. {
                prev = Some(j)
            } else if a == -1. && !lp.is_int[j] {
                z = Some(j)
            } else {
                return None;
            }
        }
        let j = z?;
        match *sites.as_slice() {
            [a, b] => chains.push(vec![(a, None), (b, Some(j))]),
            [a] => {
                if successor[prev?].replace((a, j)).is_some() {
                    return None;
                }
            }
            _ => return None,
        }
    }
    if chains.is_empty() || chains.len() > 512 {
        return None;
    }
    // Each charged column must occur in exactly one prefix. Without this
    // check two roots could charge the same auxiliary twice.
    let mut charged = pos.iter().map(|&v| v != usize::MAX).collect::<Vec<_>>();
    let mut costs = vec![];
    for chain in &mut chains {
        let mut next = chain[1].1?;
        while let Some((a, j)) = successor[next].take() {
            chain.push((a, Some(j)));
            next = j
        }
        let mut cost = vec![f64::INFINITY; n];
        let mut sum = 0.;
        for &(a, z) in chain.iter() {
            if let Some(j) = z
                && std::mem::replace(&mut charged[j], true)
            {
                return None;
            }
            cost[a] = cost[a].min(sum);
            sum += z.map_or(0., |j| lp.c[j]);
        }
        for v in &mut cost {
            *v = v.min(sum)
        }
        costs.push(cost);
    }
    // An exchange changes each chain by a common gain plus a correction
    // for removing its current nearest site. O(chains * n) per full sweep.
    let mut sites: Vec<_> = (0..n).collect();
    let mut best = f64::INFINITY;
    let mut selected = vec![];
    let mut delta = vec![0.; n];
    let mut fix = vec![0.; p * n];
    for _ in 0..128 {
        rng.shuffle(&mut sites);
        loop {
            if Instant::now() >= end {
                break;
            }
            let mut total = 0.;
            delta.fill(0.);
            fix.fill(0.);
            for c in &costs {
                let mut a = f64::INFINITY;
                let mut b = f64::INFINITY;
                let mut k = 0;
                for (i, &s) in sites[..p].iter().enumerate() {
                    if c[s] < a {
                        b = a;
                        a = c[s];
                        k = i
                    } else {
                        b = b.min(c[s])
                    }
                }
                total += a;
                for &s in &sites[p..] {
                    delta[s] += c[s].min(a) - a;
                    fix[k * n + s] += c[s].min(b) - c[s].min(a);
                }
            }
            total -= sites[..p].iter().map(|&s| lp.c[vars[s]]).sum::<f64>();
            if total < best {
                best = total;
                selected = sites[..p].to_vec()
            }
            let mut improvement = -1e-9;
            let mut swap = None;
            for (i, &old) in sites[..p].iter().enumerate() {
                for (j, &new) in sites[p..].iter().enumerate() {
                    let d = delta[new] + fix[i * n + new] + lp.c[vars[old]] - lp.c[vars[new]];
                    if d < improvement {
                        improvement = d;
                        swap = Some((i, p + j))
                    }
                }
            }
            let Some((i, j)) = swap else { break };
            sites.swap(i, j)
        }
        if Instant::now() >= end {
            break;
        }
    }
    if selected.is_empty() {
        return None;
    }
    let mut x = vec![0.; lp.num_vars];
    for (s, &j) in vars.iter().enumerate() {
        x[j] = f64::from(!selected.contains(&s))
    }
    for chain in chains {
        let mut v = 1.;
        for (s, z) in chain {
            v *= x[vars[s]];
            if let Some(j) = z {
                x[j] = v
            }
        }
    }
    // Integer data and a cap on their sum keep all scaled prices, sums,
    // and the final upward rounding exact. A continuous prefix is at least
    // its 0/1 product, so the relaxation's minimum is integral too.
    let bound = if lp.c0 == 0.
        && lp.uc[eq] == (n - p) as f64
        && vars.iter().all(|&j| lp.lx[j] >= 0. && lp.ux[j] <= 1.)
        && lp.lx.iter().all(|&x| x >= 0.)
        && lp.c.iter().all(|v| v.fract() == 0.)
        && lp.c.iter().sum::<f64>() <= 1e9
        && charged.iter().all(|&v| v)
        && unique_columns(lp)
    {
        let site = vars.iter().map(|&j| lp.c[j] as i64).collect::<Vec<_>>();
        let cap = best as i64 + site.iter().sum::<i64>();
        median::bound(&costs, site, p, cap, extended)
    } else {
        f64::NEG_INFINITY
    };
    Some(Proposal {
        point: Some(x),
        bound,
        iters: 0,
    })
}
