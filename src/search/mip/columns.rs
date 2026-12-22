//! Restricted LPs propose prices for wide systems. Only full-matrix
//! repricing or a complete original-space partition search certifies a
//! bound. Infeasibility of a restricted LP is always local.
use super::{Instant, LinearProgram, LpStatus, solve_sparse_dual_simplex};
use std::time::Duration;

fn restrict(lp: &LinearProgram, ids: &[usize]) -> LinearProgram {
    let mut entries = vec![];
    for (k, &j) in ids.iter().enumerate() {
        for p in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            entries.push((lp.row_idx[p], k, lp.col_val[p]));
        }
    }
    let subset = |v: &[f64]| ids.iter().map(|&j| v[j]).collect::<Vec<_>>();
    let mut cost = subset(&lp.c);
    let mut upper = subset(&lp.ux);
    // Artificial columns make zero structural activity admissible.
    // Their penalties affect price discovery only.
    {
        let penalty = 4. * cost.iter().map(|v| v.abs()).fold(1., f64::max);
        for i in 0..lp.num_cons {
            let b = lp.lc[i].max(0.) + lp.uc[i].min(0.);
            if b != 0. {
                entries.push((i, cost.len(), b.signum()));
                cost.push(penalty);
                upper.push(b.abs());
            }
        }
    }
    let n = cost.len();
    LinearProgram::from_triplets(
        n,
        lp.num_cons,
        lp.c0,
        cost,
        vec![0.; n],
        upper,
        lp.lc.clone(),
        lp.uc.clone(),
        vec![false; n],
        vec![String::new(); n],
        entries,
    )
}

// Include cheap representatives of each row as well as the globally
// most attractive columns. This keeps a rare row from losing all support.
fn choose(lp: &LinearProgram, score: &[f64], limit: usize) -> Vec<usize> {
    let mut ids: Vec<_> = (0..lp.num_vars).collect();
    let cmp = |&a: &usize, &b: &usize| score[a].total_cmp(&score[b]).then(a.cmp(&b));
    let cap = lp.num_cons * limit;
    ids.select_nth_unstable_by(cap, cmp);
    ids.truncate(cap);
    let mut candidates = vec![];
    for i in 0..lp.num_cons {
        let row = &lp.col_idx[lp.row_ptr[i]..lp.row_ptr[i + 1]];
        let k = limit.min(row.len());
        if row.len() > k {
            candidates.clear();
            candidates.extend_from_slice(row);
            candidates.select_nth_unstable_by(k, cmp);
            ids.extend_from_slice(&candidates[..k]);
        } else {
            ids.extend_from_slice(row)
        }
    }

    ids.sort_unstable();
    ids.dedup();
    ids
}

struct Prices {
    pub bound: f64,
    pub iters: u64,
    pub y: Vec<f64>,
}

fn price(lp: &LinearProgram, end: Instant) -> Option<Prices> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if m == 0
        || m > 160
        || n < 4096
        || n < 32 * m
        || lp.row_val.len() > 2_000_000
        || lp.lx.iter().any(|&b| b != 0.)
        || lp.ux.iter().any(|&b| !b.is_finite() || b < 0.)
        || Instant::now() >= end
    {
        return None;
    }
    let mut score = lp.c.clone();
    for (j, v) in score.iter_mut().enumerate() {
        *v /= lp.col_val[lp.col_ptr[j]..lp.col_ptr[j + 1]]
            .iter()
            .map(|a| a.abs())
            .sum::<f64>()
            .max(1e-12);
    }
    let mut ids = choose(lp, &score, 8);
    let mut used = vec![false; n];
    let mut prices = Prices {
        bound: f64::NEG_INFINITY,
        iters: 0,
        y: vec![],
    };
    let mut aty = vec![0.; n];
    for _ in 0..16 {
        if Instant::now() >= end {
            break;
        }
        for &j in &ids {
            used[j] = true
        }
        let restricted = restrict(lp, &ids);
        let Some(result) =
            solve_sparse_dual_simplex(&restricted, None, None, None, 3000, false, Some(end))
        else {
            break;
        };
        let sol = result.sol;
        prices.iters += sol.iterations as u64;
        if sol.status != LpStatus::Optimal || sol.y.iter().any(|v| !v.is_finite()) {
            break;
        }
        let value = lp.safe_dual_bound(&sol.y, &lp.lx, &lp.ux);
        if value > prices.bound {
            prices.bound = value;
            prices.y.clone_from(&sol.y);
        }
        lp.mul_at(&sol.y, &mut aty);
        let mut add: Vec<_> = (0..n)
            .filter(|&j| !used[j] && aty[j] > lp.c[j] + 1e-8)
            .collect();
        if add.is_empty() {
            break;
        }
        let k = 4 * m;
        if add.len() > k {
            add.select_nth_unstable_by(k, |&a, &b| {
                (lp.c[a] - aty[a])
                    .total_cmp(&(lp.c[b] - aty[b]))
                    .then(a.cmp(&b))
            });
            add.truncate(k);
        }
        ids.extend(add);
    }
    Some(prices)
}

// Binary partitions with optional packing rows. Every completion chooses
// one disjoint column through the pivot row. Fixed-point costs avoid any
// use of simplex tolerances in the exhaustive-search certificate.
const SCALE: i128 = 1 << 20;
struct Search {
    masks: Vec<u128>,
    choices: Vec<Vec<usize>>,
    selected: Vec<usize>,
    best: Vec<usize>,
    costs: Vec<i128>,
    delta: Vec<i128>,
    objective: i128,
    remaining: u64,
    end: Instant,
}
impl Search {
    // False means at least one branch still needs examination.
    fn visit(&mut self, covered: u128, mut left: u128, cost: i128, lower: i128) -> bool {
        if cost.max(lower) >= self.objective {
            return true;
        }
        if self.remaining == 0 || Instant::now() >= self.end {
            return false;
        }
        self.remaining -= 1;
        if left == 0 {
            self.best.clone_from(&self.selected);
            self.objective = cost;
            return true;
        }
        let mut min = usize::MAX;
        let mut row = 0;
        let required = left;
        while left != 0 {
            let i = left.trailing_zeros() as usize;
            left &= left - 1;
            let stop = self.choices[i].partition_point(|&j| lower + self.delta[j] < self.objective);
            let count = self.choices[i][..stop]
                .iter()
                .filter(|&&j| self.masks[j] & covered == 0)
                .take(min)
                .count();
            if count == 0 {
                return true;
            }
            if count < min {
                row = i;
                min = count
            }
        }
        for k in 0..self.choices[row].len() {
            let j = self.choices[row][k];
            if lower + self.delta[j] >= self.objective {
                break;
            }
            let mask = self.masks[j];
            if mask & covered == 0 {
                self.selected.push(j);
                let done = self.visit(
                    covered | mask,
                    required & !mask,
                    cost + self.costs[j],
                    lower + self.delta[j],
                );
                self.selected.pop();
                if !done {
                    return false;
                }
            }
        }
        true
    }
}

fn recover(
    lp: &LinearProgram,
    p: &Prices,
    end: Instant,
    remaining: &mut u64,
) -> Option<(Vec<f64>, Option<f64>)> {
    if lp.num_cons > 128
        || p.y.len() != lp.num_cons
        || lp.c0 != 0.
        || lp.c.iter().any(|&v| !(0.0..=1e10).contains(&v))
        || !lp.is_int.iter().all(|&b| b)
        || lp.ux.iter().any(|&b| b != 1.)
        || lp.lx.iter().any(|&b| b != 0.)
    {
        return None;
    }
    let mut masks = vec![0u128; lp.num_vars];
    let mut required = 0u128;
    let mut choices = vec![vec![]; lp.num_cons];
    let costs: Vec<_> = lp.c.iter().map(|&v| (v * SCALE as f64) as i128).collect();
    let mut delta = costs.clone();
    let mut base = 0i128;
    // Each normalized row has RHS one. Packing prices must be
    // nonpositive. Clipping changes only strength, never validity.
    // With <=128 rows and <=2M entries all sums fit well within i128.
    for (i, options) in choices.iter_mut().enumerate() {
        if Instant::now() >= end
            || !lp.uc[i].is_finite()
            || lp.uc[i] <= 0.
            || lp.lc[i].is_nan()
            || lp.lc[i] > lp.uc[i]
        {
            return None;
        }
        let bit = 1u128 << i;
        let mut q = ((p.y[i] * lp.uc[i]).clamp(-1e12, 1e12) * SCALE as f64) as i128;
        if lp.lc[i] > 0. {
            required |= bit
        } else {
            q = q.min(0)
        }
        base += q;
        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
            let j = lp.col_idx[k];
            if lp.row_val[k] != lp.uc[i] || masks[j] & bit != 0 {
                return None;
            }
            masks[j] |= bit;
            delta[j] -= q;
            options.push(j);
        }
    }
    // min over free bits pays min(0,r). Choosing a column increases
    // this lower bound by exactly max(0,r). Overlaps are forbidden.
    for options in &mut choices {
        options.sort_unstable_by_key(|&j| (delta[j], j));
    }
    for v in &mut delta {
        base += (*v).min(0);
        *v = (*v).max(0)
    }
    let limit = (*remaining / 4).min(300_000);
    let mut search = Search {
        costs,
        delta,
        masks,
        choices,
        selected: vec![],
        best: vec![],
        objective: i128::MAX,
        remaining: limit,
        end,
    };
    // First get a cutoff from a small set of promising options.
    // Keep one singleton fallback per row. Only the last pass over
    // every column can establish completeness.
    let full = std::mem::take(&mut search.choices);
    for width in [32, 128, 256] {
        if full.iter().all(|row| row.len() <= width) || Instant::now() >= end {
            break;
        }
        let reserved = search.remaining.saturating_sub(limit / 16);
        search.remaining -= reserved;
        search.choices = full
            .iter()
            .map(|row| {
                let mut ids = row[..row.len().min(width)].to_vec();
                if let Some(&j) = row.iter().find(|&&j| search.masks[j].is_power_of_two())
                    && !ids.contains(&j)
                {
                    ids.push(j)
                }
                ids
            })
            .collect();
        search.visit(0, required, 0, base);
        search.remaining += reserved;
    }
    search.choices = full;
    let complete = search.visit(0, required, 0, base);
    *remaining -= limit - search.remaining;
    if search.objective == i128::MAX {
        return None;
    }
    let mut x = vec![0.; lp.num_vars];
    for j in search.best {
        x[j] = 1.
    }
    // Fractional costs were rounded down. Keep only the witness unless
    // the discrete objective can be compared exactly in original units.
    let exact = complete && lp.c.iter().all(|v| v.fract() == 0.);
    Some((x, exact.then_some((search.objective / SCALE) as f64)))
}

pub(super) fn propose(
    lp: &LinearProgram,
    deadline: Option<Instant>,
    remaining: &mut u64,
) -> Option<(super::construction::Proposal, bool)> {
    let now = Instant::now();
    let budget = deadline.map_or(Duration::from_secs(1), |d| {
        (d.saturating_duration_since(now) / 3).min(Duration::from_secs(1))
    });
    let prices = price(lp, now + budget / 2)?;
    let mut bound = prices.bound;
    let mut point = None;
    let mut closed = false;
    if let Some((x, proof)) = recover(lp, &prices, now + budget, remaining) {
        point = Some(x);
        if let Some(value) = proof {
            closed = true;
            bound = value;
        }
    }
    Some((
        super::construction::Proposal {
            bound,
            point,
            iters: prices.iters,
        },
        closed,
    ))
}

#[cfg(test)]
mod tests;
