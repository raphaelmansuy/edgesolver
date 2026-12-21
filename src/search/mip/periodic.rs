//! Eliminate clocks and integer wraps from periodic difference constraints.
//! A path's signed duration and the direct arc's duration are congruent
//! modulo the period. A forbidden residue forces payable deviations.
use super::{LinearProgram, LpStatus, solve_dual_simplex};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::Instant,
};

#[derive(Clone, Copy)]
struct Arc {
    wrap: usize,
    from: usize,
    to: usize,
    lo: i64,
    width: i64,
    price: i64,
}

struct Paths {
    arcs: Vec<Arc>,
    adj: Vec<Vec<(usize, usize, i64)>>,
    period: i64,
    rows: BTreeSet<(Vec<(usize, i64)>, i64)>,
    seen: Vec<bool>,
    path: Vec<(usize, i64)>,
    work: usize,
    end: Option<Instant>,
}

impl Paths {
    fn cut(&mut self, target: usize, base: i64) {
        let arc = self.arcs[target];
        let r = (base - arc.lo).rem_euclid(self.period);
        let width = if arc.price > 0 { 0 } else { arc.width };
        if r <= width {
            return;
        }
        let up = self.period - r;
        let down = r - width;
        let (mut pos, mut neg) = (0, 0);
        for &(j, s) in &self.path {
            if s > 0 {
                pos += self.arcs[j].width;
            } else {
                neg += self.arcs[j].width;
            }
        }
        // A - B >= up or B - A >= down, where A and B are sums
        // of nonnegative deviations. If neither side is excluded,
        // the disjunction implies A/up + B/down >= 1.
        let rhs = if neg < down {
            up
        } else if pos < up {
            down
        } else {
            up * down
        };
        let mut terms: Vec<_> = self
            .path
            .iter()
            .filter(|&&(j, _)| self.arcs[j].width > 0)
            .map(|&(j, s)| {
                let a = if neg < down {
                    s
                } else if pos < up {
                    -s
                } else if s > 0 {
                    down
                } else {
                    up
                };
                (j, a)
            })
            .collect();
        terms.sort_unstable();
        if !terms.is_empty() {
            self.rows.insert((terms, rhs));
        }
    }

    fn walk(&mut self, target: usize, a: usize, base: i64) {
        if self.work == 0 || self.rows.len() >= 550 {
            return;
        }
        self.work -= 1;
        if self.work.is_multiple_of(2048) && self.end.is_some_and(|d| Instant::now() >= d) {
            self.work = 0;
            return;
        }
        let arc = self.arcs[target];
        if a == arc.to {
            // When the closing arc is priced, keep its deviation too.
            if arc.price > 0 {
                self.path.push((target, -1));
                self.cut(target, base);
                self.path.pop();
            } else {
                self.cut(target, base);
            }
            return;
        }
        if self.path.len() == 13 {
            return;
        }
        self.seen[a] = true;
        for k in 0..self.adj[a].len() {
            let (b, j, s) = self.adj[a][k];
            if self.seen[b] || j == target || (arc.price > 0 && j < target) {
                continue;
            }
            self.path.push((j, s));
            self.walk(target, b, base + s * self.arcs[j].lo);
            self.path.pop();
        }
        self.seen[a] = false;
    }
}

pub(super) struct Clocks {
    period: i64,
    arcs: Vec<Arc>,
}
impl Clocks {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        let n = lp.num_vars;
        if n > 2400
            || lp.num_cons > 3000
            || lp.row_ptr.windows(2).any(|p| p[1] - p[0] != 3)
            || !lp
                .c
                .iter()
                .chain([&lp.c0])
                .all(|v| v.abs() <= 10000. && v.fract() == 0.)
        {
            return None;
        }
        let mut period = None;
        let mut ranges = BTreeMap::new();
        for i in 0..lp.num_cons {
            let (mut u, mut v, mut wrap) = (None, None, None);
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                let j = lp.col_idx[k];
                match lp.row_val[k] {
                    -1. if !lp.is_int[j] => u = Some(j),
                    1. if !lp.is_int[j] => v = Some(j),
                    a if lp.is_int[j] && (2.0..=10000.).contains(&a) && a.fract() == 0. => {
                        if period.replace(a as i64).is_some_and(|p| p != a as i64) {
                            return None;
                        }
                        wrap = Some(j);
                    }
                    _ => return None,
                }
            }
            let key = (u?, v?, wrap?);
            let r = ranges
                .entry(key)
                .or_insert((f64::NEG_INFINITY, f64::INFINITY));
            r.0 = r.0.max(lp.lc[i]);
            r.1 = r.1.min(lp.uc[i]);
        }
        let period = period?;
        let mut cost: Vec<_> = lp.c.iter().map(|&v| v as i64).collect();
        let mut arcs = vec![];

        for ((from, to, z), (lo, hi)) in ranges {
            if lo.fract() != 0.
                || hi.fract() != 0.
                || lo.abs() > 1e5
                || hi < lo
                || hi - lo >= period as f64
                || cost[z] < 0
                || cost[z] % period != 0
            {
                return None;
            }
            let price = cost[z] / period;
            cost[z] = 0;
            cost[to] -= price;
            cost[from] += price;
            arcs.push(Arc {
                wrap: z,
                from,
                to,
                lo: lo as i64,
                width: (hi - lo) as i64,
                price,
            });
        }
        if cost.iter().any(|&v| v != 0) {
            return None;
        }
        Some(Self { period, arcs })
    }
    pub(super) fn bound(&self, lp: &LinearProgram, end: Option<Instant>) -> Option<(f64, u64)> {
        let n = lp.num_vars;
        let Self { period, arcs } = self;
        let period = *period;
        let mut adj = vec![vec![]; n];
        for (j, a) in arcs.iter().enumerate() {
            if a.price > 0 || a.width == 0 {
                adj[a.from].push((a.to, j, 1));
                adj[a.to].push((a.from, j, -1));
            }
        }
        let mut sep = Paths {
            arcs: arcs.clone(),
            adj,
            period,
            rows: BTreeSet::new(),
            seen: vec![false; n],
            path: vec![],
            work: 1_500_000,
            end,
        };
        for i in 0..sep.arcs.len() {
            sep.walk(i, sep.arcs[i].from, 0);
        }
        if sep.rows.is_empty() || end.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        let mut rhs = vec![];
        let mut coo = vec![];
        for (i, (terms, b)) in sep.rows.into_iter().enumerate() {
            rhs.push(b as f64);
            for (j, a) in terms {
                coo.push((i, j, a as f64));
            }
        }
        let arcs = sep.arcs;
        let m = arcs.len();
        let offset = lp.c0 + arcs.iter().map(|a| a.price * a.lo).sum::<i64>() as f64;
        let master = LinearProgram::from_triplets(
            m,
            rhs.len(),
            offset,
            arcs.iter().map(|a| a.price as f64).collect(),
            vec![0.; m],
            arcs.iter().map(|a| a.width as f64).collect(),
            rhs.clone(),
            vec![f64::INFINITY; rhs.len()],
            vec![false; m],
            vec![],
            coo,
        );
        let sr = solve_dual_simplex(&master, None, None, None, 3000, false, end)?;
        let lower = if sr.sol.status == LpStatus::Optimal {
            sr.sol.safe_dual_bound
        } else {
            f64::NEG_INFINITY
        };
        Some((lower, sr.sol.iterations as u64))
    }

    // Moving just one clock can violate many tight arcs. Close each move
    // under the implications induced by its signed phase change. Only arcs
    // crossing the resulting cut can change duration or cost.
    pub(super) fn improve(
        &self,
        lp: &LinearProgram,
        r: &mut super::MipResult,
        end: Option<Instant>,
    ) {
        use crate::Rng;
        let n = lp.num_vars;
        let period = self.period;
        if !r.primal_obj.is_finite()
            || self.arcs.is_empty()
            || r.x.iter().any(|v| (v - v.round()).abs() > 1e-6)
        {
            return;
        }
        let clocks: Vec<_> = (0..n).filter(|&j| !lp.is_int[j]).collect();
        if clocks
            .iter()
            .any(|&j| lp.lx[j] != 0. || lp.ux[j] != period as f64 - 1.)
        {
            return;
        }
        let mut adj = vec![vec![]; n];
        for a in &self.arcs {
            for (u, v, s) in [(a.from, a.to, -1), (a.to, a.from, 1)] {
                adj[u].push((v, s, a.lo, a.lo + a.width, a.price));
            }
        }
        let mut rng = Rng(331);
        let mut x: Vec<_> = r.x.iter().map(|x| x.round() as i64).collect();
        let mut been = vec![0; n];
        let mut queue = vec![];
        let mut score = r.primal_obj;
        let mut penalty = 0;
        for t in 1..=240000 {
            if t % 512 == 0 && end.is_some_and(|d| Instant::now() >= d) {
                return;
            }
            let a = clocks[rng.index(clocks.len())];
            let delta = match rng.index(8) {
                0 => 1 + rng.index((period - 1) as usize) as i64,
                1..=3 => 1,
                _ => period - 1,
            };
            queue.clear();
            queue.push(a);
            been[a] = t;
            let mut k = 0;
            let step = t % 40000;
            // Always preserve paid durations and equalities. Early in
            // each cycle allow temporary violations of free intervals.
            // Close all moves under implication again once repaired.
            let strict = step > 26000;
            while k < queue.len() {
                let a = queue[k];
                k += 1;
                for &(b, s, lo, hi, c) in &adj[a] {
                    if been[b] != t
                        && (c > 0 || hi == lo || strict && penalty == 0)
                        && ((x[a] + delta - x[b]) * s - lo).rem_euclid(period) > hi - lo
                    {
                        been[b] = t;
                        queue.push(b);
                    }
                }
            }
            let mut gain = 0;
            let mut violations = 0;
            for &a in &queue {
                for &(b, s, lo, hi, c) in &adj[a] {
                    if been[b] != t {
                        let before = ((x[a] - x[b]) * s - lo).rem_euclid(period);
                        let after = (before + s * delta).rem_euclid(period);
                        let loss = |z: i64| (z - (hi - lo)).max(0).min(period - z);
                        gain += c * (before - after);
                        violations += loss(after) - loss(before);
                    }
                }
            }
            let weight = if strict {
                30.
            } else {
                1. + 4. * (step as f64 / 26000.).powi(2)
            };
            let v = gain as f64 - weight * violations as f64;
            let temp = 2. * (-4. * step as f64 / 40000.).exp();
            if v < 0. && rng.unit() > (v / temp).exp() {
                continue;
            }
            for &a in &queue {
                x[a] = (x[a] + delta) % period;
            }
            score -= gain as f64;
            penalty += violations;
            if penalty == 0 && score < r.primal_obj - 0.5 {
                for a in &self.arcs {
                    x[a.wrap] = (x[a.from] - x[a.to] - 1 + a.lo).div_euclid(period) + 1;
                }
                r.offer(lp, x.iter().map(|&v| v as f64).collect());
            }
        }
    }
}
