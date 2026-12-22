//! A unit of outflow chooses one vertex per group. First satisfy the
//! projected coverage rows, then match the active vertices to themselves.
//! This preserves flow conservation throughout the assignment subproblem.
use super::{Incumbent, Instant, LinearProgram, Rng, row, valid};

// Shortest augmenting paths with dual potentials. Infinite entries are
// absent arcs. No dual information from this restriction leaves the repair.
fn matching(cost: &[Vec<f64>], active: &[usize]) -> Option<Vec<usize>> {
    let n = active.len();
    let mut u = vec![0.; n + 1];
    let mut v = u.clone();
    let mut owner = vec![0; n + 1];
    let mut pred = owner.clone();
    for i in 1..=n {
        owner[0] = i;
        let mut j = 0;
        let mut seen = vec![false; n + 1];
        let mut d = vec![f64::INFINITY; n + 1];
        while owner[j] != 0 {
            seen[j] = true;
            let r = owner[j];
            let mut next = 0;
            for t in 1..=n {
                if seen[t] {
                    continue;
                }
                let gap = cost[active[r - 1]][active[t - 1]] - u[r] - v[t];
                if gap < d[t] {
                    d[t] = gap;
                    pred[t] = j;
                }
                if d[t] < d[next] {
                    next = t;
                }
            }
            valid(next != 0)?;
            let delta = d[next];
            for t in 0..=n {
                if seen[t] {
                    u[owner[t]] += delta;
                    v[t] -= delta;
                } else {
                    d[t] -= delta;
                }
            }
            j = next;
        }
        while j != 0 {
            owner[j] = owner[pred[j]];
            j = pred[j];
        }
    }
    Some(owner[1..].iter().map(|&r| active[r - 1]).collect())
}

struct Cover {
    choices: Vec<Vec<usize>>,
    arc: Vec<Vec<Option<usize>>>,
    requirements: Vec<(usize, usize, Vec<usize>)>,
    prices: Vec<f64>,
}
impl Cover {
    fn detect(p: &LinearProgram, x: &[f64]) -> Option<Self> {
        valid(p.num_cons <= 2000 && p.num_vars <= 60_000 && p.is_int.iter().all(|&b| b))?;
        let balance: Vec<_> = (0..p.num_cons)
            .filter(|&i| p.lc[i] == 0. && p.uc[i] == 0.)
            .collect();
        let n = balance.len();
        valid((4..=256).contains(&n))?;
        let mut tail = vec![None; p.num_vars];
        let mut head = tail.clone();
        for (a, &i) in balance.iter().enumerate() {
            for (j, c) in row(p, i) {
                valid(c.abs() == 1.)?;
                let side = if c < 0. { &mut tail } else { &mut head };
                valid(side[j].replace(a).is_none())?;
            }
        }
        let mut arc = vec![vec![None; n]; n];
        let mut prices = vec![0.; n];
        let mut degree = vec![0; n];
        for j in 0..p.num_vars {
            if let (Some(a), Some(b)) = (tail[j], head[j]) {
                valid(arc[a][b].replace(j).is_none())?;
                degree[a] += 1;
                prices[a] += x[j];
            }
        }
        let mut choices = vec![];
        let mut used = vec![false; n];
        let mut requirements = vec![];
        for i in 0..p.num_cons {
            if p.lc[i] < 1. || !row(p, i).all(|(_, c)| c == 1.) {
                continue;
            }
            let mut count = vec![0; n];
            for (j, _) in row(p, i) {
                if let Some(a) = tail[j] {
                    count[a] += 1;
                }
            }
            let group: Vec<_> = (0..n).filter(|&a| count[a] > 0).collect();
            if p.uc[i] == 1. && group.iter().all(|&a| count[a] == degree[a]) {
                for &a in &group {
                    valid(!std::mem::replace(&mut used[a], true))?;
                }
                valid(!group.is_empty())?;
                choices.push(group);
            } else if !p.uc[i].is_finite() {
                let need = p.lc[i].ceil() as usize;
                valid(need <= group.len())?;
                requirements.push((i, need, group));
            }
        }
        valid(used.iter().all(|&v| v) && choices.len() < n && !requirements.is_empty())?;
        Some(Self {
            choices,
            arc,
            requirements,
            prices,
        })
    }

    // Exchange two destinations at a time. Only changed columns enter
    // the row deltas. Keep flow and source assignments exact at every move.
    fn improve(
        &self,
        p: &LinearProgram,
        active: &[usize],
        mut from: Vec<usize>,
        x: &mut [f64],
        end: Instant,
    ) -> Option<()> {
        let mut activity = vec![0.; p.num_cons];
        let mut delta = vec![0.; p.num_cons];
        let mut touched = vec![];
        let mut seen = vec![false; p.num_cons];
        x.fill(0.);
        for (&a, &b) in from.iter().zip(active) {
            let j = self.arc[a][b]?;
            x[j] = 1.;
            for k in p.col_ptr[j]..p.col_ptr[j + 1] {
                activity[p.row_idx[k]] += p.col_val[k];
            }
        }
        let penalty = |i: usize, v: f64| (p.lc[i] - v).max(v - p.uc[i]).max(0.);
        for _ in 0..64 {
            valid(Instant::now() < end)?;
            let mut best = (0., 0.);
            let mut pair = None;
            for (r, &a) in from.iter().enumerate() {
                for (s, &b) in from[..r].iter().enumerate() {
                    let (c, d) = (active[r], active[s]);
                    let (Some(ad), Some(bc)) = (self.arc[a][d], self.arc[b][c]) else {
                        continue;
                    };
                    let (ac, bd) = (self.arc[a][c]?, self.arc[b][d]?);
                    let mut diff = 0.;
                    for (j, sign) in [(ad, 1.), (bc, 1.), (ac, -1.), (bd, -1.)] {
                        for k in p.col_ptr[j]..p.col_ptr[j + 1] {
                            let i = p.row_idx[k];
                            if !seen[i] {
                                seen[i] = true;
                                touched.push(i);
                            }
                            delta[i] += sign * p.col_val[k];
                        }
                    }
                    for i in touched.drain(..) {
                        diff += penalty(i, activity[i] + delta[i]) - penalty(i, activity[i]);
                        delta[i] = 0.;
                        seen[i] = false;
                    }
                    let score = (diff, p.c[ad] + p.c[bc] - p.c[ac] - p.c[bd]);
                    if score < best {
                        best = score;
                        pair = Some((r, s, ad, bc, ac, bd));
                    }
                }
            }
            let Some((r, s, ad, bc, ac, bd)) = pair else {
                break;
            };
            from.swap(r, s);
            for (j, sign) in [(ad, 1.), (bc, 1.), (ac, -1.), (bd, -1.)] {
                x[j] += sign;
                for k in p.col_ptr[j]..p.col_ptr[j + 1] {
                    activity[p.row_idx[k]] += sign * p.col_val[k];
                }
            }
        }
        Some(())
    }
    fn select(&self, rng: &mut Rng, noise: f64) -> Option<Vec<usize>> {
        let mut owner = vec![0; self.arc.len()];
        let mut active = vec![];
        for (i, g) in self.choices.iter().enumerate() {
            let mut best = f64::NEG_INFINITY;
            let mut pick = g[0];
            for &a in g {
                owner[a] = i;
                let z = self.prices[a] + noise * rng.unit();
                if z > best {
                    pick = a;
                    best = z;
                }
            }
            active.push(pick);
        }
        // Resample an unsatisfied projected row. Every feasible assignment
        // must activate at least 'need' distinct sources in its support.
        let mut bad = Vec::new();
        for _ in 0..128 {
            bad.clear();
            for (_, need, g) in &self.requirements {
                if g.iter().filter(|&&a| active[owner[a]] == a).count() < *need {
                    bad.push(g);
                }
            }
            if bad.is_empty() {
                return Some(active);
            }
            let g = bad[rng.index(bad.len())];
            let a = g[rng.index(g.len())];
            active[owner[a]] = a;
        }
        None
    }
}

pub(in crate::search::mip) fn build(
    p: &LinearProgram,
    guide: &[f64],
    end: Instant,
) -> Option<Vec<f64>> {
    let net = Cover::detect(p, guide)?;
    let mut best = Incumbent::new();
    let mut rng = Rng(0);
    let mut x = vec![0.; p.num_vars];
    let n = net.arc.len();
    let mut cost = vec![vec![f64::INFINITY; n]; n];
    let mut mark = vec![usize::MAX; p.num_vars];
    for trial in 0..32 {
        if Instant::now() >= end {
            break;
        }
        let Some(active) = net.select(&mut rng, (trial % 16) as f64 / 8.) else {
            continue;
        };
        for &a in &active {
            for &b in &active {
                cost[a][b] = net.arc[a][b].map_or(f64::INFINITY, |j| {
                    p.c[j] * (1. - guide[j] * (trial % 5) as f64 * 0.25)
                });
            }
        }
        // When coverage is tight, every selected source in the row must
        // contribute. Forbid edges to destinations outside the support.
        for (i, need, g) in &net.requirements {
            let selected: Vec<_> = g.iter().filter(|a| active.contains(a)).collect();
            if selected.len() == *need {
                for (j, _) in row(p, *i) {
                    mark[j] = *i;
                }
                for &&a in &selected {
                    for &b in &active {
                        if net.arc[a][b].is_some_and(|j| mark[j] != *i) {
                            cost[a][b] = f64::INFINITY;
                        }
                    }
                }
            }
        }
        if let Some(from) = matching(&cost, &active) {
            if net.improve(p, &active, from, &mut x, end).is_none() {
                break;
            }
            best.improve(p, &x);
        }
    }
    best.point
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn augmenting_paths_respect_forbidden_arcs_and_active_order() {
        let inf = f64::INFINITY;
        let mut c = vec![vec![inf, 1., 2.], vec![1., inf, 4.], vec![1., 1., inf]];
        let a = [2, 0, 1];
        let m = matching(&c, &a).unwrap();
        assert_eq!(m, vec![0, 1, 2]);
        c[0][2] = inf;
        c[1][2] = inf;
        assert!(matching(&c, &a).is_none());
    }
    #[test]
    fn selected_cycles_satisfy_original_rows_or_are_rejected() {
        // Choose a source from each of two groups. Only one cycle
        // meets the additional coverage requirement.
        let mut t = vec![];
        for (j, (a, b)) in [(0, 2), (2, 0), (1, 3), (3, 1)].into_iter().enumerate() {
            t.extend([(a, j, -1.), (b, j, 1.), (4 + a / 2, j, 1.)]);
        }
        t.push((6, 2, 1.));
        let mut p = LinearProgram::from_triplets(
            4,
            7,
            0.,
            vec![1.; 4],
            vec![0.; 4],
            vec![1.; 4],
            vec![0., 0., 0., 0., 1., 1., 1.],
            vec![0., 0., 0., 0., 1., 1., f64::INFINITY],
            vec![true; 4],
            vec![],
            t,
        );
        let end = Instant::now() + std::time::Duration::from_secs(1);
        assert!(build(&p, &[0.5; 4], Instant::now()).is_none());
        assert_eq!(build(&p, &[0.5; 4], end).unwrap(), vec![0., 0., 1., 1.]);
        p.ux[2] = 0.;
        assert!(build(&p, &[0.5; 4], end).is_none());
    }
}
