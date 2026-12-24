//! Lagrangian decomposition of fixed-charge transportation.
//!
//! Retain only the selected balances, nonnegativity, binary gates and
//! integral linking capacities. With gates fixed, signing one shore gives
//! a network incidence matrix. Thus an integral flow optimum exists in
//! this *relaxation*, even when omitted side constraints destroy integrality.
//! Duplicate the amount on each edge. Opposite prices for each possible
//! amount cancel on consistent copies. Independent star minima therefore
//! give a lower bound for any prices.
use super::{LinearProgram, Network};
use crate::time::Instant;

const SCALE: i64 = 1024;

struct Star {
    demand: usize,
    edges: Vec<(usize, usize)>, // offset of first positive amount, capacity
    sign: i64,
}

struct Arc {
    ends: [usize; 2],
    flow: usize,
    gate: usize,
    start: usize,
    cap: usize,
}
struct Transport {
    arcs: Vec<Arc>,
    stars: Vec<Star>,
    half_cost: Vec<i64>,
}

impl Transport {
    fn detect(lp: &LinearProgram, net: &Network) -> Option<Self> {
        if lp.num_vars > 3000
            || lp.lx.iter().any(|&v| v < 0.)
            || lp
                .c
                .iter()
                .any(|&v| !(0.0..=1e6).contains(&v) || v.fract() != 0.)
        {
            return None;
        }
        let mut incident = vec![Vec::new(); lp.num_vars];
        for (i, row) in net.rows.iter().enumerate() {
            if !(1..=128).contains(&row.demand) {
                return None;
            }
            for &(j, a) in &row.arcs {
                if a != 1 {
                    return None;
                }
                incident[j].push(i);
            }
        }
        let mut stars: Vec<_> = net
            .rows
            .iter()
            .map(|r| Star {
                demand: r.demand as usize,
                edges: Vec::new(),
                sign: 0,
            })
            .collect();
        let mut neighbors = vec![Vec::new(); stars.len()];
        let mut used = vec![false; lp.num_vars];
        let mut half_cost = Vec::new();
        let mut arcs = Vec::new();
        for (j, ends) in incident.iter().enumerate() {
            if ends.is_empty() {
                continue;
            }
            let &[a, b] = ends.as_slice() else {
                return None;
            };
            let (y, u) = net.gates[j]?;
            if lp.ux[y] != 1. || !incident[y].is_empty() || std::mem::replace(&mut used[y], true) {
                return None;
            }
            let cap = (u as usize).min(stars[a].demand).min(stars[b].demand);
            for (i, other) in [(a, b), (b, a)] {
                stars[i].edges.push((half_cost.len(), cap));
                neighbors[i].push(other);
            }
            arcs.push(Arc {
                ends: [a, b],
                flow: j,
                gate: y,
                start: half_cost.len(),
                cap,
            });
            half_cost.extend(
                (1..=cap).map(|k| (lp.c[y] as i64 + lp.c[j] as i64 * k as i64) * (SCALE / 2)),
            );
        }
        for root in 0..stars.len() {
            if stars[root].sign != 0 {
                continue;
            }
            stars[root].sign = 1;
            let mut stack = vec![root];
            while let Some(i) = stack.pop() {
                for &other in &neighbors[i] {
                    if stars[other].sign == stars[i].sign {
                        return None;
                    }
                    if stars[other].sign == 0 {
                        stars[other].sign = -stars[i].sign;
                        stack.push(other);
                    }
                }
            }
        }
        Some(Self {
            stars,
            half_cost,
            arcs,
        })
    }
}

// Try common shipments first. Fill remaining balances greedily,
// paying the fixed charge only on unused arcs. Omitted rows are
// checked against the original model before accepting a witness.
impl Transport {
    fn recover(&self, lp: &LinearProgram, selected: &[u8], result: &mut super::super::MipResult) {
        let mut x = vec![0.; lp.num_vars];
        let mut left: Vec<_> = self.stars.iter().map(|s| s.demand).collect();
        for e in &self.arcs {
            let [a, b] = e.ends;
            if let Some(k) = selected[e.start..e.start + e.cap]
                .iter()
                .position(|&v| v == 2)
            {
                x[e.flow] = (k + 1) as f64;
                x[e.gate] = 1.;
                left[a] -= k + 1;
                left[b] -= k + 1;
            }
        }
        while left.iter().any(|&n| n > 0) {
            let mut best = f64::INFINITY;
            let mut choice = None;
            for e in &self.arcs {
                let [a, b] = e.ends;
                let amount = left[a].min(left[b]).min(e.cap - x[e.flow] as usize);
                if amount == 0 {
                    continue;
                }
                let cost = lp.c[e.flow] + (1. - x[e.gate]) * lp.c[e.gate] / amount as f64;
                if cost < best {
                    best = cost;
                    choice = Some((e, amount));
                }
            }
            let Some((e, amount)) = choice else {
                return;
            };
            x[e.flow] += amount as f64;
            x[e.gate] = 1.;
            for &i in &e.ends {
                left[i] -= amount;
            }
        }
        result.offer(lp, x);
    }
}

// At most 3000 arc copies, each costing less than 2^38 in fixed
// point including the clipped price. All sums fit exactly in 50 bits.
impl Star {
    fn minimum(
        &self,
        cost: &[i64],
        prices: &[i64],
        direction: &mut [f64],
        selected: &mut [u8],
        choices: &mut [u8],
    ) -> Option<i64> {
        let mut dp = [i64::MAX / 2; 129];
        dp[0] = 0;
        let width = self.demand + 1;
        for (&(start, cap), choice) in self.edges.iter().zip(choices.chunks_exact_mut(width)) {
            choice.fill(0);
            let old = dp;
            for k in 1..=cap {
                let p = start + k - 1;
                let unit = cost[p] + self.sign * prices[p];
                for t in k..width {
                    let v = old[t - k] + unit;
                    if v < dp[t] {
                        dp[t] = v;
                        choice[t] = k as u8;
                    }
                }
            }
        }
        let mut t = self.demand;
        for (i, &(start, _)) in self.edges.iter().enumerate().rev() {
            let k = choices[i * width + t] as usize;
            if k > 0 {
                selected[start + k - 1] += 1;
                direction[start + k - 1] += self.sign as f64;
                t -= k;
            }
        }
        (t == 0).then_some(dp[self.demand])
    }
}

pub(super) fn bound(
    lp: &LinearProgram,
    net: &Network,
    result: &mut super::super::MipResult,
    end: Option<Instant>,
) -> Option<f64> {
    let model = Transport::detect(lp, net)?;
    let mut prices = vec![0i64; model.half_cost.len()];
    let mut selected = vec![0u8; prices.len()];
    let mut direction = vec![0.; prices.len()];
    let mut choices = vec![
        0;
        model
            .stars
            .iter()
            .map(|s| (s.demand + 1) * s.edges.len())
            .max()?
    ];
    let mut peak = 0;
    for iter in 0..2400 {
        if end.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        for g in &mut direction {
            *g *= 0.83;
        }
        let mut value = 0;
        selected.fill(0);
        for s in &model.stars {
            value += s.minimum(
                &model.half_cost,
                &prices,
                &mut direction,
                &mut selected,
                &mut choices,
            )?;
        }
        peak = peak.max(value);
        if iter % 3 == 0 {
            model.recover(lp, &selected, result);
        }
        let norm = direction.iter().map(|g| g * g).sum::<f64>();
        if norm < 1e-12 {
            break;
        }
        // Momentum and diminishing level guide prices only. No floating
        // point estimate participates in the lower bound.
        let level = peak as f64 * 0.2 / (1. + iter as f64 / 25.);
        let step = 1.3 * ((peak - value) as f64 + level) / norm;
        for (p, g) in prices.iter_mut().zip(&direction) {
            *p = (*p as f64 + step * g).round().clamp(-1e11, 1e11) as i64;
        }
    }
    Some((lp.c0 + (peak as f64 / SCALE as f64).ceil()).next_down())
}
