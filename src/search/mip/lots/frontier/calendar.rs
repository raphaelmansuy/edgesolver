//! Project a setup schedule onto its nominal production runs. Charge
//! unavoidable transfers to the overloaded period and relax congestion
//! at the receiving dates. This is a lower bound even for split demand.
use super::{SCALE, Search};
use crate::time::Instant;
use std::collections::HashMap;

const ITEMS: usize = 12;
const FREE: usize = 8 * ITEMS;

#[derive(Clone, Copy)]
struct Lot {
    end: u8,
    units: i64,
    load: i64,
    cost: i64,
}

struct Calendar {
    lots: Vec<Vec<Lot>>,
    price: Vec<i64>,
    hold: Vec<i64>,
    cap: Vec<i64>,
    base: i64,
    window: i64,
    deadline: Option<Instant>,
}

#[derive(Clone, Copy)]
struct Label {
    key: u128,
    score: i64,
    parent: usize,
}

struct Layer<'a> {
    next: Vec<Label>,
    index: HashMap<u128, usize>,
    due: [(i64, usize); ITEMS],
    units: [i64; ITEMS],
    choices: &'a [Vec<Lot>],
    cap: i64,
    price: i64,
    period: usize,
    limit: i64,
    work: usize,
    deadline: Option<Instant>,
}

impl Layer<'_> {
    fn extend(&mut self, k: usize, count: usize, label: Label, load: i64) -> Option<()> {
        self.work += 1;
        if self.work.is_multiple_of(8192)
            && (self.work > 12_000_000
                || self.next.len() > 450_000
                || self.deadline.is_some_and(|d| Instant::now() >= d))
        {
            return None;
        }
        let Label {
            mut key,
            mut score,
            parent,
        } = label;
        if k < count {
            let i = self.due[k].1;
            let shift = i * 8;
            let first = (key >> shift) & 192 == 0;
            key &= !(255u128 << shift);
            for lot in &self.choices[i] {
                let value = score + lot.cost;
                if value >= self.limit {
                    break;
                }
                // Skip only before the first setup. Each later period is
                // included in the lot of its most recent open predecessor.
                if lot.load < 0 && !first {
                    continue;
                }
                self.units[k] = lot.units;
                let dest = key | ((lot.end as u128) << shift);
                self.extend(
                    k + 1,
                    count,
                    Label {
                        key: dest,
                        score: value,
                        parent,
                    },
                    load + lot.load.max(0),
                )?;
            }
            return Some(());
        }

        let mut excess = load - self.cap;
        if self.period == 0 {
            if excess > 0 {
                return Some(());
            }
            key |= ((-excess) as u128) << FREE;
        } else if self.period == 1 {
            if excess > (key >> FREE) as i64 {
                return Some(());
            }
            key &= (1u128 << FREE) - 1;
        }
        // Rebate the provisional price. A unit nominally due here
        // must move at least one (or two) periods to a previous setup.
        // No prior setup means no transferable units.
        score -= excess * self.price;
        for j in 0..count {
            if excess <= 0 {
                break;
            }
            let rate = self.due[j].0;
            if rate == i64::MAX {
                return Some(());
            }
            let take = excess.min(self.units[j]);
            score += rate * take;
            excess -= take;
        }
        if excess > 0 || score >= self.limit {
            return Some(());
        }
        let idx = *self.index.entry(key).or_insert(self.next.len());
        let out = Label { key, score, parent };
        if idx == self.next.len() {
            self.next.push(out);
        } else if self.next[idx].score > score {
            self.next[idx] = out;
        }
        Some(())
    }
}

impl Calendar {
    fn build(s: &Search<'_>, warm: &[i64]) -> Option<Self> {
        let n = warm.len();
        let m = s.chains.len();
        if !(2..=ITEMS).contains(&m)
            || !(2..=63).contains(&n)
            || s.steps.iter().any(|a| a.unit != 0)
        {
            return None;
        }
        let mut price = warm.to_vec();
        let mut hold = vec![];
        for chain in s.steps.chunks_exact(n) {
            let h = chain[0].hold;
            if h == 0 || chain.iter().any(|p| p.hold != h) {
                return None;
            }
            hold.push(h);
        }
        // This cap makes every rebate plus transfer charge nonnegative,
        // so a partial sum already bounds all its completions.
        let min_hold = *hold.iter().min()?;
        for p in &mut price[1..] {
            *p = (*p).min(min_hold);
        }
        let mut lots = vec![vec![]; n * m];
        let mut base = -price.iter().zip(&s.cap).map(|(a, b)| a * b).sum::<i64>();
        for (i, chain) in s.steps.chunks_exact(n).enumerate() {
            let mut dp = vec![0; n + 1];
            for t in (0..n).rev() {
                let row = &mut lots[t * m + i];
                let p = chain[t];
                if p.demand == 0 {
                    row.push(Lot {
                        end: (t + 1) as u8,
                        units: 0,
                        load: -1,
                        cost: dp[t + 1],
                    });
                }
                let mut units = 0;
                let mut cost = p.fixed + p.load * price[t];
                for j in t..n {
                    units += chain[j].demand;
                    cost += chain[j].demand * ((j - t) as i64 * p.hold + price[t]);
                    // One byte per item. Low six bits give the next
                    // decision date. High bits encode no setup, one period
                    // since setup, or at least two periods since setup.
                    let end = ((j + 1) | ((j + 1 - t).min(2) << 6)) as u8;
                    row.push(Lot {
                        end,
                        units,
                        load: units + p.load,
                        cost: cost + dp[j + 1],
                    });
                }
                row.sort_by_key(|a| a.cost);
                dp[t] = row[0].cost;
                for a in row {
                    a.cost -= dp[t];
                }
            }
            base += dp[0];
        }
        let window = s.steps.iter().map(|p| p.fixed).sum::<i64>() / (n * m) as i64;
        Some(Self {
            lots,
            price,
            hold,
            cap: s.cap.clone(),
            base,
            window,
            deadline: s.deadline,
        })
    }

    fn run(&self, width: usize, cutoff: i64) -> Option<(i64, Vec<u128>)> {
        let m = self.hold.len();
        let mut layers = vec![vec![Label {
            key: 0,
            parent: 0,
            score: self.base,
        }]];
        let mut lower = cutoff;
        let mut labels = 0;
        for (t, choices) in self.lots.chunks_exact(m).enumerate() {
            if self.deadline.is_some_and(|d| Instant::now() >= d) {
                return None;
            }
            let mut layer = Layer {
                next: vec![],
                index: HashMap::new(),
                due: [(0, 0); ITEMS],
                units: [0; ITEMS],
                choices,
                cap: self.cap[t],
                price: self.price[t],
                period: t,
                limit: cutoff,
                work: 0,
                deadline: self.deadline,
            };
            for (parent, &state) in layers.last()?.iter().enumerate() {
                let mut count = 0;
                for (i, &h) in self.hold.iter().enumerate() {
                    let slot = (state.key >> (8 * i)) as u8;
                    if slot & 63 == t as u8 {
                        let age = slot >> 6;
                        let rate = if age == 0 {
                            i64::MAX
                        } else {
                            h * i64::from(age)
                        };
                        layer.due[count] = (rate, i);
                        count += 1;
                    }
                }
                layer.due[..count].sort_unstable();
                layer.extend(0, count, Label { parent, ..state }, 0)?;
            }
            let mut next = layer.next;
            if next.is_empty() {
                return Some((lower, vec![]));
            }
            if next.len() > width {
                let (_, first, _) = next.select_nth_unstable_by_key(width, |x| x.score);
                lower = lower.min(first.score);
                next.truncate(width);
            }
            labels += next.len();
            if labels > 2_500_000 {
                return None;
            }
            layers.push(next);
        }
        let (mut id, winner) = layers
            .last()?
            .iter()
            .enumerate()
            .min_by_key(|(_, a)| a.score)?;
        lower = lower.min(winner.score);
        let mut path = vec![];
        for layer in layers[1..].iter().rev() {
            path.push(layer[id].key);
            id = layer[id].parent;
        }
        path.reverse();
        Some((lower, path))
    }
}

pub(super) fn bound(s: &mut Search<'_>, warm: &[i64]) -> Option<i64> {
    let plan = Calendar::build(s, warm)?;
    let mut lb = plan.base;
    for width in [1500, 400000] {
        let limit = s
            .incumbent
            .as_ref()
            .map_or(i64::MAX, |x| x.0 as i64 * SCALE)
            .min(plan.base + plan.window * 5 / 4);
        let Some((lower, path)) = plan.run(width, limit) else {
            break;
        };
        lb = lb.max(lower);
        let mut x = vec![0; s.lp.num_vars];
        for (i, chain) in s.chains.iter().enumerate() {
            let mut t = 0;
            while t < path.len() {
                let slot = (path[t] >> (8 * i)) as u8;
                let next = (slot & 63) as usize;
                let p = chain[t];
                if slot >> 6 != 0 {
                    x[p.setup] = 1;
                    x[p.production] = chain[t..next].iter().map(|p| p.demand).sum();
                }
                t = next;
            }
        }
        if !path.is_empty()
            && let Some(c) = s.resource.recover(s.lp, s.chains, x, s.deadline)
            && s.incumbent.as_ref().is_none_or(|o| c.0 < o.0)
        {
            *s.incumbent = Some(c);
        }
        if s.incumbent
            .as_ref()
            .is_some_and(|c| lb == c.0 as i64 * SCALE)
        {
            break;
        }
    }
    Some(lb)
}
