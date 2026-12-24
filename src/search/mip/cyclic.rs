//! Cyclic replenishment with private order fees and shared opening fees.
//! Fix the small set of openings. Dropping side constraints separates
//! inventory cycles. A matching original plan certifies the relaxation.
use super::{LinearProgram, MipResult, Status, eval_primal};
use crate::time::Instant;

// Quantities are half units. Round prices down on a binary grid, including
// when the model uses decimal charges. The size limits below keep costs
// below 2^90, including the sum across all cycles.
const Q: f64 = (1u64 << 44) as f64;
const INF: i128 = 1 << 110;
fn units(v: f64) -> Option<i64> {
    ((0.0..=10000.).contains(&v) && (v * 2.).fract() == 0.).then_some((v * 2.) as i64)
}

struct Period {
    buy: usize,
    stock: usize,
    setup: usize,
    group: usize,
    demand: i64,
    cap: i64,
    price: i128,
    fee: i128,
}

struct Cycle {
    steps: Vec<Period>,
    levels: Vec<Vec<i64>>,
    gates: usize,
}
impl Cycle {
    fn new(mut steps: Vec<Period>, work: &mut usize) -> Option<Self> {
        let n = steps.len();
        let gates = steps.iter().fold(0, |a, p| a | p.group);
        if gates.count_ones() > 9 || n > 128 {
            return None;
        }
        // At a vertex with setups fixed, each chain of zero orders is
        // anchored at a lower or upper stock bound. Otherwise translate
        // the entire chain in either direction. Include both directions
        // around the cycle, since demand need not be constant.
        let mut levels = vec![];
        for t in 0..n {
            let last = &steps[(t + n - 1) % n];
            let upper = last.cap - last.demand;
            if upper < 0 {
                return None;
            }
            let mut v = vec![0];
            let (mut ahead, mut behind) = (0, 0);
            for k in 0..n {
                ahead += steps[(t + k) % n].demand;
                let prev = &steps[(t + n - 1 - k) % n];
                behind += prev.demand;
                if ahead <= upper {
                    v.push(ahead);
                }
                let bound = prev.cap - behind;
                if (0..=upper).contains(&bound) {
                    v.push(bound);
                }
            }
            v.sort_unstable();
            v.dedup();
            levels.push(v);
        }
        let start = (0..n).min_by_key(|&i| levels[i].len())?;
        levels.rotate_left(start);
        steps.rotate_left(start);
        let effort = levels.iter().map(Vec::len).sum::<usize>()
            * levels[0].len()
            * (1 << gates.count_ones());
        *work = work.checked_sub(effort)?;
        Some(Self {
            steps,
            levels,
            gates,
        })
    }

    // With entering stock s and exiting stock v, buy v+d-s. A prefix
    // minimum of cost(s)-price*s handles every positive order at once.
    fn solve(&self, mask: usize, mut plan: Option<&mut [f64]>) -> i128 {
        let mut best = INF;
        let n = self.steps.len();
        let width = self.levels.iter().map(Vec::len).max().unwrap();
        let mut current = vec![INF; width];
        let mut next = current.clone();
        let mut back = vec![0; n * width];
        for first in 0..self.levels[0].len() {
            current.fill(INF);
            current[first] = 0;
            for (t, p) in self.steps.iter().enumerate() {
                let from = &self.levels[t];
                let to = &self.levels[(t + 1) % n];
                let (mut i, mut prefix) = (0, (INF, 0));
                for (k, &v) in to.iter().enumerate() {
                    let w = v + p.demand;
                    while i < from.len() && from[i] < w {
                        if current[i] < INF {
                            prefix = prefix.min((current[i] - p.price * from[i] as i128, i));
                        }
                        i += 1;
                    }
                    let mut pick = (INF, 0);
                    if i < from.len() && from[i] == w {
                        pick = (current[i], i);
                    }
                    if mask & p.group != 0 && prefix.0 < INF {
                        pick = pick.min((prefix.0 + p.price * w as i128 + p.fee, prefix.1));
                    }
                    next[k] = pick.0;
                    back[t * width + k] = pick.1;
                }
                std::mem::swap(&mut next, &mut current);
            }
            if current[first] >= best {
                continue;
            }
            best = current[first];
            if let Some(x) = plan.as_deref_mut() {
                let mut k = first;
                for (t, p) in self.steps.iter().enumerate().rev() {
                    let v = self.levels[(t + 1) % n][k];
                    k = back[t * width + k];
                    let s = self.levels[t][k];
                    let q = v + p.demand - s;
                    x[p.stock] = s as f64 / 2.;
                    x[p.buy] = q as f64 / 2.;
                    x[p.setup] = if q > 0 { 1. } else { 0. };
                }
            }
        }
        best
    }
}

pub(super) fn solve(lp: &LinearProgram, end: Option<Instant>) -> Option<MipResult> {
    let n = lp.num_vars;
    if !(5..=4096).contains(&n)
        || lp.num_cons > 5000
        || lp.c0 != 0.
        || !lp.lx.contains(&f64::NEG_INFINITY)
    {
        return None;
    }
    let row = |i: usize| lp.row_ptr[i]..lp.row_ptr[i + 1];
    let col = |j: usize| lp.col_ptr[j]..lp.col_ptr[j + 1];
    let binary = |j: usize| lp.is_int[j] && lp.lx[j] == 0. && lp.ux[j] == 1.;
    // Substitute cost equalities z = sum c_j x_j with a private z.
    let mut costs = vec![0i128; n];
    let mut totals = vec![];
    for j in 0..n {
        if lp.c[j] == 0. {
            if lp.lx[j] != 0. {
                return None;
            }
            continue;
        }
        if lp.c[j] != 1.
            || lp.lx[j] != f64::NEG_INFINITY
            || col(j).len() != 1
            || lp.col_val[lp.col_ptr[j]] != 1.
        {
            return None;
        }
        let i = lp.row_idx[lp.col_ptr[j]];
        if lp.lc[i] != 0. || lp.uc[i] != 0. {
            return None;
        }
        for k in row(i) {
            let a = lp.col_idx[k];
            if a == j {
                continue;
            }
            let price = -lp.row_val[k];
            if !(0.0..=10000.).contains(&price) || lp.c[a] != 0. {
                return None;
            }
            costs[a] += (price * Q).floor() as i128;
        }
        totals.push((j, i));
    }
    let mut setup = vec![None; n];
    let mut group = vec![None; n];
    let mut gates = vec![];
    for i in 0..lp.num_cons {
        if lp.uc[i] != 0. {
            continue;
        }
        let mut switches = row(i).filter(|&k| binary(lp.col_idx[k]) && lp.row_val[k] < 0.);
        let Some(k) = switches.next() else {
            continue;
        };
        if switches.next().is_some() || row(i).any(|p| p != k && lp.row_val[p] <= 0.) {
            continue;
        }
        let j = lp.col_idx[k];
        if row(i).len() == 2
            && col(j)
                .filter(|&k| {
                    lp.col_val[k] < 0. && lp.uc[lp.row_idx[k]] == 0. && lp.lc[lp.row_idx[k]] < 0.
                })
                .count()
                == 1
        {
            let b = lp.col_idx[row(i).find(|&p| p != k)?];
            if setup[b].replace(j).is_some() {
                return None;
            }
        } else {
            let id = if let Some(v) = gates.iter().position(|&g| g == j) {
                v
            } else {
                if gates.len() >= 16 {
                    return None;
                }
                gates.push(j);
                gates.len() - 1
            };
            for p in row(i).filter(|&p| p != k) {
                if group[lp.col_idx[p]].replace(1usize << id).is_some() {
                    return None;
                }
            }
        }
    }
    if gates.is_empty() {
        return None;
    }
    let mut used = vec![false; n];
    let mut links = std::collections::BTreeMap::new();
    for i in 0..lp.num_cons {
        if lp.lc[i] != lp.uc[i] || lp.uc[i] >= 0. || row(i).len() != 3 {
            continue;
        }
        let demand = units(-lp.uc[i])?;
        let (mut buy, mut stock, mut next) = (None, None, None);
        for k in row(i) {
            let j = lp.col_idx[k];
            match lp.row_val[k] {
                1. => next = Some(j),
                -1. if group[j].is_some() => buy = Some(j),
                -1. => stock = Some(j),
                _ => return None,
            }
        }
        let (buy, stock, next) = (buy?, stock?, next?);
        let setup = setup[buy]?;
        if costs[stock] != 0 || gates.contains(&setup) || binary(stock) || binary(buy) {
            return None;
        }
        for j in [buy, stock, setup] {
            if std::mem::replace(&mut used[j], true) || lp.lx[j] != 0. {
                return None;
            }
        }
        let cap = col(buy).find_map(|k| {
            let r = lp.row_idx[k];
            (row(r).len() == 2
                && lp.col_val[k] == 1.
                && row(r).any(|p| lp.col_idx[p] == stock && lp.row_val[p] == 1.))
            .then(|| units(lp.uc[r]))
            .flatten()
        })?;
        links.insert(
            stock,
            (
                next,
                Period {
                    buy,
                    stock,
                    setup,
                    group: group[buy]?,
                    demand,
                    cap,
                    price: costs[buy],
                    fee: 2 * costs[setup],
                },
            ),
        );
    }
    if links.is_empty() {
        return None;
    }
    let mut work = 30_000_000;
    let mut cycles = vec![];
    while let Some((&first, _)) = links.first_key_value() {
        let mut steps = vec![];
        let mut t = first;
        loop {
            let (next, p) = links.remove(&t)?;
            steps.push(p);
            t = next;
            if t == first {
                break;
            }
        }
        cycles.push(Cycle::new(steps, &mut work)?);
    }
    let count = 1 << gates.len();
    if cycles.len() * count > 3_000_000 {
        return None;
    }
    let mut values = vec![0i128; count];
    for (id, &g) in gates.iter().enumerate() {
        for (mask, z) in values.iter_mut().enumerate() {
            if mask >> id & 1 != 0 {
                *z += 2 * costs[g];
            }
        }
    }
    let mut table = vec![INF; count];
    for cycle in &cycles {
        let mut mask = cycle.gates;
        loop {
            if end.is_some_and(|d| Instant::now() >= d) {
                return None;
            }
            table[mask] = cycle.solve(mask, None);
            if mask == 0 {
                break;
            }
            mask = (mask - 1) & cycle.gates;
        }
        for (m, z) in values.iter_mut().enumerate() {
            *z = (*z + table[m & cycle.gates]).min(INF);
        }
    }
    let (mask, &value) = values.iter().enumerate().min_by_key(|&(_, v)| v)?;
    if value >= INF {
        return None;
    }
    let mut x = vec![0.; n];
    for (id, &g) in gates.iter().enumerate() {
        x[g] = ((mask >> id) & 1) as f64;
    }
    for cycle in cycles {
        cycle.solve(mask, Some(&mut x));
    }
    for (j, i) in totals {
        x[j] = row(i)
            .filter(|&k| lp.col_idx[k] != j)
            .map(|k| -lp.row_val[k] * x[lp.col_idx[k]])
            .sum();
    }
    let lower = (value as f64 / (2. * Q)).next_down();
    let (violation, primal_obj) = eval_primal(lp, &x);
    if violation > 1e-7 || (primal_obj - lower).abs() > 1e-6 {
        return None;
    }
    Some(MipResult {
        status: Status::Optimal,
        dual_bound: lower.min(primal_obj),
        x,
        violation,
        primal_obj,
        nodes: 0,
        lp_iters: 0,
        fj_moves: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyclic_vertices_match_every_integer_stock_vector() {
        for seed in 0..24 {
            let steps = (0..4)
                .map(|t| Period {
                    buy: t,
                    stock: t + 4,
                    setup: t + 8,
                    group: 1 << (t % 2),
                    demand: 1 + ((seed + t * t) % 4) as i64,
                    cap: 6 + ((seed + t) % 3) as i64,
                    price: 1 + ((seed * 3 + t * 5) % 11) as i128,
                    fee: 7,
                })
                .collect();
            let cycle = Cycle::new(steps, &mut 100000).unwrap();
            for mask in 0..4 {
                let mut best = INF;
                'stocks: for code in 0..4096 {
                    let mut cost = 0;
                    for (t, p) in cycle.steps.iter().enumerate() {
                        let s = (code >> (3 * t)) & 7;
                        let v = (code >> (3 * ((t + 1) % 4))) & 7;
                        let q = v + p.demand - s;
                        if q < 0 || s + q > p.cap || (q > 0 && mask & p.group == 0) {
                            continue 'stocks;
                        }
                        if q > 0 {
                            cost += p.fee + p.price * q as i128;
                        }
                    }
                    best = best.min(cost);
                }
                assert_eq!(cycle.solve(mask, None), best);
            }
        }
    }
}
