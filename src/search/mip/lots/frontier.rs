//! Best-bound disjunctions on the setup decisions of the priced lot relaxation.
mod calendar;
use super::{Instant, LinearProgram, Period, Q, Resource};
use std::{cmp::Reverse, collections::BinaryHeap};

const SCALE: i64 = Q as i64;
const INF: i64 = i64::MAX / 4;
#[derive(Clone, Copy)]
struct Step {
    demand: i64,
    hold: i64,
    fixed: i64,
    unit: i64,
    load: i64,
}

struct Search<'a> {
    steps: Vec<Step>,
    cap: Vec<i64>,
    deadline: Option<Instant>,
    chains: &'a [Vec<Period>],
    resource: &'a Resource,
    lp: &'a LinearProgram,
    incumbent: &'a mut Option<(f64, Vec<f64>)>,
}

impl Search<'_> {
    // Negative forbids production. Positive pays for the switch even
    // when cheaper earlier stock bypasses it, so crossing lots stay legal.
    fn price(&self, fix: &[i8], price: &[i64], used: &mut [i64], volume: &mut [i64]) -> i64 {
        let n = price.len();
        volume.fill(0);
        let mut total = 0;
        for (steps, (fix, volume)) in self
            .steps
            .chunks_exact(n)
            .zip(fix.chunks_exact(n).zip(volume.chunks_exact_mut(n)))
        {
            let mut dp = [0; 129];
            let mut stop = [0; 128];
            for i in (0..n).rev() {
                let p = steps[i];
                dp[i] = if p.demand == 0 { dp[i + 1] } else { INF };
                if fix[i] < 0 {
                    continue;
                }
                let mut lot = p.fixed + p.load * price[i];
                if fix[i] > 0 {
                    total += lot;
                    lot = 0;
                    used[i] += p.load;
                }
                let mut unit = p.unit + price[i];
                for j in i..n {
                    lot += steps[j].demand * unit;
                    if lot >= dp[i] {
                        break;
                    }
                    if lot + dp[j + 1] < dp[i] {
                        dp[i] = lot + dp[j + 1];
                        stop[i] = j + 1;
                    }
                    unit += steps[j].hold;
                }
            }
            if dp[0] == INF {
                return INF;
            }
            total += dp[0];
            let mut i = 0;
            while i < n {
                if stop[i] == 0 {
                    i += 1;
                    continue;
                }
                let units: i64 = steps[i..stop[i]].iter().map(|p| p.demand).sum();
                volume[i] = units;
                used[i] += units + if fix[i] == 0 { steps[i].load } else { 0 };
                i = stop[i];
            }
        }
        total - price.iter().zip(&self.cap).map(|(a, b)| a * b).sum::<i64>()
    }

    fn optimize(
        &mut self,
        fix: &[i8],
        warm: &[i64],
        root: bool,
    ) -> Option<(i64, Vec<i64>, Option<usize>)> {
        // Children inherit good prices. A shorter, more aggressive
        // schedule lets them adjust to the changed setup pattern.
        let (rounds, gain) = if root { (400, 0.8) } else { (100, 2.5) };
        let n = warm.len();
        let mut prices = warm.to_vec();
        let mut peak = prices.clone();
        let mut best = i64::MIN;
        let mut used = vec![0; n];
        let mut volume = vec![0; fix.len()];
        let mut count = vec![0; fix.len()];
        let mut plan = volume.clone();
        let scale = SCALE as f64 / (*self.cap.iter().max()?.max(&1) as f64);
        for it in 0..rounds {
            if it % 8 == 0 && self.deadline.is_some_and(|d| Instant::now() >= d) {
                return None;
            }
            used.fill(0);
            let bound = self.price(fix, &prices, &mut used, &mut volume);
            if bound == INF {
                return Some((INF, peak, None));
            }
            if bound > best {
                best = bound;
                peak.copy_from_slice(&prices);
                plan.copy_from_slice(&volume);
            }
            if it >= rounds / 2 {
                for (c, &v) in count.iter_mut().zip(&volume) {
                    *c += usize::from(v > 0);
                }
            }
            let step = scale * gain / (1. + it as f64 / 6.).powf(1.5);
            for ((p, &load), &cap) in prices.iter_mut().zip(&used).zip(&self.cap) {
                *p = (*p + ((load - cap) as f64 * step).round() as i64).clamp(0, 64 * SCALE);
            }
        }
        let mut x = vec![0; self.lp.num_vars];
        for (p, v) in self.chains.iter().flatten().zip(plan) {
            x[p.production] = v as i128;
            x[p.setup] = i128::from(v > 0);
        }
        if let Some(c) = self
            .resource
            .recover(self.lp, self.chains, x, self.deadline)
            && self.incumbent.as_ref().is_none_or(|o| c.0 < o.0)
        {
            *self.incumbent = Some(c);
        }
        // Prefer early, expensive setups on which recent plans disagree.
        let mut score = 0.;
        let mut branch = None;
        for (k, &c) in count.iter().enumerate() {
            if fix[k] != 0 {
                continue;
            }
            let s = (c.min(rounds / 2 - c) as f64).sqrt() * self.steps[k].fixed as f64
                / (1 + k % n) as f64;
            if s > score {
                score = s;
                branch = Some(k);
            }
        }
        Some((best, peak, branch))
    }
}

pub(super) fn strengthen(
    lp: &LinearProgram,
    chains: &[Vec<Period>],
    r: &Resource,
    deadline: Option<Instant>,
    remaining: &mut u64,
    incumbent: &mut Option<(f64, Vec<f64>)>,
) -> i128 {
    // With <=800 steps, <=128 periods, price <=64 and data <=10^4,
    // even 800*10^4*(129*10^4+64)*4096 < 5e16. Capacities <=10^6.
    if lp.c.iter().any(|&v| v > 1e4)
        || r.setup_load.iter().any(|&v| v > 10000)
        || chains
            .iter()
            .flatten()
            .any(|p| p.demand > 10000 || lp.ux[p.setup] > 1.)
    {
        return 0;
    }
    let steps: Vec<_> = chains
        .iter()
        .flatten()
        .map(|p| Step {
            demand: p.demand as i64,
            hold: p.hold as i64 * SCALE,
            fixed: lp.c[p.setup] as i64 * SCALE,
            unit: lp.c[p.production] as i64 * SCALE,
            load: r.setup_load[p.setup] as i64,
        })
        .collect();
    let mut queue = BinaryHeap::new();
    let mut search = Search {
        steps,
        cap: r.capacity.iter().map(|&x| x as i64).collect(),
        lp,
        chains,
        resource: r,
        incumbent,
        deadline,
    };
    // Terminal leaves without a split still participate in the minimum.
    // Save the parent before either child so any interruption retains a
    // covering frontier, even when the cheaper sibling was never priced.
    let mut floor = 0;
    let mut terminal = INF;
    let mut budget = remaining.saturating_sub(1).min(2047);
    queue.push(Reverse((
        0,
        vec![0; search.steps.len()],
        vec![0; r.capacity.len()],
        None,
    )));
    while let Some(Reverse((parent, fix, warm, split))) = queue.pop() {
        floor = terminal.min(parent);
        let children = if split.is_some() { 2 } else { 1 };
        if budget < children || terminal <= parent {
            break;
        }
        for side in 0..children {
            let mut fix = fix.clone();
            if let Some(k) = split {
                fix[k] = if side == 0 { -1 } else { 1 };
            }
            budget -= 1;
            *remaining -= 1;
            let Some((value, prices, branch)) = search.optimize(&fix, &warm, split.is_none())
            else {
                return floor as i128;
            };
            let mut lb = parent.max(value);
            if split.is_none()
                && let Some(bound) = calendar::bound(&mut search, &prices)
            {
                lb = lb.max(bound);
                if search
                    .incumbent
                    .as_ref()
                    .is_some_and(|(z, _)| lb == *z as i64 * SCALE)
                {
                    return lb as i128;
                }
            }
            if let Some(k) = branch {
                queue.push(Reverse((lb, fix, prices, Some(k))));
            } else {
                terminal = terminal.min(lb);
            }
        }
        if queue.is_empty() {
            if terminal < INF {
                floor = terminal;
            }
            break;
        }
    }
    floor as i128
}
