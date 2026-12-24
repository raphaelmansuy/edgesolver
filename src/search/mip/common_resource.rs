//! Exact reduction for rows A_i x + B_i b_i - h_i y_i - sum(t) <= d_i.
//! x is a shared integer vector, b and y are private binary and integer
//! decisions, t are continuous purchases. Split on x = 0 versus sum(x) >= 1.
use super::{LinearProgram, MipResult, checked_optimum};
use crate::time::Instant;

struct Row {
    b: usize,
    y: usize,
    load: i64,
    step: i64,
    rhs: i64,
}

impl Row {
    // With b = 0 the row is free. With b = 1 buy just enough relief.
    fn choice(&self, total: i64, cost: &[i64], cap: &[i64]) -> (i64, i64) {
        let need = (self.load - self.rhs - total).max(0);
        let units = (need + self.step - 1) / self.step;
        let delta = cost[self.b] + units * cost[self.y];
        if units <= cap[self.y] && delta < 0 {
            (delta, units)
        } else {
            (0, 0)
        }
    }
}

pub(super) fn solve(lp: &LinearProgram, deadline: Option<Instant>) -> Option<MipResult> {
    let (n, m) = (lp.num_vars, lp.num_cons);
    // These limits also bound every sum/product below, including weighted
    // column sums (<= m * 10^8) and the absolute objective (<= n * 10^8).
    let small = |v: f64| v.fract() == 0. && v.abs() <= 10000.;
    if !(5..=4096).contains(&n)
        || !(2..=2048).contains(&m)
        || !lp.is_int.contains(&false)
        || !small(lp.c0)
        || lp.lx.iter().any(|&v| v != 0.)
        || !lp.c.iter().copied().all(small)
        || lp.lc.iter().any(|&v| v != f64::NEG_INFINITY)
        || lp.uc.iter().any(|&v| !small(v) || v < 0.)
    {
        return None;
    }
    let cost: Vec<_> = lp.c.iter().map(|&v| v as i64).collect();
    let mut upper = lp.ux.clone();
    let mut degree = vec![0; n];
    let mut main = vec![];
    for i in 0..m {
        let range = lp.row_ptr[i]..lp.row_ptr[i + 1];
        if range.len() == 1 {
            let k = range.start;
            if lp.row_val[k] != 1. {
                return None;
            }
            let j = lp.col_idx[k];
            upper[j] = upper[j].min(lp.uc[i]);
        } else {
            for k in range {
                degree[lp.col_idx[k]] += 1;
            }
            main.push(i);
        }
    }
    if main.len() < 2 || upper.iter().any(|&v| !small(v) || v < 0.) {
        return None;
    }
    let cap: Vec<_> = upper.iter().map(|&v| v as i64).collect();
    let mut supplies = vec![];
    let mut shared = vec![];
    for j in 0..n {
        if !lp.is_int[j] {
            if degree[j] != main.len() || cost[j] < 0 {
                return None;
            }
            supplies.push(j);
        } else if degree[j] != 1 {
            shared.push(j);
        }
    }
    let limit: i64 = supplies.iter().map(|&j| cap[j]).sum();
    if (limit + 1) * main.len() as i64 > 2_000_000 {
        return None;
    }
    let mut rows = vec![];
    let mut reduced = cost.clone();
    let mut bound = lp.c0 as i64;
    let mut seen = vec![None; n];
    for i in main {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        let range = lp.row_ptr[i]..lp.row_ptr[i + 1];
        let (mut take, mut relief) = (None, None);
        for k in range.clone() {
            let j = lp.col_idx[k];
            let a = lp.row_val[k];
            if !small(a) || seen[j].replace(i) == Some(i) {
                return None;
            }
            if !lp.is_int[j] {
                if a != -1. {
                    return None;
                }
            } else if degree[j] == 1 {
                if a > 0. && cap[j] == 1 && take.is_none() {
                    take = Some((j, a as i64));
                } else if a < 0. && cost[j] >= 0 && relief.is_none() {
                    relief = Some((j, -a as i64));
                } else {
                    return None;
                }
            }
        }
        let (b, load) = take?;
        let (y, step) = relief?;
        let rhs = lp.uc[i] as i64;
        rows.push(Row {
            b,
            y,
            load,
            step,
            rhs,
        });
        // Add price * (lhs - rhs) <= 0 to the objective. Rounding
        // the price down keeps the relief coefficient nonnegative.
        let price = cost[y] / step;
        bound -= price * rhs;
        for k in range {
            reduced[lp.col_idx[k]] += price * lp.row_val[k] as i64;
        }
        bound += reduced[b].min(0);
    }
    for &j in &supplies {
        bound += reduced[j].min(0) * cap[j];
    }
    if let Some(unit) = shared.iter().map(|&j| reduced[j]).min() {
        if unit < 0 {
            return None;
        }
        bound += unit;
    }

    // On x = 0, integral row residuals allow rounding the total down.
    // Fill cheapest supplies first, then optimize each private pair.
    supplies.sort_unstable_by_key(|&j| cost[j]);
    let mut marginal = supplies
        .iter()
        .flat_map(|&j| std::iter::repeat_n(cost[j], cap[j] as usize));
    let mut paid = lp.c0 as i64;
    let mut best = (i64::MAX, 0);
    for total in 0..=limit {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        let z = paid
            + rows
                .iter()
                .map(|r| r.choice(total, &cost, &cap).0)
                .sum::<i64>();
        best = best.min((z, total));
        paid += marginal.next().unwrap_or(0);
    }
    if !shared.is_empty() && best.0 > bound {
        return None;
    }
    let mut x = vec![0.; n];
    for row in rows {
        let (delta, units) = row.choice(best.1, &cost, &cap);
        x[row.b] = if delta < 0 { 1. } else { 0. };
        x[row.y] = units as f64;
    }
    let mut left = best.1;
    for j in supplies {
        x[j] = cap[j].min(left) as f64;
        left -= left.min(cap[j]);
    }
    checked_optimum(lp, x, best.0 as f64)
}
