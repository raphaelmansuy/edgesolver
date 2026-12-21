//! Eliminate degree-one activity columns before pricing a multiple-choice
//! covering problem. Dropping selection rows is a relaxation. Add back
//! violated rows and always price the entire column set, including zeroes.
use super::{Instant, LinearProgram, Rng, row};
use crate::search::simplex::solve_dual_simplex;

struct Master {
    cols: Vec<usize>,
    cost: Vec<f64>,
    aux: Vec<usize>,
    matrix: Vec<Vec<(usize, f64)>>,
    groups: Vec<Vec<usize>>,
    obj: usize,
}

impl Master {
    fn read(lp: &LinearProgram) -> Option<Self> {
        if !(20..=50000).contains(&lp.num_vars)
            || lp.c0 != 0.
            || lp.c.iter().filter(|&&v| v != 0.).count() != 1
        {
            return None;
        }
        let obj = lp.c.iter().position(|&v| v == 1.)?;
        if lp.is_int[obj] || lp.col_ptr[obj + 1] - lp.col_ptr[obj] != 1 {
            return None;
        }
        let cols: Vec<_> = (0..lp.num_vars).filter(|&j| lp.is_int[j]).collect();
        let n = cols.len();
        if n < 20 || lp.num_vars - n > 180 || n == lp.num_vars - 1 {
            return None;
        }
        let mut id = vec![usize::MAX; lp.num_vars];
        for (k, &j) in cols.iter().enumerate() {
            if lp.lx[j] != 0. || lp.ux[j] != 1. {
                return None;
            }
            id[j] = k;
        }
        let mut cost = vec![0.; n];
        let mut matrix = vec![vec![]; n];
        let mut groups = vec![];
        let mut used = vec![false; n];
        let mut aux = vec![];
        for i in 0..lp.num_cons {
            if lp.uc[i] == 1. && lp.lc[i] == f64::NEG_INFINITY {
                let mut group = vec![];
                for (j, v) in row(lp, i) {
                    if !lp.is_int[j] || v != 1. || std::mem::replace(&mut used[id[j]], true) {
                        return None;
                    }
                    group.push(id[j]);
                }
                if group.is_empty() {
                    return None;
                }
                groups.push(group);
            } else if lp.lc[i] == 0. && lp.uc[i] == 0. {
                let mut it = row(lp, i).filter(|&(j, _)| !lp.is_int[j]);
                let (s, a) = it.next()?;
                if it.next().is_some() || a.abs() != 1. || lp.col_ptr[s + 1] - lp.col_ptr[s] != 1 {
                    return None;
                }
                for (j, v) in row(lp, i).filter(|&(j, _)| j != s) {
                    let v = -v * a;
                    if v < 0. {
                        return None;
                    }
                    if s == obj {
                        cost[id[j]] = v
                    } else {
                        matrix[id[j]].push((aux.len(), v))
                    }
                }
                if s != obj {
                    aux.push(s)
                }
            } else {
                return None;
            }
        }
        if used.contains(&false) || aux.is_empty() || cost.iter().any(|&v| v <= 0.) {
            return None;
        }
        Some(Self {
            cols,
            cost,
            aux,
            matrix,
            groups,
            obj,
        })
    }
    fn price(&self, lp: &LinearProgram, end: Instant) -> (f64, Vec<f64>, u64) {
        let n = self.cols.len();
        let mut lc: Vec<_> = self.aux.iter().map(|&j| lp.lx[j]).collect();
        let mut uc: Vec<_> = self.aux.iter().map(|&j| lp.ux[j]).collect();
        let mut triplets: Vec<_> = self
            .matrix
            .iter()
            .enumerate()
            .flat_map(|(j, col)| col.iter().map(move |&(i, a)| (i, j, a)))
            .collect();
        let mut cuts = Vec::new();
        for (i, &b) in lc.iter().enumerate() {
            if b.fract() != 0. || !(1.0..=10000.).contains(&b) {
                continue;
            }
            let terms: Vec<_> = triplets
                .iter()
                .filter(|t| t.0 == i)
                .map(|&(_, j, v)| (j, v))
                .collect();
            if terms.iter().any(|&(_, v)| v.fract() != 0. || v > 10000.) {
                continue;
            }
            // For sum(a x) >= b and r=b mod d>0 the rounded row
            // sum((r floor(a/d)+min(r,a mod d)) x) >= r ceil(b/d)
            // is valid. Either the quotients suffice or the missing
            // multiples of d must come from the remainders.
            let top = terms
                .iter()
                .map(|t| t.1 as usize)
                .max()
                .unwrap_or(0)
                .min(32);
            cuts.push((b as usize, terms, top));
        }
        let mut added = std::collections::HashSet::new();
        let mut included = vec![false; self.groups.len()];
        let mut x = vec![0.; n];
        let mut lb = f64::NEG_INFINITY;
        let mut iters = 0;
        while Instant::now() < end && lc.len() <= 300 {
            let reduced = LinearProgram::from_triplets(
                n,
                lc.len(),
                0.,
                self.cost.clone(),
                vec![0.; n],
                vec![1.; n],
                lc.clone(),
                uc.clone(),
                vec![false; n],
                vec![String::new(); n],
                triplets.clone(),
            );
            let Some(s) = solve_dual_simplex(&reduced, None, None, None, 5000, false, Some(end))
            else {
                break;
            };
            iters += s.sol.iterations as u64;
            let y = &s.sol.y;
            if y.len() != lc.len() || y.iter().any(|v| !v.is_finite()) {
                break;
            }
            lb = lb.max(reduced.safe_dual_bound(y, &reduced.lx, &reduced.ux));
            if s.sol.x.len() != n {
                break;
            }
            x = s.sol.x;
            let old = lc.len();
            for (g, group) in self.groups.iter().enumerate() {
                if !included[g] && group.iter().map(|&j| x[j]).sum::<f64>() > 1.000001 {
                    included[g] = true;
                    triplets.extend(group.iter().map(|&j| (lc.len(), j, 1.)));
                    lc.push(f64::NEG_INFINITY);
                    uc.push(1.);
                }
            }
            for (i, (b, terms, top)) in cuts.iter().enumerate() {
                let mut best = None;
                let mut score = 1e-6;
                for d in 2..=*top {
                    let r = b % d;
                    if r == 0 || added.contains(&(i, d)) {
                        continue;
                    }
                    let rhs = (r * b.div_ceil(d)) as f64;
                    let mut val = 0.;
                    for &(j, v) in terms {
                        if x[j] > 1e-9 {
                            let a = v as usize;
                            val += x[j] * (r * (a / d) + r.min(a % d)) as f64;
                        }
                    }
                    if (rhs - val) / rhs > score {
                        best = Some((d, r, rhs));
                        score = (rhs - val) / rhs;
                    }
                }
                if let Some((d, r, rhs)) = best {
                    added.insert((i, d));
                    for &(j, v) in terms {
                        let a = v as usize;
                        triplets.push((lc.len(), j, (r * (a / d) + r.min(a % d)) as f64));
                    }
                    lc.push(rhs);
                    uc.push(f64::INFINITY);
                }
            }
            if lc.len() == old {
                break;
            }
        }
        (lb, x, iters)
    }

    fn search(
        &self,
        lp: &LinearProgram,
        rng: &mut Rng,
        end: Instant,
        frac: &[f64],
    ) -> Option<Vec<f64>> {
        let mut best = f64::INFINITY;
        let mut chosen = None;
        let mut owner = vec![0; self.cols.len()];
        let mut choices = vec![vec![]; self.aux.len()];
        for (g, group) in self.groups.iter().enumerate() {
            for &j in group {
                owner[j] = g;
                for &(i, _) in &self.matrix[j] {
                    choices[i].push(j)
                }
            }
        }
        let mut values = vec![0.; self.aux.len()];
        let mut plan = vec![None; self.groups.len()];
        let mut cost = 0.;
        let penalty = |i: usize, v: f64| {
            let j = self.aux[i];
            (lp.lx[j] - v).max(0.) + (v - lp.ux[j]).max(0.)
        };
        let change = |v: &mut [f64], j: usize, sign: f64| {
            for &(i, w) in &self.matrix[j] {
                v[i] += sign * w
            }
        };
        let mut tabu = vec![0; owner.len()];
        let mut missing = vec![];
        let now = Instant::now();
        let stop = now + end.saturating_duration_since(now) * 9 / 10;
        for step in 0..500_000 {
            if step % 64 == 0 && Instant::now() >= stop {
                break;
            }
            if step % 4000 == 0 {
                values.fill(0.);
                cost = 0.;
                for (g, group) in self.groups.iter().enumerate() {
                    plan[g] = group.iter().find(|&&j| frac[j] > rng.unit()).copied();
                    if let Some(j) = plan[g] {
                        change(&mut values, j, 1.);
                        cost += self.cost[j]
                    }
                }
            }
            missing.clear();
            for (i, &v) in values.iter().enumerate() {
                if penalty(i, v) > 1e-8 {
                    missing.push(i)
                }
            }
            let mut moves = vec![];
            if missing.is_empty() {
                if cost < best {
                    best = cost;
                    chosen = Some(plan.clone())
                }
                for (g, &j) in plan.iter().enumerate() {
                    if j.is_some() {
                        moves.push((g, None))
                    }
                }
            } else {
                let i = missing[rng.index(missing.len())];
                if values[i] > lp.ux[self.aux[i]] {
                    for &j in &choices[i] {
                        let g = owner[j];
                        if plan[g] == Some(j) {
                            moves.push((g, None))
                        }
                    }
                } else {
                    let options = &choices[i];
                    if options.is_empty() {
                        return None;
                    }
                    for _ in 0..96 {
                        let j = options[rng.index(options.len())];
                        if tabu[j] <= step {
                            moves.push((owner[j], Some(j)))
                        }
                    }
                }
            }
            let mut score = f64::INFINITY;
            let mut pick = None;
            let weight = if missing.is_empty() {
                18.
            } else {
                50. + rng.unit() * 160.
            };
            for (g, new) in moves {
                let old = plan[g];
                if old == new {
                    continue;
                }
                let mut delta = 0.;
                if let Some(j) = old {
                    delta -= self.cost[j];
                    for &(i, w) in &self.matrix[j] {
                        delta += weight * (penalty(i, values[i] - w) - penalty(i, values[i]));
                        values[i] -= w;
                    }
                }
                if let Some(j) = new {
                    delta += self.cost[j];
                    for &(i, w) in &self.matrix[j] {
                        delta += weight * (penalty(i, values[i] + w) - penalty(i, values[i]))
                    }
                }
                if let Some(j) = old {
                    change(&mut values, j, 1.)
                }
                let d = delta + rng.unit() * 40.;
                if d < score {
                    score = d;
                    pick = Some((g, new))
                }
            }
            if let Some((g, new)) = pick {
                if let Some(old) = plan[g] {
                    change(&mut values, old, -1.);
                    cost -= self.cost[old];
                    tabu[old] = step + 3 + rng.index(9)
                }
                if let Some(j) = new {
                    change(&mut values, j, 1.);
                    cost += self.cost[j]
                }
                plan[g] = new;
            }
        }
        // Reprice each selected service against the exact residual.
        // Try swapping its group, deleting it or reducing its capacity.
        let mut plan = chosen?;
        values.fill(0.);
        for &j in plan.iter().flatten() {
            change(&mut values, j, 1.);
        }
        let mut active = vec![];
        for _ in 0..12 {
            active.clear();
            active.extend(plan.iter().flatten().copied());
            rng.shuffle(&mut active);
            let mut progress = false;
            for &old in &active {
                if Instant::now() >= end {
                    break;
                }
                plan[owner[old]] = None;
                change(&mut values, old, -1.);
                let shortages: Vec<_> = values
                    .iter()
                    .enumerate()
                    .filter(|&(i, &v)| penalty(i, v) > 1e-8)
                    .map(|(i, _)| i)
                    .collect();
                if shortages.is_empty() {
                    progress = true;
                    continue;
                }
                let pivot = *shortages.iter().min_by_key(|&&i| choices[i].len())?;
                let mut replacement = old;
                for &j in &choices[pivot] {
                    if plan[owner[j]].is_some() || self.cost[j] >= self.cost[replacement] {
                        continue;
                    }
                    let mut covered = 0;
                    for &(i, w) in &self.matrix[j] {
                        if penalty(i, values[i] + w) > 1e-8 {
                            covered = 0;
                            break;
                        }
                        covered += usize::from(penalty(i, values[i]) > 1e-8);
                    }
                    if covered == shortages.len() {
                        replacement = j
                    }
                }
                progress |= replacement != old;
                plan[owner[replacement]] = Some(replacement);
                change(&mut values, replacement, 1.);
            }
            if !progress {
                break;
            }
        }
        let mut x = vec![0.; lp.num_vars];
        for j in plan.into_iter().flatten() {
            x[self.cols[j]] = 1.;
            x[self.obj] += self.cost[j];
            for &(i, w) in &self.matrix[j] {
                x[self.aux[i]] += w
            }
        }
        Some(x)
    }
}

pub(super) fn build(lp: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<super::Proposal> {
    let master = Master::read(lp)?;
    let now = Instant::now();
    let (bound, x, iters) = master.price(lp, now + end.saturating_duration_since(now) / 2);
    Some(super::Proposal {
        point: master.search(lp, rng, end, &x),
        bound,
        iters,
    })
}

#[test]
fn rounded_master_bound_respects_enumerated_optimum() {
    let names = (0..20).map(|i| format!("x{i}")).collect::<Vec<_>>();
    let expr = |f: fn(usize) -> usize| {
        names
            .iter()
            .enumerate()
            .map(|(i, x)| format!("{} {x}", f(i)))
            .collect::<Vec<_>>()
            .join(" + ")
    };
    let cost = |i: usize| 1 + (i * 7) % 11;
    let weight = |i: usize| 2 + 2 * (i % 4);
    let groups = names
        .chunks(4)
        .enumerate()
        .map(|(g, x)| format!("g{g}: {} <= 1\n", x.join(" + ")))
        .collect::<String>();
    let text = format!(
        "Minimize\n z\nSubject To\n price: {} - z = 0\n load: {} - y = 0\n{groups}Bounds\n y >= 19\nBinary\n {}\nEnd\n",
        expr(cost),
        expr(weight),
        names.join(" ")
    );
    let lp = crate::lp_fmt::parse(&text).unwrap().lp;
    let master = Master::read(&lp).unwrap();
    let (lb, _, _) = master.price(&lp, Instant::now() + std::time::Duration::from_secs(2));
    let opt = (0..5_usize.pow(5))
        .filter_map(|mut code| {
            let (mut load, mut price) = (0, 0);
            for g in 0..5 {
                let s = code % 5;
                code /= 5;
                if s < 4 {
                    load += weight(4 * g + s);
                    price += cost(4 * g + s);
                }
            }
            (load >= 19).then_some(price)
        })
        .min()
        .unwrap();
    assert!(lb > 0. && lb <= opt as f64);
}
