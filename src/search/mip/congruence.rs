//! Bounded continuous durations linked by integral multiples of a
//! common period. Unit elimination supplies both modular cuts and
//! null-space moves. No assumption of total unimodularity is needed.
use super::{LinearProgram, LpStatus, MipResult, solve_dual_simplex};
use crate::Rng;
use crate::time::Instant;
use std::collections::HashSet;

pub(super) struct System {
    rows: Vec<Vec<i32>>,
    wraps: Vec<(usize, i32)>,
    period: i32,
    width: Vec<i32>,
    uncertain: Vec<u32>,
}
type Direction = Vec<(usize, i32)>;
struct Basis {
    rows: Vec<Vec<i32>>,
    pivots: Vec<usize>,
    free: Vec<usize>,
}
#[derive(Clone, Hash, PartialEq, Eq)]
struct Cut {
    terms: Direction,
    rhs: i32,
}

impl System {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        let n = lp.is_int.iter().position(|&v| v)?;
        let m = lp.num_cons;
        if !(4..=300).contains(&n)
            || m == 0
            || m >= n
            || m + n != lp.num_vars
            || lp.is_int[n..].contains(&false)
            || (0..n).any(|j| {
                lp.lx[j] != 0.
                    || lp.ux[j].fract() != 0.
                    || lp.ux[j] < 0.
                    || lp.c[j] < 0.
                    || lp.c[j] > 1e6
            })
            || lp.c[n..].iter().any(|&c| c != 0.)
        {
            return None;
        }
        let mut rows = vec![];
        let mut wraps = vec![];
        let mut period = None;
        for i in 0..m {
            if lp.lc[i] != lp.uc[i]
                || (lp.lc[i] - lp.lc[i].round()).abs() > 1e-12
                || lp.lc[i].abs() > 1e5
            {
                return None;
            }
            let mut row = vec![0; n + 1];
            row[n] = lp.lc[i].round() as i32;
            let mut z = None;
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                let j = lp.col_idx[k];
                let v = lp.row_val[k];
                if j >= n {
                    if !(2. ..=1000.).contains(&v.abs()) || v.fract() != 0. || z.is_some() {
                        return None;
                    }
                    let p = v.abs() as i32;
                    if period.replace(p).is_some_and(|q| q != p) {
                        return None;
                    }
                    z = Some((j, v as i32));
                } else if v.abs() == 1. {
                    row[j] = v as i32;
                } else {
                    return None;
                }
            }
            let pair = z?;
            if wraps.iter().any(|&(j, _)| j == pair.0) {
                return None;
            }
            wraps.push(pair);
            rows.push(row);
        }
        let period = period?;
        if lp.ux[..n].iter().any(|&v| v >= period as f64) {
            return None;
        }
        Some(Self {
            rows,
            wraps,
            period,
            uncertain: lp.lc.iter().map(|v| u32::from(v.fract() != 0.)).collect(),
            width: lp.ux[..n].iter().map(|&w| w as i32).collect(),
        })
    }

    fn basis(&self, order: &[usize]) -> Option<Basis> {
        let n = self.width.len();
        let mut rows = self.rows.clone();
        // Each original RHS is within 1e-12 of its integer center.
        // Bound accumulated errors in units of 1e-12, including
        // repeated pivots. Discard a basis above 1e-8 per row.
        let mut error = self.uncertain.clone();
        let mut pivots = vec![];
        let mut free = vec![];
        for &j in order {
            let i = pivots.len();
            let Some(k) = rows[i..].iter().position(|r| r[j] != 0) else {
                free.push(j);
                continue;
            };
            rows.swap(i, i + k);
            error.swap(i, i + k);
            let mut pivot = std::mem::take(&mut rows[i]);
            if pivot[j] < 0 {
                for v in &mut pivot {
                    *v = -*v;
                }
            }
            for (q, r) in rows.iter_mut().enumerate() {
                if r.is_empty() || r[j] == 0 {
                    continue;
                }
                error[q] += error[i];
                if error[q] > 10000 {
                    return None;
                }
                let a = r[j];
                for (v, &p) in r.iter_mut().zip(&pivot) {
                    *v -= a * p;
                }
                r[n] = r[n].rem_euclid(self.period);
                if r[..n].iter().any(|v| v.abs() > 1) {
                    return None;
                }
            }
            rows[i] = pivot;
            pivots.push(j);
        }
        (pivots.len() == rows.len()).then_some(Basis { rows, pivots, free })
    }

    // After complementing variables near their upper bounds the row is
    // A-B = r mod P. A projected free interval can absorb 'span'. Thus
    // A-B >= r-span or B-A >= P-r. If both sides are possible, use
    // A/(r-span)+B/(P-r) >= 1. All cut coefficients are integral.
    fn separate(
        &self,
        row: &[i32],
        ix: &[usize],
        x: &[f64],
        cost: &[f64],
        project: bool,
    ) -> Option<(f64, Cut)> {
        let mut rhs = row[x.len()];
        let (mut pos, mut neg, mut span) = (0, 0, 0);
        for &j in ix {
            let w = self.width[j];
            if project && cost[j] == 0. {
                span += w;
                if row[j] < 0 {
                    rhs += w;
                }
            } else {
                let flip = x[j] * 2. > w as f64;
                if flip {
                    rhs -= row[j] * w;
                }
                if (row[j] > 0) != flip {
                    pos += w;
                } else {
                    neg += w;
                }
            }
        }
        let r = rhs.rem_euclid(self.period);
        let (u, d) = (r - span, self.period - r);
        if u <= 0 {
            return None;
        }
        let (a, b, mut z) = if neg < d {
            (1, -1, u)
        } else if pos < u {
            (-1, 1, d)
        } else {
            (d, u, u * d)
        };
        let mut terms = vec![];
        let (mut act, mut sq) = (0., 0.);
        for &j in ix {
            if project && cost[j] == 0. {
                continue;
            }
            let w = self.width[j];
            let flip = x[j] * 2. > w as f64;
            let mut c = if (row[j] > 0) != flip { a } else { b };
            if flip {
                z -= c * w;
                c = -c;
            }
            terms.push((j, c));
            act += c as f64 * x[j];
            sq += (c * c) as f64;
        }
        let gap = z as f64 - act;
        (gap > 1e-6 && sq > 0.).then(|| (gap / sq.sqrt(), Cut { terms, rhs: z }))
    }

    fn dual(&self, lp: &LinearProgram, out: &mut MipResult, end: Option<Instant>) {
        let n = self.width.len();
        let mut rng = Rng(81);
        let mut active: Vec<Cut> = vec![];
        let mut x = vec![0.0_f64; n];
        for ep in 0..65 {
            let mut added = vec![];
            let mut seen = HashSet::new();
            for attempt in 0..20 {
                if end.is_some_and(|d| Instant::now() >= d) {
                    return;
                }
                let mut order: Vec<_> = (0..n).collect();
                let key: Vec<_> = order
                    .iter()
                    .map(|&j| {
                        let w = self.width[j] as f64;
                        let free = f64::from(lp.c[j] == 0.);
                        if ep > 1 && attempt < 14 {
                            rng.unit() * (0.5 + (attempt % 4) as f64)
                                - x[j].min(w - x[j]) * 0.8
                                - free * 8.
                        } else {
                            rng.unit() - w * 1.8 / self.period as f64 - free * 10.
                        }
                    })
                    .collect();
                order.sort_unstable_by(|&a, &b| key[a].total_cmp(&key[b]));
                let Some(basis) = self.basis(&order) else {
                    continue;
                };
                for row in &basis.rows {
                    let ix: Vec<_> = (0..n).filter(|&j| row[j] != 0).collect();
                    let free = ix.iter().filter(|&&j| lp.c[j] == 0.).count();
                    // Multiple zero-cost intervals tend to absorb
                    // the residue. Prefer wholly priced rows.
                    if free > 1 {
                        continue;
                    }
                    for hide in 0..=usize::from(free > 0) {
                        if let Some((rank, cut)) = self.separate(row, &ix, &x, &lp.c, hide == 1)
                            && seen.insert(cut.clone())
                        {
                            added.push((rank * if free == 0 { 3. } else { 1. }, cut));
                        }
                    }
                }
            }
            if added.is_empty() {
                continue;
            }
            added.sort_by(|a, b| b.0.total_cmp(&a.0));
            active.extend(added.into_iter().take(80).map(|(_, c)| c));
            let mut coo = vec![];
            for (i, c) in active.iter().enumerate() {
                for &(j, v) in &c.terms {
                    coo.push((i, j, v as f64));
                }
            }
            let m = active.len();
            let master = LinearProgram::from_triplets(
                n,
                m,
                lp.c0,
                lp.c[..n].to_vec(),
                vec![0.; n],
                lp.ux[..n].to_vec(),
                // Both branch distances may shrink by at most 1e-8.
                // The largest multiplier in a disjunctive cut is P.
                active
                    .iter()
                    .map(|c| (c.rhs as f64 - 1e-8 * self.period as f64).next_down())
                    .collect(),
                vec![f64::INFINITY; m],
                vec![false; n],
                vec![],
                coo,
            );
            let Some(sr) = solve_dual_simplex(&master, None, None, None, 3000, false, end) else {
                return;
            };
            let sol = sr.sol;
            out.lp_iters += sol.iterations as u64;
            if sol.status != LpStatus::Optimal {
                return;
            }
            out.retain_bound(sol.safe_dual_bound);
            x = sol.x;
            // Degenerate masters can give a useful cut zero price.
            // Carry a recent batch across solves to prevent cycling.
            active = active
                .into_iter()
                .zip(sol.y)
                .enumerate()
                .filter_map(|(i, (c, y))| (y.abs() > 1e-8 || i + 28 >= m).then_some(c))
                .collect();
        }
    }
    fn offer(&self, lp: &LinearProgram, out: &mut MipResult, x: &[i32]) {
        let mut point = vec![0.; lp.num_vars];
        for (j, &v) in x.iter().enumerate() {
            point[j] = v as f64;
        }
        for (r, &(j, a)) in self.rows.iter().zip(&self.wraps) {
            let gap = r[x.len()] - r.iter().zip(x).map(|(v, u)| v * u).sum::<i32>();
            if gap % a != 0 {
                return;
            }
            point[j] = (gap / a) as f64;
        }
        out.offer(lp, point);
    }

    fn primal(&self, lp: &LinearProgram, out: &mut MipResult, end: Option<Instant>) {
        let n = self.width.len();
        let p = self.period;
        let mut rng = Rng(12);
        let mut moves: Vec<Direction> = vec![];
        let mut x = vec![0; n];
        let scale = lp.c[..n].iter().copied().fold(1., f64::max) / 1000.;
        let dist = |j: usize, v: i32| (v - self.width[j]).max(0).min(p - v);
        let mut initialized = false;
        for epoch in 0..240 {
            let mut order: Vec<_> = (0..n).collect();
            let key: Vec<_> = order
                .iter()
                .map(|&j| {
                    rng.unit()
                        + 1.2 * f64::from(lp.c[j] == 0.)
                        + self.width[j] as f64 * 1.8 / p as f64
                })
                .collect();
            order.sort_unstable_by(|&a, &b| key[b].total_cmp(&key[a]));
            let Some(basis) = self.basis(&order) else {
                continue;
            };
            for &j in &basis.free {
                let mut mv = vec![(j, 1)];
                for (r, &k) in basis.rows.iter().zip(&basis.pivots) {
                    if r[j] != 0 {
                        mv.push((k, -r[j]));
                    }
                }
                if mv.len() < 44 {
                    moves.push(mv);
                }
            }
            if moves.is_empty() {
                return;
            }
            if !initialized {
                initialized = true;
                for (r, &j) in basis.rows.iter().zip(&basis.pivots) {
                    x[j] = r[n].rem_euclid(p);
                }
            } else if epoch % 4 != 0
                && out.primal_obj.is_finite()
                && out.x[..n].iter().all(|v| v.fract() == 0.)
            {
                for (v, &q) in x.iter_mut().zip(&out.x) {
                    *v = q.round() as i32;
                }
            }
            let mut err: i32 = x.iter().enumerate().map(|(j, &v)| dist(j, v)).sum();
            let mut val = lp.c0
                + x.iter()
                    .zip(&lp.c)
                    .map(|(&v, &c)| v as f64 * c)
                    .sum::<f64>();
            for step in 0..85000 {
                if step % 1024 == 0 && end.is_some_and(|d| Instant::now() >= d) {
                    return;
                }
                let mv = &moves[rng.index(moves.len())];
                let d = if rng.index(3) == 0 {
                    let (j, s) = mv[rng.index(mv.len())];
                    (-s * x[j]).rem_euclid(p)
                } else if rng.index(5) == 0 {
                    rng.index(p as usize - 1) as i32 + 1
                } else if rng.index(2) == 0 {
                    1
                } else {
                    p - 1
                };
                if d == 0 {
                    continue;
                }
                let mut dv = 0.;
                let mut de = 0;
                let update = |v: i32, s: i32| {
                    let w = v + s * d;
                    if w < 0 {
                        w + p
                    } else if w >= p {
                        w - p
                    } else {
                        w
                    }
                };
                for &(j, s) in mv {
                    let v = update(x[j], s);
                    dv += lp.c[j] * (v - x[j]) as f64;
                    de += dist(j, v) - dist(j, x[j]);
                }
                let t = step as f64 / 85000.;
                let temp = if epoch % 4 == 0 { 7300. } else { 1600. } * (-5. * t).exp();
                let gain = dv / scale + de as f64 * (3300. + 30000. * t);
                if gain > 0. && rng.unit() > (-gain / temp).exp() {
                    continue;
                }
                for &(j, s) in mv {
                    x[j] = update(x[j], s);
                }
                val += dv;
                err += de;
                if err == 0 && val < out.primal_obj - 1e-5 {
                    self.offer(lp, out, &x);
                }
            }
        }
    }

    pub(super) fn improve(&self, lp: &LinearProgram, out: &mut MipResult, end: Option<Instant>) {
        let early = end.map(|d| d - d.saturating_duration_since(Instant::now()).mul_f64(0.45));
        self.dual(lp, out, early);
        self.primal(lp, out, end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_complement_and_projection_preserves_fractional_solutions() {
        let sys = System {
            rows: vec![],
            wraps: vec![],
            period: 5,
            width: vec![4, 3, 2],
            uncertain: vec![],
        };
        let mut emitted = 0;
        for rhs in -4..=4 {
            for signs in 0..8 {
                let sign = |j| if signs & (1 << j) == 0 { 1 } else { -1 };
                let row = [sign(0), sign(1), sign(2), rhs];
                for flip in 0..8 {
                    let x = std::array::from_fn::<_, 3, _>(|j| {
                        if flip & (1 << j) == 0 {
                            0.
                        } else {
                            sys.width[j] as f64
                        }
                    });
                    for project in [false, true] {
                        let Some((_, cut)) =
                            sys.separate(&row, &[0, 1, 2], &x, &[1., 2., 0.], project)
                        else {
                            continue;
                        };
                        emitted += 1;
                        for a in 0..=8 {
                            for b in 0..=6 {
                                for c in 0..=4 {
                                    let y = [a, b, c];
                                    if (sign(0) * a + sign(1) * b + sign(2) * c - 2 * rhs) % 10 == 0
                                    {
                                        assert!(
                                            cut.terms.iter().map(|&(j, q)| q * y[j]).sum::<i32>()
                                                >= 2 * cut.rhs
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        assert!(emitted > 100);
    }
}
