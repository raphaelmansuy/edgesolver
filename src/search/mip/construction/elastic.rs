//! Recover a discrete elastic network from product linearizations.
//! At fixed area A, compatibility and equilibrium reduce to
//! B diag(A * stiffness) B^T d = load.
mod chain;
mod interval;
use super::Proposal;
use super::{Instant, LinearProgram, Rng, incident, row};
use crate::search::ipm::{cholesky_factor, cholesky_solve};

struct Bar {
    area: usize,
    force: usize,
    stress: usize,
    strain: usize,
    levels: Vec<(usize, usize, f64)>,
    base: f64,
    stiffness: f64,
    direction: Vec<(usize, f64)>,
    limit: f64,
    buckling: f64,
}

fn member(lp: &LinearProgram, j: usize) -> Option<Bar> {
    let size = incident(lp, j).find(|&i| lp.lc[i] == lp.uc[i])?;
    let base = -lp.lc[size];
    if base <= 0. || !row(lp, size).any(|(k, a)| k == j && a == -1.) {
        return None;
    }
    let flex = incident(lp, j)
        .find(|&i| lp.uc[i] == 0. && lp.lc[i] < 0. && lp.row_ptr[i + 1] - lp.row_ptr[i] == 2)?;
    let (stress, _) = row(lp, flex).find(|&(k, a)| k != j && a == -1.)?;
    let buckling = -row(lp, flex).find(|&(k, _)| k == j)?.1;
    let limit = incident(lp, stress).find_map(|i| {
        (lp.row_ptr[i + 1] - lp.row_ptr[i] == 1 && lp.uc[i].is_finite()).then_some(lp.uc[i])
    })?;
    let elastic = incident(lp, stress)
        .find(|&i| lp.lc[i] == lp.uc[i] && lp.row_ptr[i + 1] - lp.row_ptr[i] == 2)?;
    let (strain, stiffness) = row(lp, elastic).find(|&(k, _)| k != stress)?;
    let geometry = incident(lp, strain).find(|&i| i != elastic && lp.lc[i] == lp.uc[i])?;
    let direction = row(lp, geometry).filter(|&(k, _)| k != strain).collect();
    let balance = incident(lp, stress).find(|&i| lp.lc[i] == lp.uc[i] && i != elastic)?;
    let (force, _) = row(lp, balance).find(|&(_, a)| a == -1.)?;
    let mut levels = vec![];
    for (bit, increment) in row(lp, size).filter(|&(k, _)| k != j) {
        if !lp.is_int[bit] || increment <= 0. {
            return None;
        }
        let gate = incident(lp, bit).find(|&i| {
            lp.uc[i] == 0.
                && lp.row_ptr[i + 1] - lp.row_ptr[i] == 2
                && row(lp, i).any(|(k, _)| !lp.is_int[k])
        })?;
        let phi = row(lp, gate).find(|&(k, _)| k != bit)?.0;
        levels.push((bit, phi, increment));
    }
    levels.sort_by(|a, b| a.2.total_cmp(&b.2));
    if levels.is_empty() || limit <= 0. || buckling <= 0. || stiffness <= 0. {
        return None;
    }
    Some(Bar {
        area: j,
        stress,
        strain,
        force,
        base,
        stiffness,
        levels,
        direction,
        limit,
        buckling,
    })
}

pub(super) fn build(
    lp: &LinearProgram,
    rng: &mut Rng,
    end: Instant,
    extended: Instant,
) -> Option<Proposal> {
    let members: Vec<_> = (0..lp.num_vars).filter(|&j| lp.c[j] != 0.).collect();
    if !(4..=512).contains(&members.len()) || members.iter().any(|&j| lp.is_int[j] || lp.c[j] < 0.)
    {
        return None;
    }
    let mut bars = members
        .into_iter()
        .map(|j| member(lp, j))
        .collect::<Option<Vec<_>>>()?;
    let mut dofs: Vec<_> = bars
        .iter()
        .flat_map(|b| b.direction.iter().map(|v| v.0))
        .collect();
    dofs.sort_unstable();
    dofs.dedup();
    let n = dofs.len();
    if n == 0 || n > 320 {
        return None;
    }
    let mut load = vec![None; n];
    let mut force = vec![false; lp.num_vars];
    for b in &bars {
        force[b.force] = true
    }
    // Pair equilibrium equations with displacement coordinates by their
    // complete signed incidence, independent of row order and identifiers.
    let mut cols = vec![vec![]; n];
    for b in &mut bars {
        for (j, a) in &mut b.direction {
            *j = dofs.binary_search(j).ok()?;
            cols[*j].push((b.force, *a))
        }
    }
    for c in &mut cols {
        c.sort_by_key(|v| v.0)
    }
    for i in 0..lp.num_cons {
        if lp.lc[i] == lp.uc[i] && row(lp, i).all(|(j, _)| force[j]) {
            let mut c: Vec<_> = row(lp, i).collect();
            c.sort_by_key(|v| v.0);
            let j = cols.iter().position(|d| *d == c)?;
            load[j] = Some(lp.lc[i]);
        }
    }
    let load = load.into_iter().collect::<Option<Vec<_>>>()?;
    let mut point = search(lp, &bars, &dofs, &load, rng, end, None);
    let mut bound = f64::NEG_INFINITY;
    let cost = |x: &Vec<f64>| super::super::eval_primal(lp, x).1;
    let cutoff = point.as_ref().map_or(f64::INFINITY, cost);
    if let Some((price, design)) = chain::solve(lp, &bars, &dofs, &load, cutoff, extended) {
        bound = price;
        if let Some(levels) = design
            && let Some(x) = search(lp, &bars, &dofs, &load, rng, extended, Some(levels))
            && cost(&x) < cutoff
        {
            point = Some(x);
        }
    }
    (point.is_some() || bound.is_finite()).then_some(Proposal {
        point,
        bound,
        iters: 0,
    })
}

fn search(
    lp: &LinearProgram,
    bars: &[Bar],
    dofs: &[usize],
    load: &[f64],
    rng: &mut Rng,
    end: Instant,
    fixed: Option<Vec<usize>>,
) -> Option<Vec<f64>> {
    let n = dofs.len();
    // Area changes preserve the symbolic profile of B diag(E A) B^T.
    let mut first: Vec<_> = (0..n).collect();
    for b in bars {
        let left = b.direction.iter().map(|t| t.0).min()?;
        for &(i, _) in &b.direction {
            first[i] = first[i].min(left);
        }
    }
    let mut mat = vec![0.; n * n];
    let mut chol = mat.clone();
    let mut d = vec![0.; n];
    let mut x = vec![0.; lp.num_vars];
    let steps = if fixed.is_some() { 1 } else { 3200 };
    let mut design = fixed.unwrap_or_else(|| bars.iter().map(|b| b.levels.len()).collect());
    let mut best = None;
    let mut best_cost = f64::INFINITY;
    let mut incumbent = design.clone();
    let mut stable = 0;
    for step in 0..steps {
        if steps > 1 && Instant::now() >= end {
            break;
        }
        mat.fill(0.);
        for (b, &level) in bars.iter().zip(&design) {
            x[b.area] = b.base + b.levels[..level].iter().map(|v| v.2).sum::<f64>();
            for &(i, a) in &b.direction {
                for &(j, v) in &b.direction {
                    mat[i * n + j] += a * v * x[b.area] * b.stiffness;
                }
            }
        }
        if !cholesky_factor(&mat, n, 0., &mut chol, |i| first[i]) {
            return None;
        }
        cholesky_solve(&chol, n, load, &mut d);
        for (&j, &v) in dofs.iter().zip(&d) {
            x[j] = v
        }
        let mut overload = false;
        let mut next = design.clone();
        for (idx, b) in bars.iter().enumerate() {
            let strain = b.direction.iter().map(|&(i, a)| a * d[i]).sum::<f64>();
            let stress = b.stiffness * strain;
            let f = stress * x[b.area];
            x[b.strain] = strain;
            x[b.stress] = stress;
            x[b.force] = f;
            for (t, &(bit, phi, _)) in b.levels.iter().enumerate() {
                x[bit] = f64::from(t < design[idx]);
                x[phi] = x[bit] * stress;
            }
            let required = (f.abs() / b.limit).max((-f / b.buckling).max(0.).sqrt());
            overload |= required > x[b.area] + 1e-7;
            {
                let mut area = b.base;
                next[idx] = 0;
                for &(_, _, w) in &b.levels {
                    if area + 1e-7 >= required {
                        break;
                    }
                    area += w;
                    next[idx] += 1;
                }
            }
        }
        if !overload {
            let (err, cost) = super::super::eval_primal(lp, &x);
            if err <= 1e-7 && cost < best_cost {
                best = Some(x.clone());
                incumbent.clone_from(&design);
                best_cost = cost
            }
        }
        if design == next || stable >= 5 {
            if step > 3000 {
                break;
            }
            stable = 0;
            design.clone_from(&incumbent);
            for _ in 0..1 + rng.index(12) {
                let j = rng.index(bars.len());
                let levels = bars[j].levels.len();
                design[j] = rng.index(levels + 1);
            }
        } else {
            stable += 1;
            design = next;
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    // Three displacement coordinates and two modes sharing one bar.
    fn fixture(load: [f64; 3], broken: bool) -> LinearProgram {
        let mut entries = vec![];
        let mut lo = vec![];
        let mut hi = vec![];
        let mut add = |l, h, r: &[(usize, f64)]| {
            entries.extend(r.iter().map(|&(j, v)| (lo.len(), j, v)));
            lo.push(l);
            hi.push(h);
        };
        let mut c = vec![0.; 33];
        let mut lx = vec![f64::NEG_INFINITY; 33];
        let mut ux = vec![f64::INFINITY; 33];
        let mut int = vec![false; 33];
        let mut eq = [vec![], vec![], vec![]];
        for (i, indices) in [&[0][..], &[1], &[2], &[0, 1], &[1, 2]].iter().enumerate() {
            let x = 6 * i;
            let (z, p, y, q, w) = (x + 1, x + 2, x + 3, x + 4, x + 5);
            c[x] = (i + 1) as f64;
            lx[z] = 0.;
            ux[z] = 1.;
            int[z] = true;
            let inf = f64::INFINITY;
            add(-1., -1., &[(x, -1.), (z, 1.)]);
            add(-inf, 0., &[(x, -1.), (y, -1.)]);
            add(-inf, 1., &[(y, 1.)]);
            add(-1., inf, &[(y, 1.)]);
            add(0., 0., &[(y, -1.), (w, 1.)]);
            let mut geom = vec![(w, -1.)];
            for &j in *indices {
                geom.push((30 + j, 1.));
                eq[j].push((q, 1.));
            }
            add(0., 0., &geom);
            add(0., 0., &[(q, -1.), (y, 1.), (p, 1.)]);
            add(-inf, 0., &[(p, 1.), (z, -1.)]);
            add(0., inf, &[(p, 1.), (z, 1.)]);
            add(
                -inf,
                if broken && i == 3 { 1.01 } else { 1. },
                &[(p, 1.), (z, 1.), (y, -1.)],
            );
            add(-1., inf, &[(p, 1.), (z, -1.), (y, -1.)]);
        }
        for (v, r) in load.into_iter().zip(eq) {
            add(v, v, &r)
        }
        LinearProgram::from_triplets(
            33,
            lo.len(),
            0.,
            c,
            lx,
            ux,
            lo,
            hi,
            int,
            vec![String::new(); 33],
            entries,
        )
    }

    #[test]
    fn transfer_matches_exhaustive_designs_and_rejects_weakened_gate() {
        let end = Instant::now() + Duration::from_secs(10);
        for f in [0.5, 1.25, 1.7, 2.1, 2.5] {
            let lp = fixture([f, 0.5, -f], false);
            let mut best = f64::INFINITY;
            for mask in 0..32 {
                let mut fixed = lp.clone();
                for j in 0..5 {
                    let v = ((mask >> j) & 1) as f64;
                    fixed.lx[6 * j + 1] = v;
                    fixed.ux[6 * j + 1] = v;
                }
                // Independently solve the three balance equations by
                // eliminating the two outer displacement coordinates.
                let [a, b, c, d, e] = std::array::from_fn(|j| 1. + fixed.lx[6 * j + 1]);
                let mid = (0.5 - d * f / (a + d) + e * f / (c + e))
                    / (b + a * d / (a + d) + c * e / (c + e));
                let left = (f - d * mid) / (a + d);
                let right = (-f - e * mid) / (c + e);
                if [left, mid, right, left + mid, right + mid]
                    .iter()
                    .all(|v| v.abs() <= 1. + 1e-9)
                {
                    best = best.min(a + 2. * b + 3. * c + 4. * d + 5. * e);
                }
            }
            let proposal = build(&lp, &mut Rng(123), end, end).unwrap();
            assert!(proposal.bound <= best && proposal.bound > best - 1e-8);
            assert_eq!(
                super::super::super::eval_primal(&lp, &proposal.point.unwrap()).1,
                best
            );
        }
        let bad = fixture([1., 0., -1.], true);
        assert_eq!(
            build(&bad, &mut Rng(0), end, end).unwrap().bound,
            f64::NEG_INFINITY
        );
    }
}
