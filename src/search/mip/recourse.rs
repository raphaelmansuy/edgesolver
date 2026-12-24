//! Eliminate one continuous variable while searching binary neighborhoods.
//! A binary pattern leaves an interval for y. Its best feasible endpoint
//! gives the exact conditional objective, including when the active row
//! changes. No LP refactorization is needed for a swap.
use super::{LinearProgram, MipResult, Status, eval_primal};
use crate::time::Instant;

pub(super) fn column(lp: &LinearProgram) -> Option<usize> {
    if !(3..=1024).contains(&lp.num_vars) || !(1..=128).contains(&lp.num_cons) {
        return None;
    }
    let mut continuous = None;
    for j in 0..lp.num_vars {
        if !lp.is_int[j] {
            if continuous.replace(j).is_some() {
                return None;
            }
        } else if lp.lx[j] != 0. || lp.ux[j] != 1. {
            return None;
        }
    }
    continuous
}

struct Recourse<'a> {
    lp: &'a LinearProgram,
    y: usize,
    columns: Vec<f64>,
}
impl<'a> Recourse<'a> {
    fn new(lp: &'a LinearProgram, y: usize) -> Self {
        let mut columns = vec![0.; (lp.num_vars + 1) * lp.num_cons];
        for j in 0..lp.num_vars {
            for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                columns[j * lp.num_cons + lp.row_idx[k]] += lp.col_val[k];
            }
        }
        Self { lp, y, columns }
    }

    fn col(&self, j: usize) -> &[f64] {
        let m = self.lp.num_cons;
        &self.columns[j * m..(j + 1) * m]
    }

    fn price(&self, ax: &[f64], add: usize) -> Option<f64> {
        let lp = self.lp;
        let (mut lo, mut hi) = (lp.lx[self.y], lp.ux[self.y]);
        let a = self.col(self.y);
        let bump = self.col(add);
        for i in 0..lp.num_cons {
            let v = ax[i] + bump[i];
            if a[i] == 0. {
                if v < lp.lc[i] - 1e-8 || v > lp.uc[i] + 1e-8 {
                    return None;
                }
            } else {
                let l = (lp.lc[i] - v) / a[i];
                let h = (lp.uc[i] - v) / a[i];
                lo = lo.max(l.min(h));
                hi = hi.min(l.max(h));
                if lo > hi + 1e-8 {
                    return None;
                }
            }
        }
        let y = if lp.c[self.y] == 0. {
            0f64.clamp(lo, hi.max(lo))
        } else if lp.c[self.y] > 0. {
            lo
        } else {
            hi
        };
        y.is_finite().then_some(y)
    }
    fn accept(&self, result: &mut MipResult, x: &[f64]) -> bool {
        let (err, obj) = eval_primal(self.lp, x);
        if err <= 1e-7 && obj < result.primal_obj - 1e-8 {
            result.x.copy_from_slice(x);
            result.primal_obj = obj;
            result.violation = err;
            true
        } else {
            false
        }
    }
}

pub(super) fn polish(
    lp: &LinearProgram,
    y: usize,
    result: &mut MipResult,
    deadline: Option<Instant>,
) {
    if result.status != Status::Feasible || deadline.is_some_and(|d| Instant::now() >= d) {
        return;
    }
    let n = lp.num_vars;
    let m = lp.num_cons;
    // The final all-zero column means a single insertion or removal.
    let model = Recourse::new(lp, y);
    let mut x: Vec<_> = result.x.iter().map(|v| v.round()).collect();
    let mut tabu = vec![0usize; n + 1];
    let mut ax = vec![0.; m];
    let mut trial = vec![0.; m];
    let mut probes = 0usize;
    for step in 0..96 {
        x[y] = 0.;
        lp.mul_a(&x, &mut ax);
        let cost = lp.c0 + x.iter().zip(&lp.c).map(|(v, c)| v * c).sum::<f64>();
        let mut selected = None;
        let mut best = f64::INFINITY;
        for drop in 0..=n {
            if drop < n && x[drop] == 0. {
                continue;
            }
            for (r, &v) in model.col(drop).iter().enumerate() {
                trial[r] = ax[r] - v;
            }
            let z = cost - lp.c.get(drop).copied().unwrap_or(0.);
            for add in 0..=n {
                if add == y || add == drop || (add < n && x[add] != 0.) {
                    continue;
                }
                if probes.is_multiple_of(256)
                    && (probes >= 500_000 || deadline.is_some_and(|d| Instant::now() >= d))
                {
                    return;
                }
                probes += 1;
                let Some(value) = model.price(&trial, add) else {
                    continue;
                };
                let obj = z + lp.c.get(add).copied().unwrap_or(0.) + lp.c[y] * value;
                if obj < best
                    && (obj < result.primal_obj - 1e-7 || tabu[add].max(tabu[drop]) <= step)
                {
                    selected = Some((drop, add, value));
                    best = obj;
                }
            }
        }
        let Some((drop, add, value)) = selected else {
            break;
        };
        if drop < n {
            x[drop] = 0.;
            tabu[drop] = step + 5 + step % 7;
        }
        if add < n {
            x[add] = 1.;
            tabu[add] = step + 3 + step % 5;
        }
        x[y] = value;
        if best < result.primal_obj - 1e-8 {
            model.accept(result, &x);
        }
    }
}

// For a tight cardinality budget, try all exchanges within the uncut LP
// support. This is primal rounding only. Even a value of one in the LP
// is allowed to leave the support. Keep partial sums on the recursion stack.
pub(super) fn round_support(
    lp: &LinearProgram,
    root: &[f64],
    deadline: Option<Instant>,
) -> Option<MipResult> {
    let y = column(lp)?;
    let budget = (0..lp.num_cons).find(|&i| {
        let range = lp.row_ptr[i]..lp.row_ptr[i + 1];
        range.len() == lp.num_vars - 1
            && lp.uc[i].fract() == 0.
            && range
                .into_iter()
                .all(|k| lp.row_val[k] == 1. && lp.col_idx[k] != y)
    })?;
    let k = lp.uc[budget] as usize;
    let support: Vec<_> = (0..lp.num_vars)
        .filter(|&j| j != y && root[j] > 1e-7)
        .collect();
    let n = support.len();
    if k == 0
        || k >= n
        || n > 64
        || (support.iter().map(|&j| root[j]).sum::<f64>() - k as f64).abs() > 1e-5
    {
        return None;
    }
    let mut size = 1;
    for i in 1..=k.min(n - k) {
        size = size * (n + 1 - i) / i;
        if size * lp.num_cons > 5_000_000 {
            return None;
        }
    }
    let model = Recourse::new(lp, y);
    let mut best = MipResult::unknown(lp.num_vars);
    let mut x = vec![0.; lp.num_vars];
    let mut probes = 0usize;
    let mut visit = |x: &mut [f64], ax: &[f64], cost: f64| {
        probes += 1;
        if probes.is_multiple_of(256) && deadline.is_some_and(|d| Instant::now() >= d) {
            return false;
        }
        if let Some(v) = model.price(ax, lp.num_vars)
            && cost + lp.c[y] * v < best.primal_obj
        {
            x[y] = v;
            model.accept(&mut best, x);
        }
        true
    };
    model.subsets(&support, k, &mut x, &[0.; 128], lp.c0, &mut visit);
    best.primal_obj.is_finite().then_some(best)
}

impl Recourse<'_> {
    fn subsets(
        &self,
        support: &[usize],
        k: usize,
        x: &mut [f64],
        ax: &[f64; 128],
        cost: f64,
        visit: &mut impl FnMut(&mut [f64], &[f64], f64) -> bool,
    ) -> bool {
        if k == 0 {
            return visit(x, ax, cost);
        }
        let mut next = [0.; 128];
        for pos in 0..=support.len() - k {
            let j = support[pos];
            for (i, &a) in self.col(j).iter().enumerate() {
                next[i] = ax[i] + a;
            }
            x[j] = 1.;
            if !self.subsets(
                &support[pos + 1..],
                k - 1,
                x,
                &next,
                cost + self.lp.c[j],
                visit,
            ) {
                return false;
            }
            x[j] = 0.;
        }
        true
    }
}
