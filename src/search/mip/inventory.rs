//! Integer carry-over models. Express rounding in *new* units and
//! *consumed* units, both nonnegative, so stock cannot pay twice.
use super::{LinearProgram, MipResult, Status, eval_primal, solve_sparse_dual_simplex};
use crate::time::Instant;
use std::collections::BTreeMap;

struct Item {
    x: usize,
    r: usize,
    prev: Option<usize>,
    cap: usize,
    weight: i64,
}
struct Period {
    items: Vec<Item>,
    slack: usize,
    minimum: i64,
    demand: i64,
}
pub(super) struct Inventory {
    chains: Vec<Vec<Period>>,
    scale: i64,
    caps: Vec<usize>,
}

fn exact(v: f64) -> Option<i64> {
    (v.abs() <= 10000. && v.fract() == 0.).then_some(v as i64)
}

impl Inventory {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        let n = lp.num_vars;
        if n > 8000
            || lp.num_cons > 10000
            || !lp.c.iter().any(|&v| v < 0.)
            || (0..n).any(|j| {
                !lp.is_int[j]
                    || lp.lx[j] != 0.
                    || exact(lp.ux[j]).is_none()
                    || lp.ux[j] < 0.
                    || exact(lp.c[j]).is_none()
            })
        {
            return None;
        }
        let mut arcs = vec![vec![]; n];
        let mut capacity = vec![None; n];
        let mut caps = vec![];
        let mut supply = BTreeMap::new();
        let mut companions = BTreeMap::new();
        let mut demand = vec![];
        for i in 0..lp.num_cons {
            let range = lp.row_ptr[i]..lp.row_ptr[i + 1];
            if range.len() > 128 {
                return None;
            }
            let terms = range
                .map(|k| Some((lp.col_idx[k], exact(lp.row_val[k])?)))
                .collect::<Option<Vec<_>>>()?;
            if lp.lc[i] == 0. && terms.len() == 2 {
                let (a, u) = terms[0];
                let (b, v) = terms[1];
                match (u, v) {
                    (1, -1) => arcs[a].push(b),
                    (-1, 1) => arcs[b].push(a),
                    _ => return None,
                }
            } else if terms.iter().all(|&(_, v)| v == 1) && lp.uc[i].is_finite() {
                for (j, _) in terms {
                    if lp.c[j] <= 0. || capacity[j].replace(i).is_some() {
                        return None;
                    }
                }
                caps.push(i);
            } else if lp.uc[i] == lp.lc[i] {
                let key = terms
                    .iter()
                    .copied()
                    .filter(|&(_, a)| a < 0)
                    .collect::<Vec<_>>();
                supply.insert(key, (exact(-lp.lc[i])?, terms));
            } else if lp.uc[i] <= 0. {
                demand.push((exact(-lp.uc[i])?, terms));
            } else {
                companions.insert(terms, exact(-lp.lc[i])?);
            }
        }
        // The three rows are -Wq <= -D, -Wq + s >= -D and
        // -WN + s = -L. Match exact coefficients including the slack.
        let mut seen = vec![false; n];
        let mut next = BTreeMap::new();
        let mut chains = vec![];
        let mut scale = i64::MAX;
        for (d, mut row) in demand {
            let key = row
                .iter()
                .copied()
                .filter(|&(_, a)| a < 0)
                .collect::<Vec<_>>();
            let (minimum, mut balance) = supply.remove(&key)?;
            let pos = balance.iter().position(|&(j, a)| a == 1 && lp.c[j] == 0.)?;
            let (slack, _) = balance.remove(pos);
            if minimum < 0
                || key.is_empty()
                || row.len() != 2 * key.len()
                || ![key.len(), row.len()].contains(&balance.len())
                || std::mem::replace(&mut seen[slack], true)
            {
                return None;
            }
            row.push((slack, 1));
            row.sort_unstable();
            if companions.remove(&row) != Some(d) {
                return None;
            }
            let mut items = vec![];
            for (x, a) in key {
                let weight = -a;
                let find = |terms: &[(usize, i64)]| {
                    arcs[x]
                        .iter()
                        .copied()
                        .find(|&j| terms.contains(&(j, weight)))
                };
                let r = find(&row)?;
                let prev = find(&balance);
                if lp.c[x] <= 0.
                    || lp.c[r] > 0.
                    || seen[x]
                    || seen[r]
                    || r == x
                    || arcs[x].len() > 2
                    || (prev.is_some() != (balance.len() == row.len() - 1))
                    || prev == Some(r)
                {
                    return None;
                }
                seen[x] = true;
                seen[r] = true;
                if weight > 1 {
                    scale = scale.min(weight);
                }
                items.push(Item {
                    x,
                    r,
                    prev,
                    cap: capacity[x]?,
                    weight,
                });
            }
            // Product order is immaterial. Check that all incoming stock
            // comes from distinct previous columns with the right weights.
            let mut incoming = items
                .iter()
                .filter_map(|a| Some((a.prev?, a.weight)))
                .collect::<Vec<_>>();
            incoming.sort_unstable();
            if incoming
                != balance
                    .into_iter()
                    .filter(|&(_, a)| a > 0)
                    .collect::<Vec<_>>()
            {
                return None;
            }
            items.sort_by(|a, b| {
                (lp.c[a.x] as i64 * b.weight, a.weight, a.x).cmp(&(
                    lp.c[b.x] as i64 * a.weight,
                    b.weight,
                    b.x,
                ))
            });
            let p = Period {
                items,
                slack,
                minimum,
                demand: d,
            };
            if incoming.is_empty() {
                chains.push(vec![p]);
            } else if next.insert(incoming, p).is_some() {
                return None;
            }
        }
        if seen.contains(&false) || scale == i64::MAX || chains.is_empty() {
            return None;
        }
        for chain in &mut chains {
            loop {
                let last = &chain.last()?.items;
                let mut key = last.iter().map(|a| (a.r, a.weight)).collect::<Vec<_>>();
                key.sort_unstable();
                let Some(mut p) = next.remove(&key) else {
                    break;
                };
                p.items
                    .sort_by_key(|a| last.iter().position(|b| Some(b.r) == a.prev));
                if p.items
                    .iter()
                    .zip(last)
                    .any(|(a, b)| a.prev != Some(b.r) || a.weight != b.weight)
                {
                    return None;
                }
                chain.push(p);
            }
        }
        next.is_empty().then_some(Self {
            chains,
            scale,
            caps,
        })
    }
}

// For sum a*z >= b, z nonnegative integral, write a=h*k+t,
// b=h*l+e (Euclidean division). If sum k*z falls short of l+1 by
// m>0, sum t*z >= (m-1)h+e, so sum min(t,e)*z >= m*e.
fn rounded(a: i64, h: i64, e: i64) -> i64 {
    a.div_euclid(h) * e + a.rem_euclid(h).min(e)
}
impl Inventory {
    fn relaxation(&self, lp: &LinearProgram) -> LinearProgram {
        // Reuse column x for q=x-r. Drop the slack box and upper
        // bounds on q+r. Every original solution still maps into the LP.
        let n = lp.num_vars;
        let mut c = lp.c.clone();
        let mut rhs = vec![];
        let mut coo = vec![];
        let mut add = |b: f64, terms: Vec<(usize, i64)>| {
            coo.extend(terms.into_iter().map(|(j, a)| (rhs.len(), j, a as f64)));
            rhs.push(b);
        };
        let mut stock = vec![0; n];
        let h = self.scale;
        for p in self.chains.iter().flatten() {
            for a in &p.items {
                c[a.r] += c[a.x];
                stock[a.x] = a.r;
                if let Some(prev) = a.prev {
                    add(0., vec![(a.x, 1), (a.r, 1), (prev, -1)]);
                }
            }
            // Wq >= D and W(N-q) >= L-D. A zero remainder needs
            // no strengthening. Combine coefficients only AFTER MIR.
            for (b, net) in [(p.demand, false), (p.minimum - p.demand, true)] {
                for e in [h, b.rem_euclid(h)] {
                    if e == 0 {
                        continue;
                    }
                    let mut terms = vec![];
                    for a in &p.items {
                        let w = rounded(a.weight, h, e);
                        if net {
                            terms.push((a.r, w));
                            if let Some(prev) = a.prev {
                                terms.push((prev, -w));
                            }
                            terms.push((a.x, w + rounded(-a.weight, h, e)));
                        } else {
                            terms.push((a.x, w));
                        }
                    }
                    let bound = if e == h { b } else { (b.div_euclid(h) + 1) * e };
                    add(bound as f64, terms);
                }
            }
        }
        for &i in &self.caps {
            add(
                -lp.uc[i],
                (lp.row_ptr[i]..lp.row_ptr[i + 1])
                    .flat_map(|k| {
                        let x = lp.col_idx[k];
                        [(x, -1), (stock[x], -1)]
                    })
                    .collect(),
            );
        }
        let m = rhs.len();
        LinearProgram::from_triplets(
            n,
            m,
            lp.c0,
            c,
            vec![0.; n],
            lp.ux.clone(),
            rhs,
            vec![f64::INFINITY; m],
            vec![false; n],
            vec![],
            coo,
        )
    }

    pub(super) fn improve(&self, lp: &LinearProgram, result: &mut MipResult, end: Option<Instant>) {
        if !matches!(result.status, Status::Unknown | Status::Feasible) {
            return;
        }
        let master = self.relaxation(lp);
        if let Some(sr) = solve_sparse_dual_simplex(&master, None, None, None, 10000, false, end) {
            result.lp_iters += sr.sol.iterations as u64;
            let mut fine = vec![0; lp.num_vars];
            for p in self.chains.iter().flatten() {
                fine[p.slack] = p
                    .items
                    .iter()
                    .filter(|a| a.weight == 1)
                    .map(|a| sr.sol.x[a.r])
                    .sum::<f64>()
                    .round()
                    .clamp(0., 10000.) as i64;
            }
            self.polish(lp, result, fine, end);
            result.retain_bound(sr.sol.safe_dual_bound);
            if std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
                eprintln!(
                    "inventory {:?} bound={} iters={}",
                    sr.sol.status, sr.sol.safe_dual_bound, sr.sol.iterations
                );
            }
        }
    }
}

// Start the latest available units first when matching consumption.
// This frees cheap capacity for reuse on the next date.
struct Span {
    chain: usize,
    start: usize,
    stop: usize,
    held: bool,
    count: i64,
    unit: i64,
}

impl Inventory {
    fn polish(
        &self,
        lp: &LinearProgram,
        result: &mut MipResult,
        mut fine: Vec<i64>,
        end: Option<Instant>,
    ) {
        let mut fuel = 2400;
        let mut offer = |f: &[i64]| {
            if let Some((obj, x)) = self.construct(lp, f, end)
                && obj < result.primal_obj
            {
                result.status = Status::Feasible;
                result.primal_obj = obj;
                result.violation = 0.;
                result.x = x;
                return true;
            }
            false
        };
        offer(&fine);
        if offer(&vec![0; lp.num_vars]) {
            fine.fill(0);
        }
        // A constant shift on a contiguous interval changes only the
        // two endpoint balances. Move to the next whole bulk unit.
        for _ in 0..2 {
            for chain in &self.chains {
                for (t, p) in chain.iter().enumerate() {
                    let prev = if t == 0 { 0 } else { fine[chain[t - 1].slack] };
                    let e = (p.minimum - p.demand + prev - fine[p.slack]).rem_euclid(self.scale);
                    for delta in [if e == 0 { self.scale } else { e }, e - self.scale] {
                        let mut trial = fine.clone();
                        for q in &chain[t..] {
                            if fuel == 0 || end.is_some_and(|d| Instant::now() >= d) {
                                return;
                            }
                            trial[q.slack] += delta;
                            if trial[q.slack] < 0 {
                                break;
                            }
                            fuel -= 1;
                            if offer(&trial) {
                                fine.copy_from_slice(&trial);
                            }
                        }
                    }
                }
            }
        }
    }

    fn construct(
        &self,
        lp: &LinearProgram,
        fine: &[i64],
        end: Option<Instant>,
    ) -> Option<(f64, Vec<f64>)> {
        let h = self.scale;
        let ceil = |n: i64| -(-n).div_euclid(h);
        let mut spans = vec![];
        for (i, chain) in self.chains.iter().enumerate() {
            for unit in [1, h] {
                let mut available = vec![];
                let (mut bulk, mut small) = (0, 0);
                for (t, p) in chain.iter().enumerate() {
                    let f = fine[p.slack];
                    let stock = (bulk + ceil(p.minimum - p.demand + small - f)).max(0);
                    let used = ceil(p.demand - (small - f).max(0)).max(bulk - stock).max(0);
                    let (buy, mut take) = if unit == h {
                        (used + stock - bulk, used)
                    } else {
                        let q = (p.demand - h * used).max(small - f).max(0);
                        (q + f - small, q)
                    };
                    (bulk, small) = (stock, f);
                    if buy > 0 {
                        available.push((t, buy));
                    }
                    while take > 0 {
                        let (start, n) = available.pop()?;
                        let count = take.min(n);
                        spans.push(Span {
                            chain: i,
                            start,
                            stop: t,
                            held: false,
                            count,
                            unit,
                        });
                        take -= count;
                        if n > count {
                            available.push((start, n - count));
                        }
                    }
                }
                for (start, count) in available {
                    spans.push(Span {
                        chain: i,
                        start,
                        stop: chain.len() - 1,
                        held: true,
                        count,
                        unit,
                    });
                }
            }
        }
        spans.sort_by_key(|s| s.stop - s.start);
        let mut remaining = lp.uc.clone();
        let mut x = vec![0.; lp.num_vars];
        for s in spans {
            if end.is_some_and(|d| Instant::now() >= d) {
                return None;
            }
            let periods = &self.chains[s.chain][s.start..=s.stop];
            let mut need = s.count;
            for (j, a) in periods[0].items.iter().enumerate() {
                if (s.unit == 1) != (a.weight == 1) || a.weight % s.unit != 0 {
                    continue;
                }
                let size = a.weight / s.unit;
                let mut k = need / size;
                for p in periods {
                    k = k.min(remaining[p.items[j].cap] as i64);
                }
                if k <= 0 {
                    continue;
                }
                for (t, p) in periods.iter().enumerate() {
                    let item = &p.items[j];
                    remaining[item.cap] -= k as f64;
                    x[item.x] += k as f64;
                    if s.held || t + 1 < periods.len() {
                        x[item.r] += k as f64;
                    }
                }
                need -= k * size;
                if need == 0 {
                    break;
                }
            }
            if need != 0 {
                return None;
            }
        }
        for p in self.chains.iter().flatten() {
            x[p.slack] = p
                .items
                .iter()
                .map(|a| a.weight as f64 * (x[a.x] - a.prev.map_or(0., |j| x[j])))
                .sum::<f64>()
                - p.minimum as f64;
        }
        let (violation, obj) = eval_primal(lp, &x);
        (violation == 0. && obj.is_finite()).then_some((obj, x))
    }
}

#[cfg(test)]
mod tests {
    use super::rounded;
    #[test]
    fn signed_rounding_preserves_feasible_integer_sums() {
        for h in 2i64..=12 {
            for b in -15i64..=15 {
                let e = b.rem_euclid(h);
                if e == 0 {
                    continue;
                }
                for a in 1..=16 {
                    for u in 0..=8 {
                        for v in 0..=8 {
                            if a * (u - v) >= b {
                                assert!(
                                    rounded(a, h, e) * u + rounded(-a, h, e) * v
                                        >= (b.div_euclid(h) + 1) * e
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}
