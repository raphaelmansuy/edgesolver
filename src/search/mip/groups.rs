//! Price complete groups for assignment models with pairwise penalties.
//! Exactly one epigraph row per task is charged in its assigned group.
//! Dropping the other rows relaxes the model.
use super::{LinearProgram, MipResult};
use crate::Rng;
use crate::time::Instant;

pub(super) struct Groups {
    size: Vec<usize>,
    pair: Vec<Vec<i64>>,
    costs: Vec<Vec<i64>>,
}
impl Groups {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        let n = lp.is_int.iter().position(|&v| v)?;
        if !(4..=30).contains(&n) || lp.c0 != 0. || !lp.num_vars.is_multiple_of(n) {
            return None;
        }
        let m = lp.num_vars / n - 1;
        if !(2..=10).contains(&m)
            || lp.num_cons != n * m + n + m
            || (0..lp.num_vars).any(|j| {
                if j < n {
                    lp.c[j] != 1. || lp.lx[j] < 0.
                } else {
                    lp.c[j] != 0. || !lp.is_int[j] || lp.lx[j] != 0. || lp.ux[j] != 1.
                }
            })
        {
            return None;
        }
        let row =
            |i: usize| (lp.row_ptr[i]..lp.row_ptr[i + 1]).map(|k| (lp.col_idx[k], lp.row_val[k]));
        let mut size = vec![];
        for g in 0..m {
            let i = n * m + n + g;
            let b = lp.lc[i];
            if !(1. ..=7.).contains(&b)
                || b.fract() != 0.
                || lp.uc[i] != b
                || !row(i).eq((0..n).map(|a| (n + a * m + g, 1.)))
            {
                return None;
            }
            size.push(b as usize);
        }
        if size.iter().sum::<usize>() != n {
            return None;
        }
        let mut w = vec![vec![0; n]; n];
        for (a, weights) in w.iter_mut().enumerate() {
            let t = n * m + a;
            if lp.lc[t] != 1. || lp.uc[t] != 1. || !row(t).eq((0..m).map(|g| (n + a * m + g, 1.))) {
                return None;
            }
            for g in 0..m {
                let i = a * m + g;
                let mut r = row(i);
                if r.next() != Some((a, 1.)) {
                    return None;
                }
                let mut costs = vec![0; n];
                for (j, v) in r {
                    if j < n || (j - n) % m != g || !(-10000. ..=0.).contains(&v) || v.fract() != 0.
                    {
                        return None;
                    }
                    costs[(j - n) / m] = -v as i64;
                }
                if lp.lc[i] != -(costs[a] as f64) {
                    return None;
                }
                if g == 0 {
                    *weights = costs;
                } else if *weights != costs {
                    return None;
                }
            }
        }
        let pair = (0..n)
            .map(|a| (0..n).map(|b| w[a][b] + w[b][a]).collect())
            .collect();
        Some(Self {
            size,
            pair,
            costs: w,
        })
    }
    // Swapping tasks preserves all group cardinalities. Maintain
    // each task's load in each group, including unassigned groups
    // since any of their epigraph rows can determine its payment.
    pub(super) fn exchange(&self, lp: &LinearProgram, out: &mut MipResult, end: Option<Instant>) {
        let n = self.costs.len();
        let m = self.size.len();
        let mut group: Vec<_> = self
            .size
            .iter()
            .enumerate()
            .flat_map(|(g, &k)| std::iter::repeat_n(g, k))
            .collect();
        let mut load = vec![[0i64; 10]; n];
        let mut rng = Rng(211);
        let scale = self
            .pair
            .iter()
            .flatten()
            .copied()
            .max()
            .unwrap_or(1)
            .max(1) as f64;
        for _ in 0..8 {
            rng.shuffle(&mut group);
            for (r, w) in load.iter_mut().zip(&self.costs) {
                r.fill(0);
                for (&g, &v) in group.iter().zip(w) {
                    r[g] += v;
                }
            }
            let mut score = i64::MAX;
            for step in 0..12000 {
                if step % 512 == 0 && end.is_some_and(|d| Instant::now() >= d) {
                    return;
                }
                let i = rng.index(n);
                let j = rng.index(n);
                let (a, b) = (group[i], group[j]);
                if a == b {
                    continue;
                }
                let mut next = 0;
                let mut pay = [0i64; 30];
                for (k, (r, w)) in load.iter_mut().zip(&self.costs).enumerate() {
                    let delta = w[j] - w[i];
                    r[a] += delta;
                    r[b] -= delta;
                    pay[k] = r[..m].iter().copied().max().unwrap() - w[k];
                    next += pay[k];
                }
                let temp = scale * 0.45 * (-4. * step as f64 / 12000.).exp();
                if next > score && rng.unit() > ((score - next) as f64 / temp).exp() {
                    for (r, w) in load.iter_mut().zip(&self.costs) {
                        let delta = w[j] - w[i];
                        r[a] -= delta;
                        r[b] += delta;
                    }
                    continue;
                }
                group.swap(i, j);
                score = next;
                if (score as f64) < out.primal_obj {
                    let mut x = vec![0.; lp.num_vars];
                    for (k, &g) in group.iter().enumerate() {
                        x[k] = pay[k] as f64;
                        x[n + m * k + g] = 1.;
                    }
                    out.offer(lp, x);
                }
            }
        }
    }
    // Enumerate each size once. A mask stores the incidence column.
    fn extend(
        &self,
        start: usize,
        k: usize,
        mask: u32,
        cost: i64,
        sets: &mut Vec<(u32, i64)>,
    ) -> Option<()> {
        if sets.len() >= 450000 {
            return None;
        }
        if k == 0 {
            sets.push((mask, cost));
            return Some(());
        }
        for i in start..=self.pair.len() - k {
            let mut val = cost;
            let mut q = mask;
            while q != 0 {
                val += self.pair[i][q.trailing_zeros() as usize];
                q &= q - 1;
            }
            self.extend(i + 1, k - 1, mask | (1 << i), val, sets)?;
        }
        Some(())
    }
}

// Integral task prices in units of 1/256. For any prices, sum the
// cheapest reduced group costs and add the price of covering every
// task once. Repeated groups are allowed in this relaxation.
pub(super) fn bound(model: &Groups, upper: f64, end: Option<Instant>) -> Option<f64> {
    let n = model.pair.len();
    let mut pools = vec![];
    for k in 1..=7 {
        let mult = model.size.iter().filter(|&&v| v == k).count() as i64;
        if mult > 0 {
            let mut sets = vec![];
            model.extend(0, k, 0, 0, &mut sets)?;
            pools.push((mult, sets));
        }
    }
    let mut p = [0i64; 30];
    let mut best = 0;
    let target = (upper * 256.).clamp(0., 1e9) as i64;
    for _ in 0..80 {
        if end.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        let mut gradient = [1i64; 30];
        let mut value: i64 = p[..n].iter().sum();
        for (mult, pool) in &pools {
            let mut opt = (i64::MAX, 0);
            for &(mask, cost) in pool {
                let mut q = mask;
                let mut z = cost * 256;
                while q != 0 {
                    z -= p[q.trailing_zeros() as usize];
                    q &= q - 1;
                }
                if z < opt.0 {
                    opt = (z, mask);
                }
            }
            value += mult * opt.0;
            while opt.1 != 0 {
                gradient[opt.1.trailing_zeros() as usize] -= mult;
                opt.1 &= opt.1 - 1;
            }
        }
        best = best.max(value);
        let norm = gradient[..n].iter().map(|g| g * g).sum::<i64>();
        if norm == 0 || best >= target {
            break;
        }
        let step = ((target - value) / (2 * norm)).clamp(1, 100000);
        for (q, g) in p[..n].iter_mut().zip(gradient) {
            *q += step * g;
        }
    }
    // Every charged group has integral cost, even with continuous epigraphs.
    Some(((best + 255) / 256) as f64)
}
