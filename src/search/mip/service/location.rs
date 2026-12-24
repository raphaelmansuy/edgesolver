//! A fixed number of open sites, unit client assignments and an optional
//! common upper envelope of service distances. Never assume site order.
use super::{SCALE, binary, entries, expired};
use crate::search::mip::{LinearProgram, construction::Proposal, eval_primal};
use crate::time::{Duration, Instant};

#[derive(Clone, Copy)]
struct Arc {
    col: usize,
    cost: f64,
    radius: f64,
}

struct Location {
    sites: Vec<usize>,
    count: usize,
    center: Option<usize>,
    clients: Vec<Vec<Arc>>,
}
impl Location {
    fn detect(p: &LinearProgram, end: Instant) -> Option<Self> {
        if p.num_cons == 0
            || p.num_vars > 500_000
            || p.num_cons > 1_000_000
            || p.c0 != 0.
            || p.lx.iter().any(|&v| v != 0.)
            || p.c.iter().any(|&v| !(0.0..=1e6).contains(&v))
        {
            return None;
        }
        let mut cont = (0..p.num_vars).filter(|&j| !p.is_int[j]);
        let center = cont.next();
        if cont.next().is_some() {
            return None;
        }
        let card = (0..p.num_cons).find(|&i| {
            let r = entries(p, i);
            p.lc[i] == p.uc[i]
                && (2.0..=64.).contains(&p.lc[i])
                && p.lc[i].fract() == 0.
                && p.lc[i] < r.len() as f64
                && r.len() <= 1024
                && r.into_iter().all(|k| {
                    p.row_val[k] == 1. && binary(p, p.col_idx[k]) && p.c[p.col_idx[k]] == 0.
                })
        })?;
        let sites = p.col_idx[entries(p, card)].to_vec();
        let count = p.lc[card] as usize;
        let mut index = vec![usize::MAX; p.num_vars];
        let mut seen = vec![false; p.num_vars];
        for (s, &j) in sites.iter().enumerate() {
            if seen[j] {
                return None;
            }
            index[j] = s;
            seen[j] = true;
        }
        let mut clients = vec![];
        for i in 0..p.num_cons {
            if i.is_multiple_of(512) && expired(end) {
                return None;
            }
            let r = entries(p, i);
            if p.lc[i] != 1. || p.uc[i] != 1. || r.len() != sites.len() {
                continue;
            }
            let mut row = vec![None; sites.len()];
            for k in r {
                let j = p.col_idx[k];
                if seen[j] || !binary(p, j) || p.row_val[k] != 1. {
                    return None;
                }
                seen[j] = true;
                let mut radius = 0f64;
                let mut site = None;
                for t in p.col_ptr[j]..p.col_ptr[j + 1] {
                    let h = p.row_idx[t];
                    let a = p.col_val[t];
                    if h == i || a <= 0. || p.uc[h] != 0. || entries(p, h).len() != 2 {
                        continue;
                    }
                    let b = p.row_ptr[h];
                    let q = b + usize::from(p.col_idx[b] == j);
                    let col = p.col_idx[q];
                    if p.row_val[q] != -1. {
                        continue;
                    }
                    if Some(col) == center {
                        radius = radius.max(a);
                    } else if index[col] != usize::MAX && a == 1. {
                        site = Some(index[col]);
                    }
                }
                if row[site?]
                    .replace(Arc {
                        col: j,
                        cost: p.c[j],
                        radius,
                    })
                    .is_some()
                {
                    return None;
                }
            }
            clients.push(row.into_iter().collect::<Option<Vec<_>>>()?);
        }
        (!clients.is_empty()).then_some(Self {
            sites,
            count,
            center,
            clients,
        })
    }

    // Each assignment pays c_ij >= a_i - max(a_i-c_ij,0).
    // At most k sites can collect the resulting discounts. Round costs
    // down on the dyadic grid and charge every possible discount once.
    fn lower(&self, end: Instant) -> f64 {
        let n = self.sites.len();
        let mut discounts = vec![0_i64; n];
        let costs: Vec<Vec<_>> = self
            .clients
            .iter()
            .map(|row| {
                row.iter()
                    .map(|arc| (arc.cost * SCALE as f64) as i64)
                    .collect()
            })
            .collect();
        let mut prices: Vec<_> = costs
            .iter()
            .map(|row| {
                let mut copy = row.clone();
                *copy.select_nth_unstable((n / self.count).min(n - 1)).1
            })
            .collect();
        let mut best = 0;
        let mut ids: Vec<_> = (0..n).collect();
        for pass in 0..64 {
            if expired(end) {
                break;
            }
            discounts.fill(0);
            for (&a, row) in prices.iter().zip(&costs) {
                for (sum, &c) in discounts.iter_mut().zip(row) {
                    *sum += (a - c).max(0);
                }
            }
            ids.sort_unstable_by_key(|&s| (std::cmp::Reverse(discounts[s]), s));
            let open = &ids[..self.count];
            let z = prices.iter().sum::<i64>() - open.iter().map(|&s| discounts[s]).sum::<i64>();
            best = best.max(z);
            // A subgradient is one minus the number of discounted open sites.
            for (a, row) in prices.iter_mut().zip(&costs) {
                let hits = open.iter().filter(|&&s| row[s] < *a).count() as i64;
                let step = (*a / (4 + pass / 4)).max(1);
                *a = (*a + step * (1 - hits)).clamp(0, 1_000_000 * SCALE);
            }
        }
        best as f64 / SCALE as f64
    }

    fn assign(&self, p: &LinearProgram, end: Instant) -> Option<Vec<f64>> {
        let mut open: Vec<usize> = vec![];
        let cost = self.center.map_or(0., |j| p.c[j]);
        let mut objective = f64::INFINITY;
        let mut best = None;
        for _ in 0..self.count + 16 {
            let mut choice = None;
            let mut score = if open.len() < self.count {
                f64::INFINITY
            } else {
                objective
            };
            for drop in 0..if open.len() < self.count {
                1
            } else {
                self.count
            } {
                let mut totals = vec![0.; self.sites.len()];
                let mut limits = vec![0f64; self.sites.len()];
                for (i, row) in self.clients.iter().enumerate() {
                    if i.is_multiple_of(64) && expired(end) {
                        return best;
                    }
                    let mut old = Arc {
                        col: 0,
                        cost: f64::INFINITY,
                        radius: 0.,
                    };
                    for (k, &s) in open.iter().enumerate() {
                        if (open.len() < self.count || k != drop) && row[s].cost < old.cost {
                            old = row[s];
                        }
                    }
                    for (s, &arc) in row.iter().enumerate() {
                        let a = if arc.cost < old.cost { arc } else { old };
                        totals[s] += a.cost;
                        limits[s] = limits[s].max(a.radius);
                    }
                }
                for (s, &total) in totals.iter().enumerate() {
                    let value = total + cost * limits[s];
                    if value < score - 1e-9 && !open.contains(&s) {
                        choice = Some((drop, s));
                        score = value;
                    }
                }
            }
            let Some((drop, s)) = choice else {
                break;
            };
            if open.len() < self.count {
                open.push(s);
            } else {
                open[drop] = s;
            }
            if open.len() != self.count {
                continue;
            }
            let mut x = vec![0f64; p.num_vars];
            for &s in &open {
                x[self.sites[s]] = 1.;
            }
            for row in &self.clients {
                let a = open
                    .iter()
                    .map(|&s| row[s])
                    .min_by(|a, b| a.cost.total_cmp(&b.cost))?;
                x[a.col] = 1.;
                if let Some(j) = self.center {
                    x[j] = x[j].max(a.radius);
                }
            }
            let (v, z) = eval_primal(p, &x);
            if v <= 1e-7 && z < objective {
                objective = z;
                best = Some(x);
            } else {
                break;
            }
        }
        best
    }
}

pub(in crate::search::mip) fn propose(
    p: &LinearProgram,
    deadline: Option<Instant>,
) -> Option<Proposal> {
    let now = Instant::now();
    let cap = Duration::from_millis(120);
    let end = now + deadline.map_or(cap, |d| (d.saturating_duration_since(now) / 10).min(cap));
    let location = Location::detect(p, end)?;
    let point = location.assign(p, end);
    let bound = location.lower(end);
    Some(Proposal {
        point,
        bound,
        iters: 0,
    })
}
