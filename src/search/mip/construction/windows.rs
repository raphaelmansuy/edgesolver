//! Assignment equalities coupled to active/idle interval indicators.
//! Exchange whole slots so cardinalities and mutual exclusion survive.
use super::{Instant, LinearProgram, Rng, incident, row, valid};

struct Lift {
    slots: Vec<Vec<usize>>,
    indicators: Vec<Vec<usize>>,
    windows: Vec<(usize, Vec<usize>)>,
    penalty: Vec<(usize, usize, f64)>,
}
impl Lift {
    fn detect(p: &LinearProgram, end: Instant) -> Option<Self> {
        valid(p.is_int.iter().all(|&v| v) && p.lx.iter().all(|&v| v == 0.))?;
        let mut slots = vec![];
        let mut owner = vec![None; p.num_vars];
        let mut supports = vec![vec![]; p.num_vars];
        for i in 0..p.num_cons {
            if p.lc[i] != 0. || p.uc[i] != 0. || !row(p, i).any(|(_, a)| a < 0.) {
                continue;
            }
            let t = slots.len();
            let mut cols = vec![];
            for (j, a) in row(p, i) {
                valid(a.abs() == 1. && p.ux[j] == 1.)?;
                if a < 0. {
                    supports[j].push(2 * t);
                } else {
                    valid(owner[j].replace(t).is_none())?;
                    cols.push(j);
                }
            }
            valid(!cols.is_empty() && cols.len() <= 128)?;
            slots.push(cols);
        }
        valid(slots.len() >= 2 && slots.len() <= 4096)?;
        let mut indicators = vec![vec![]; slots.len()];
        let mut penalty = vec![];
        let relaxes: Vec<_> = (0..p.num_vars)
            .map(|j| {
                p.c[j] > 0.
                    && (p.col_ptr[j]..p.col_ptr[j + 1]).all(|k| {
                        let h = p.row_idx[k];
                        if p.col_val[k] > 0. {
                            p.uc[h] == f64::INFINITY
                        } else {
                            p.lc[h] == f64::NEG_INFINITY
                        }
                    })
            })
            .collect();
        for i in 0..p.num_cons {
            if i % 128 == 0 {
                valid(Instant::now() < end)?;
            }
            if p.lc[i] == 1.
                && p.uc[i] == 1.
                && row(p, i).all(|(_, a)| a == 1.)
                && let Some(t) = row(p, i).find_map(|(j, _)| owner[j])
                && row(p, i).filter_map(|(j, _)| owner[j]).all(|q| q == t)
                && row(p, i).filter(|&(j, _)| owner[j].is_some()).count() == slots[t].len()
            {
                for (j, _) in row(p, i).filter(|&(j, _)| owner[j].is_none()) {
                    supports[j].push(2 * t + 1);
                }
            }
            if p.lc[i] == 0. && p.uc[i].is_infinite() {
                for (j, a) in row(p, i) {
                    if a == 1.
                        && let Some(t) = owner[j]
                        && slots[t].len() == 1
                    {
                        indicators[t].push(i);
                    }
                }
            }
            if p.uc[i] == p.lc[i] {
                continue;
            }
            for (j, a) in row(p, i) {
                if owner[j].is_none() && supports[j].is_empty() && relaxes[j] {
                    penalty.push((i, j, a));
                }
            }
        }
        let mut windows: Vec<_> = supports
            .into_iter()
            .enumerate()
            .filter(|(_, s)| !s.is_empty())
            .collect();
        windows.sort_by_key(|(_, s)| std::cmp::Reverse(s.len()));
        Some(Self {
            slots,
            indicators,
            windows,
            penalty,
        })
    }

    fn complete(
        &self,
        p: &LinearProgram,
        assign: &[Option<usize>],
        x: &mut [f64],
        wanted: &mut [bool],
    ) -> f64 {
        x.fill(0.);
        wanted.fill(false);
        for &j in assign.iter().flatten() {
            x[j] = 1.;
        }
        for (t, cols) in self.slots.iter().enumerate() {
            if cols.len() == 1
                && self.indicators[t]
                    .iter()
                    .any(|&i| row(p, i).any(|(j, a)| a < 0. && x[j] > 0.))
            {
                x[cols[0]] = 1.;
            }
            wanted[2 * t + usize::from(!cols.iter().any(|&j| x[j] > 0.))] = true;
        }
        // Lift a run with its longest supported interval. Gaps and side
        // constraints are checked on the complete original assignment.
        for (j, s) in &self.windows {
            if s.iter().all(|&t| wanted[t]) {
                x[*j] = 1.;
                for &t in s {
                    wanted[t] = false;
                }
            }
        }
        for &(i, j, a) in &self.penalty {
            let act = row(p, i).map(|(k, b)| b * x[k]).sum::<f64>();
            let rhs = if a > 0. { p.lc[i] } else { p.uc[i] };
            x[j] += ((rhs - act) / a).ceil().max(0.);
        }
        x.iter().zip(&p.c).map(|(v, c)| v * c).sum()
    }
}

pub(super) fn build(p: &LinearProgram, end: Instant) -> Option<Vec<f64>> {
    let mut incumbent = super::Incumbent::new();
    let lift = Lift::detect(p, end)?;
    let n = lift.slots.len();
    let mut groups = std::collections::BTreeMap::<Vec<usize>, Vec<usize>>::new();
    let mut demand = vec![None; p.num_vars];
    let mut left = vec![0usize; p.num_cons];
    for (t, cols) in lift.slots.iter().enumerate().filter(|(_, c)| c.len() > 1) {
        valid(Instant::now() < end)?;
        let mut keys = vec![];
        for &j in cols {
            let i = incident(p, j).find(|&i| {
                p.lc[i] == p.uc[i]
                    && p.lc[i] >= 0.
                    && row(p, i).all(|(_, a)| a == 1.)
                    && !row(p, i).any(|(k, _)| k != j && cols.contains(&k))
            })?;
            valid(p.uc[i].fract() == 0. && p.uc[i] <= n as f64)?;
            left[i] = p.uc[i] as usize;
            demand[j] = Some(i);
            keys.push(i);
        }
        keys.sort_unstable();
        groups.entry(keys).or_default().push(t);
    }
    let mut assign = vec![None; n];
    let mut pairs = vec![];
    for group in groups.values() {
        valid(group.len() <= 128)?;
        let mut choices = vec![];
        for (k, &t) in group.iter().enumerate() {
            for &u in &group[..k] {
                pairs.push((t, u));
            }
            for &j in &lift.slots[t] {
                choices.push((t, j));
            }
        }
        choices.sort_by(|a, b| p.c[a.1].total_cmp(&p.c[b.1]).then(a.cmp(b)));
        for (t, j) in choices {
            let i = demand[j]?;
            if left[i] > 0 && assign[t].is_none() {
                assign[t] = Some(j);
                left[i] -= 1;
            }
        }
    }
    valid(!pairs.is_empty() && left.iter().all(|&k| k == 0))?;
    let mut x = vec![0.; p.num_vars];
    let mut wanted = vec![false; 2 * n];
    lift.complete(p, &assign, &mut x, &mut wanted);
    valid(incumbent.improve(p, &x))?;
    let mut rng = Rng(0);
    // Fixed work and ordering, independent of the random branch seed.
    let mut fuel = (20_000_000 / p.num_vars.max(1)).min(3000);
    for _ in 0..3 {
        rng.shuffle(&mut pairs);
        let before = incumbent.cost;
        for &(a, b) in &pairs {
            if fuel == 0 || Instant::now() >= end {
                return incumbent.point;
            }
            let (u, v) = (assign[a], assign[b]);
            if u.and_then(|j| demand[j]) == v.and_then(|j| demand[j]) {
                continue;
            }
            let transfer = |t: usize, src: Option<usize>| {
                lift.slots[t]
                    .iter()
                    .copied()
                    .find(|&j| demand[j] == src.and_then(|k| demand[k]))
            };
            assign[a] = transfer(a, v);
            assign[b] = transfer(b, u);
            fuel -= 1;
            let score = lift.complete(p, &assign, &mut x, &mut wanted);
            if score >= incumbent.cost || !incumbent.improve(p, &x) {
                assign[a] = u;
                assign[b] = v;
            }
        }
        if before == incumbent.cost {
            break;
        }
    }
    incumbent.point
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mip::eval_primal;
    use std::time::Duration;
    #[test]
    fn switches_preserve_coverage_and_rebuild_active_and_idle_runs() {
        // Two workers and two days. Isolated shifts are costly.
        let mut terms = vec![];
        for t in 0..4 {
            for j in 0..2 {
                terms.extend([
                    (2 * (t / 2) + j, 2 * t + j, 1.),
                    (4 + t, 2 * t + j, 1.),
                    (8 + t, 2 * t + j, 1.),
                ]);
            }
            terms.extend([
                (4 + t, 8 + t, -1.),
                (4 + t, 12 + t % 2, -1.),
                (8 + t, 14 + t, 1.),
            ]);
        }
        terms.extend([(12, 0, 1.), (12, 4, 1.), (12, 18, -1.)]);
        let mut c = vec![0.; 19];
        c[2] = 3.;
        c[4] = 1.;
        c[8..12].fill(8.);
        c[18] = 2.;
        let mut rhs = vec![1., 0., 1., 0., 0., 0., 0., 0., 1., 1., 1., 1., 1.];
        let upper = rhs.clone();
        rhs[12] = f64::NEG_INFINITY;
        let mut p = LinearProgram::from_triplets(
            19,
            13,
            0.,
            c,
            vec![0.; 19],
            vec![1.; 19],
            rhs,
            upper,
            vec![true; 19],
            vec![],
            terms,
        );
        let end = Instant::now() + Duration::from_secs(1);
        let x = build(&p, end).unwrap();
        assert_eq!(eval_primal(&p, &x), (0., 3.));
        assert_eq!(x[12] + x[13], 1.);
        assert_eq!(build(&p, end), Some(x));
        p.uc[0] = 3.;
        p.lc[0] = 3.;
        assert!(build(&p, end).is_none());
    }
}
