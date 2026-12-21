//! Assign exclusive resources to bins. A profitable activity can run if
//! all its resources are present. Partial matches smooth the search landscape.
use super::{Instant, LinearProgram, Rng, row};

pub(super) fn build(lp: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<Vec<f64>> {
    if !lp.is_int.iter().all(|&b| b) || !lp.c.iter().all(|&c| c == 0. || c == -1.) {
        return None;
    }
    let mut bins = vec![];
    let mut groups = vec![];
    let mut demands = vec![vec![]; lp.num_vars];
    for i in 0..lp.num_cons {
        let terms: Vec<_> = row(lp, i).collect();
        if lp.uc[i] == 0. {
            let (j, k) = match terms.as_slice() {
                &[(j, 1.), (k, -1.)] | &[(k, -1.), (j, 1.)] => (j, k),
                _ => return None,
            };
            demands[j].push(k);
        } else if terms.iter().all(|&(_, a)| a == 1.) {
            let js: Vec<_> = terms.into_iter().map(|(j, _)| j).collect();
            if lp.uc[i] == 1. {
                groups.push(js)
            } else if lp.uc[i] >= 2. {
                bins.push((js, lp.uc[i] as usize))
            } else {
                return None;
            }
        } else {
            return None;
        }
    }
    let n = bins.len();
    if !(2..=64).contains(&n)
        || !(4..=4096).contains(&groups.len())
        || groups.iter().any(|g| g.len() != n)
    {
        return None;
    }
    let mut owner = vec![usize::MAX; lp.num_vars];
    for (i, g) in groups.iter().enumerate() {
        for &j in g {
            if owner[j] != usize::MAX {
                return None;
            }
            owner[j] = i
        }
    }
    let mut unlock = vec![vec![]; lp.num_vars];
    let mut left = vec![0i32; lp.num_vars];
    let mut bin = vec![0; lp.num_vars];
    for (b, (tasks, _)) in bins.iter().enumerate() {
        for &j in tasks {
            if left[j] != 0 || demands[j].is_empty() || lp.c[j] != -1. {
                return None;
            }
            bin[j] = b;
            left[j] = demands[j].len() as i32;
            for &k in &demands[j] {
                if owner[k] == usize::MAX {
                    return None;
                }
                unlock[k].push(j)
            }
        }
    }
    let mut load = vec![0usize; n];
    let mut chosen = vec![0; groups.len()];
    let mut high = 0;
    let mut best = None;
    // Only incident activities need updating after changing one resource.
    let mut toggle = |k: usize, add: bool, load: &mut [usize]| {
        let mut d = 0.;
        for &j in &unlock[k] {
            let b = bin[j];
            let cap = bins[b].1;
            let w = if add { left[j] - 1 } else { left[j] };
            let gain = if w == 0 {
                if add {
                    load[b] += 1
                }
                let gain = if load[b] <= cap { 1. } else { 0.03 };
                if !add {
                    load[b] -= 1
                }
                gain
            } else {
                0.055 / (w as f64)
            };
            d += if add { gain } else { -gain };
            left[j] += if add { -1 } else { 1 };
        }
        d
    };
    for (i, g) in groups.iter().enumerate() {
        chosen[i] = g[rng.index(n)];
        toggle(chosen[i], true, &mut load);
    }
    for step in 0..12_000_000 {
        if step % 2048 == 0 && Instant::now() >= end {
            break;
        }
        let i = rng.index(groups.len());
        let a = chosen[i];
        let b = groups[i][rng.index(n)];
        if a == b {
            continue;
        }
        let d = toggle(a, false, &mut load) + toggle(b, true, &mut load);
        let temp = 0.32 * (1. - (step % 160000) as f64 / 160000.) + 0.008;
        if d >= 0. || rng.unit() < (d / temp).exp() {
            chosen[i] = b;
            let value: usize = load.iter().zip(&bins).map(|(&v, (_, c))| v.min(*c)).sum();
            if value > high {
                high = value;
                best = Some(chosen.clone())
            }
        } else {
            toggle(b, false, &mut load);
            toggle(a, true, &mut load);
        }
    }
    let mut x = vec![0.; lp.num_vars];
    for k in best? {
        x[k] = 1.
    }
    for (tasks, mut cap) in bins {
        for j in tasks {
            if cap > 0 && demands[j].iter().all(|&k| x[k] == 1.) {
                x[j] = 1.;
                cap -= 1
            }
        }
    }
    Some(x)
}
