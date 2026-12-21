//! Joint capacity and routing heuristic. Unit-flow balance rows form
//! directed graphs with an implicit sink. Reprice congested arcs and
//! then try cheaper discrete capacity levels on the recovered routes.
use super::super::{eval_primal, fbbt};
use super::{Instant, LinearProgram, row};

fn provision(
    lp: &LinearProgram,
    groups: &[Vec<usize>],
    levels: &[usize],
) -> Option<(Vec<f64>, Vec<f64>)> {
    let mut l = lp.lx.clone();
    let mut u = lp.ux.clone();
    for (g, &k) in groups.iter().zip(levels) {
        for &j in g {
            l[j] = f64::from(j == k);
            u[j] = l[j];
        }
    }
    if !fbbt(lp, &mut l, &mut u) {
        return None;
    }
    for j in 0..lp.num_vars {
        if !lp.is_int[j] && u[j].is_finite() {
            l[j] = u[j];
        }
    }
    Some((l, u))
}

pub(super) fn build(lp: &LinearProgram, end: Instant) -> Option<Vec<f64>> {
    if lp.is_int.iter().all(|&b| b)
        || lp.lx.iter().any(|&v| v != 0.)
        || lp.c.iter().any(|&v| v < 0.)
    {
        return None;
    }
    let mut groups = vec![];
    let mut capacity = vec![false; lp.num_vars];
    let mut next = vec![None; lp.num_vars];
    let mut tail = vec![None; lp.num_vars];
    let mut sources = vec![];
    let mut balance = vec![];
    for i in 0..lp.num_cons {
        if lp.lc[i] != lp.uc[i] {
            continue;
        }
        if lp.lc[i] == 0. && row(lp, i).any(|(j, a)| !lp.is_int[j] && a == -1.) {
            let mut g: Vec<_> = row(lp, i)
                .filter(|&(j, a)| lp.is_int[j] && lp.ux[j] == 1. && a > 0. && lp.c[j] > 0.)
                .map(|t| t.0)
                .collect();
            if g.len() < 2 || g.len() + 1 != lp.row_ptr[i + 1] - lp.row_ptr[i] {
                return None;
            }
            for &j in &g {
                capacity[j] = true;
            }
            g.sort_by(|&a, &b| lp.c[b].total_cmp(&lp.c[a]));
            groups.push(g);
        } else if lp.uc[i] == 1. && row(lp, i).any(|(j, _)| capacity[j]) {
            for (j, _) in row(lp, i) {
                capacity[j] = true;
            }
        } else {
            for (j, a) in row(lp, i) {
                if !lp.is_int[j] || lp.ux[j] != 1. || a.abs() != 1. {
                    return None;
                }
                let slot = if a > 0. { &mut tail[j] } else { &mut next[j] };
                if slot.replace(i).is_some() {
                    return None;
                }
            }
            if lp.lc[i] == 1. {
                sources.push(i)
            } else if lp.lc[i] != 0. {
                return None;
            }
            balance.push(i)
        }
    }
    if groups.len() < 2 || sources.is_empty() || balance.is_empty() {
        return None;
    }
    let mut l = lp.lx.clone();
    let mut u = lp.ux.clone();
    if !fbbt(lp, &mut l, &mut u) {
        return None;
    }
    let mut levels: Vec<_> = groups
        .iter()
        .map(|g| g.iter().find(|&&j| u[j] == 1.).copied())
        .collect::<Option<_>>()?;
    let (base, hi) = provision(lp, &groups, &levels)?;
    let mut penalty = vec![0.; lp.num_vars];
    let mut best = None;
    for _ in 0..128 {
        if Instant::now() >= end {
            break;
        }
        let mut x = base.clone();
        let mut dist = vec![f64::INFINITY; lp.num_cons];
        let mut arc = vec![None; lp.num_cons];
        for _ in 0..32 {
            let mut changed = false;
            for &i in balance.iter().rev() {
                for (j, v) in row(lp, i) {
                    if v < 0. || hi[j] < 1. {
                        continue;
                    }
                    let d = 1. + penalty[j] + next[j].map_or(0., |k| dist[k]);
                    if d < dist[i] || (d == dist[i] && arc[i].is_some_and(|k| j < k)) {
                        dist[i] = d;
                        arc[i] = Some(j);
                        changed = true;
                    }
                }
            }
            if !changed {
                break;
            }
        }
        for &s in &sources {
            let mut i = s;
            loop {
                let j = arc[i]?;
                x[j] = 1.;
                if let Some(k) = next[j] {
                    i = k
                } else {
                    break;
                }
            }
        }
        for _ in 0..4 {
            let mut changed = false;
            for i in 0..lp.num_cons {
                if lp.uc[i].is_finite()
                    && row(lp, i).map(|(j, a)| a * x[j]).sum::<f64>() > lp.uc[i] + 1e-8
                    && let Some((j, _)) = row(lp, i).find(|&(j, a)| {
                        a < 0.
                            && tail[j].is_none()
                            && next[j].is_none()
                            && !capacity[j]
                            && lp.is_int[j]
                            && hi[j] == 1.
                            && x[j] == 0.
                    })
                {
                    x[j] = 1.;
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let mut bad = 0;
        for i in 0..lp.num_cons {
            let v = row(lp, i).map(|(j, a)| a * x[j]).sum::<f64>();
            if v > lp.uc[i] + 1e-7 || v < lp.lc[i] - 1e-7 {
                bad += 1;
                for (j, a) in row(lp, i) {
                    if a > 0. && x[j] > 0. && tail[j].is_some() {
                        penalty[j] += 0.25;
                    }
                }
            }
        }
        if bad == 0 && eval_primal(lp, &x).0 <= 1e-7 {
            best = Some(x);
            break;
        }
    }
    let mut x = best?;
    for (t, g) in groups.iter().enumerate() {
        let old = levels[t];
        for &k in g.iter().rev() {
            if k == old || Instant::now() >= end {
                break;
            }
            if u[k] < 1. {
                continue;
            }
            levels[t] = k;
            if let Some((mut trial, _)) = provision(lp, &groups, &levels) {
                for j in 0..lp.num_vars {
                    if lp.is_int[j] && lp.ux[j] == 1. && !capacity[j] {
                        trial[j] = x[j];
                    }
                }
                if eval_primal(lp, &trial).0 <= 1e-7 {
                    x = trial;
                    break;
                }
            }
            levels[t] = old;
        }
    }
    Some(x)
}
