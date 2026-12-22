//! Project disjoint exact-one rows and their affine output columns. For
//! fixed prices of a few integer resources, every other row is a sum of
//! independent functions of the choices. Domain minima give a necessary
//! support test even if the rows share all of their groups.
use super::{Instant, LinearProgram, Proposal, row, unique_columns, valid};
use std::collections::BTreeMap;
struct Group {
    bits: Vec<usize>,
    outputs: Vec<(usize, Vec<i64>)>,
}
struct Part {
    group: usize,
    terms: Vec<(usize, i64)>,
}
struct Limit {
    rhs: i64,
    prices: Vec<(usize, i64)>,
    parts: Vec<Part>,
}
struct Model {
    groups: Vec<Group>,
    resources: Vec<usize>,
    limits: Vec<Limit>,
}
#[derive(Clone)]
struct Domain {
    active: Vec<bool>,
    size: usize,
}
fn small(a: f64) -> bool {
    a.fract() == 0. && a.abs() <= 100_000.
}
impl Model {
    fn read(lp: &LinearProgram) -> Option<Self> {
        let resources: Vec<_> = (0..lp.num_vars).filter(|&j| lp.c[j] != 0.).collect();
        valid(
            (1..=4).contains(&resources.len())
                && lp.c0 == 0.
                && lp.num_vars <= 50_000
                && lp.num_cons <= 10_000
                && lp.is_int.iter().all(|&x| x)
                && resources.iter().all(|&j| lp.c[j] > 0. && small(lp.c[j]))
                && lp
                    .row_val
                    .iter()
                    .chain(&lp.lx)
                    .chain(&lp.ux)
                    .all(|&x| small(x))
                && lp.lx.iter().zip(&lp.ux).all(|(&a, &b)| a >= 0. && b >= a)
                && unique_columns(lp),
        )?;
        let mut groups = vec![];
        let mut owner = vec![None; lp.num_vars];
        let mut output = vec![None; lp.num_vars];
        for i in 0..lp.num_cons {
            if lp.lc[i] != 1. || lp.uc[i] != 1. {
                continue;
            }
            let mut bits = vec![];
            for (j, a) in row(lp, i) {
                valid(
                    a == 1.
                        && lp.c[j] == 0.
                        && lp.lx[j] == 0.
                        && lp.ux[j] <= 1.
                        && owner[j].replace((groups.len(), bits.len())).is_none(),
                )?;
                bits.push(j);
            }
            valid(!bits.is_empty() && groups.len() < 128)?;
            groups.push(Group {
                bits,
                outputs: vec![],
            });
        }
        valid(!groups.is_empty())?;
        for i in 0..lp.num_cons {
            if lp.lc[i] != lp.uc[i] || lp.uc[i] == 1. {
                continue;
            }
            valid(lp.uc[i] == 0.)?;
            let mut link = None;
            let mut index = None;
            for (j, a) in row(lp, i) {
                if let Some((g, _)) = owner[j] {
                    valid(index.replace(g).is_none_or(|old| old == g))?
                } else {
                    valid(a == -1. && lp.c[j] == 0. && link.replace(j).is_none())?
                }
            }
            let g = index?;
            let j = link?;
            let group = &mut groups[g];
            valid(
                group.outputs.len() < 8 && output[j].replace((g, group.outputs.len())).is_none(),
            )?;
            let mut values = vec![0; group.bits.len()];
            for (k, a) in row(lp, i) {
                if let Some((_, v)) = owner[k] {
                    values[v] = a as i64
                }
            }
            group.outputs.push((j, values));
        }
        valid((0..lp.num_vars).all(|j| owner[j].is_some() || output[j].is_some() || lp.c[j] > 0.))?;
        // Each activity is bounded by 50000 * 100000², including
        // substitution. All arithmetic below is exact in i64.
        let mut limits = vec![];
        let mut space = 0;
        for i in 0..lp.num_cons {
            if lp.lc[i] == lp.uc[i] {
                continue;
            }
            valid(lp.lc[i] == f64::NEG_INFINITY && small(lp.uc[i]))?;
            let mut prices = vec![];
            let mut table = BTreeMap::new();
            for (j, a) in row(lp, i) {
                if lp.c[j] > 0. {
                    prices.push((resources.binary_search(&j).ok()?, a as i64));
                    continue;
                }
                let (g, k) = owner[j].or(output[j])?;
                let values = table
                    .entry(g)
                    .or_insert_with(|| vec![0i64; groups[g].bits.len()]);
                if owner[j].is_some() {
                    values[k] += a as i64
                } else {
                    for (x, &v) in values.iter_mut().zip(&groups[g].outputs[k].1) {
                        *x += v * a as i64
                    }
                }
            }
            let mut parts = vec![];
            for (group, v) in table {
                // A missing zero can only lose support when the minimum
                // is negative. Keep those zeros explicitly.
                let signed = v.iter().any(|&a| a < 0);
                let terms: Vec<_> = v
                    .into_iter()
                    .enumerate()
                    .filter(|&(_, a)| signed || a != 0)
                    .collect();
                space += terms.len();
                valid(space <= 2_000_000)?;
                parts.push(Part { group, terms });
            }
            limits.push(Limit {
                rhs: lp.uc[i] as i64,
                prices,
                parts,
            });
        }
        Some(Self {
            groups,
            resources,
            limits,
        })
    }

    fn domains(&self, lp: &LinearProgram) -> Vec<Domain> {
        self.groups
            .iter()
            .map(|g| {
                let active: Vec<_> = g
                    .bits
                    .iter()
                    .enumerate()
                    .map(|(k, &j)| {
                        lp.ux[j] == 1.
                            && g.outputs.iter().all(|(col, v)| {
                                (lp.lx[*col]..=lp.ux[*col]).contains(&(v[k] as f64))
                            })
                    })
                    .collect();
                Domain {
                    size: active.iter().filter(|&&a| a).count(),
                    active,
                }
            })
            .collect()
    }
    fn filter(&self, d: &mut [Domain], prices: &[i64], end: Instant) -> Option<bool> {
        if d.iter().any(|g| g.size == 0) {
            return Some(false);
        }
        let mut minima = Vec::with_capacity(self.groups.len());
        loop {
            valid(Instant::now() < end)?;
            let mut changed = false;
            for limit in &self.limits {
                let mut slack = limit.rhs;
                for &(j, a) in &limit.prices {
                    slack -= a * prices[j]
                }
                minima.clear();
                for part in &limit.parts {
                    let g = &d[part.group];
                    let mut count = 0;
                    let mut low = i64::MAX;
                    for &(k, a) in &part.terms {
                        if g.active[k] {
                            count += 1;
                            low = low.min(a)
                        }
                    }
                    if count < g.size {
                        low = low.min(0)
                    }
                    slack -= low;
                    minima.push(low);
                }
                if slack < 0 {
                    return Some(false);
                }
                for (part, &low) in limit.parts.iter().zip(&minima) {
                    let g = &mut d[part.group];
                    if g.size == 1 {
                        continue;
                    }
                    for &(k, a) in &part.terms {
                        if a > slack + low && g.active[k] {
                            g.active[k] = false;
                            g.size -= 1;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                return Some(true);
            }
        }
    }

    // None is an interruption. Some(None) means the box was exhausted.
    fn visit(
        &self,
        mut d: Vec<Domain>,
        prices: &[i64],
        end: Instant,
    ) -> Option<Option<Vec<usize>>> {
        if !self.filter(&mut d, prices, end)? {
            return Some(None);
        }
        let Some((i, g)) = d
            .iter()
            .enumerate()
            .filter(|(_, g)| g.size > 1)
            .min_by_key(|(_, g)| g.size)
        else {
            return Some(Some(
                d.iter()
                    .map(|g| g.active.iter().position(|&a| a))
                    .collect::<Option<_>>()?,
            ));
        };
        let group = &self.groups[i];
        let mut options: Vec<_> = (0..g.active.len()).filter(|&k| g.active[k]).collect();
        options.sort_by_key(|&k| group.outputs.iter().map(|(_, v)| v[k]).max().unwrap_or(0));
        for k in options {
            valid(Instant::now() < end)?;
            let mut child = d.clone();
            child[i].active.fill(false);
            child[i].active[k] = true;
            child[i].size = 1;
            if let Some(x) = self.visit(child, prices, end)? {
                return Some(Some(x));
            }
        }
        Some(None)
    }
}

pub(super) fn build(lp: &LinearProgram, end: Instant) -> Option<Proposal> {
    let m = Model::read(lp)?;
    let root = m.domains(lp);
    let mut levels = vec![(0i64, vec![])];
    for &j in &m.resources {
        let mut next = vec![];
        valid(levels.len() * (1 + (lp.ux[j] - lp.lx[j]) as usize) <= 50_000)?;
        for (cost, values) in levels {
            for v in lp.lx[j] as i64..=lp.ux[j] as i64 {
                let mut p = values.clone();
                p.push(v);
                next.push((cost + v * lp.c[j] as i64, p));
            }
        }
        levels = next;
    }
    levels.sort_unstable();
    for (cost, p) in levels {
        let Some(selection) = m.visit(root.clone(), &p, end)? else {
            continue;
        };
        let mut x = vec![0.; lp.num_vars];
        for (g, k) in m.groups.iter().zip(selection) {
            x[g.bits[k]] = 1.;
            for (j, v) in &g.outputs {
                x[*j] = v[k] as f64
            }
        }
        for (&j, v) in m.resources.iter().zip(p) {
            x[j] = v as f64
        }
        valid(super::super::eval_primal(lp, &x) == (0., cost as f64))?;
        return Some(Proposal {
            point: Some(x),
            bound: cost as f64,
            iters: 0,
        });
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn projected_support_matches_enumeration_with_signed_terms_and_implicit_zeros() {
        let end = Instant::now() + Duration::from_secs(10);
        for seed in 0..128 {
            // Exactly one of each pair. Output is 2*a + 3*b.
            let mut t = vec![
                (0, 0, 1.),
                (0, 1, 1.),
                (1, 2, 1.),
                (1, 3, 1.),
                (2, 4, -1.),
                (2, 0, 2.),
                (2, 1, 3.),
                (3, 4, -1.),
                (3, 2, 3.),
                (3, 5, -1.),
                (4, 5, -1.),
            ];
            for j in 0..4 {
                t.push((4, j, ((seed >> (j * 2)) & 3) as f64 - 1.));
            }
            let lp = LinearProgram::from_triplets(
                6,
                5,
                0.,
                vec![0., 0., 0., 0., 0., 3.],
                vec![0.; 6],
                vec![1., 1., 1., 1., 3., 5.],
                vec![1., 1., 0., f64::NEG_INFINITY, f64::NEG_INFINITY],
                vec![1., 1., 0., 0., 0.],
                vec![true; 6],
                vec![],
                t,
            );
            let ans = build(&lp, end).unwrap();
            let mut best = f64::INFINITY;
            for j in 0..2 {
                for k in 2..4 {
                    let required = (1.0 - f64::from(j)).max(0.) * f64::from(k == 2);
                    let load = (((seed >> (2 * j)) & 3) + ((seed >> (2 * k)) & 3)) as f64 - 2.;
                    best = best.min(3. * required.max(load));
                }
            }
            assert_eq!(ans.bound, best);
            assert!(build(&lp, Instant::now()).is_none());
        }
    }
}
