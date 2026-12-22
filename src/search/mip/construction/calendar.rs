//! Eliminate private room, spread and isolation indicators from
//! fixed-cardinality assignments. Count penalties on the original rows.
use super::super::eval_primal;
use super::{
    Instant, LinearProgram, Proposal, Rng, incident, positive, row, unique_columns, valid,
};
use std::collections::BTreeMap;

struct Course {
    demand: usize,
    slots: Vec<usize>,
    days: Vec<usize>,
    spread: Option<(usize, i32, i32)>,
}
struct Day {
    col: usize,
    slots: Vec<usize>,
    course: usize,
}
struct Alone {
    slack: usize,
    terms: Vec<(usize, i32)>,
}
struct Room {
    cap: i32,
    items: Vec<(usize, usize)>,
}
struct Calendar {
    courses: Vec<Course>,
    days: Vec<Day>,
    alone: Vec<Alone>,
    rooms: Vec<Room>,
    conflicts: Vec<Vec<usize>>,
    venues: Vec<Vec<usize>>,
    group: Vec<usize>,
    period: Vec<usize>,
    day: Vec<usize>,
}

impl Calendar {
    fn read(lp: &LinearProgram) -> Option<Self> {
        let n = lp.num_vars;
        valid(
            n <= 30000
                && lp.num_cons <= 50000
                && lp.c0 == 0.
                && lp.row_val.len() <= 300000
                && lp.is_int.iter().all(|&b| b)
                && lp.lx.iter().all(|&v| v == 0.)
                && lp.ux.iter().all(|&u| (1. ..=32.).contains(&u))
                && lp.c.iter().all(|&v| v == 0. || positive(v).is_some())
                && unique_columns(lp),
        )?;
        let none = usize::MAX;
        let mut group = vec![none; n];
        let mut courses = vec![];
        let mut used = vec![false; n];
        for i in 0..lp.num_cons {
            if lp.lc[i] != lp.uc[i] {
                continue;
            }
            let demand = positive(lp.uc[i])? as usize;
            let mut slots = vec![];
            for (j, w) in row(lp, i) {
                valid(w == 1. && group[j] == none && lp.ux[j] == 1. && lp.c[j] == 0.)?;
                group[j] = courses.len();
                slots.push(j);
            }
            valid(demand <= slots.len() && slots.len() <= 64 && demand <= 12)?;
            courses.push(Course {
                demand,
                slots,
                days: vec![],
                spread: None,
            });
        }
        valid(!courses.is_empty() && courses.len() <= 256)?;
        let mut day = vec![none; n];
        let mut day_id = vec![none; n];
        let mut days = vec![];
        let mut alone = vec![];
        let mut rooms = vec![];
        let mut conflicts = vec![vec![]; n];
        let mut venues = vec![];
        let mut period = vec![none; n];
        let mut lower = vec![];
        for i in 0..lp.num_cons {
            if lp.lc[i] == lp.uc[i] {
                continue;
            }
            let (l, u) = (lp.lc[i], lp.uc[i]);
            let mut aux = vec![];
            let mut main = vec![];
            for (j, a) in row(lp, i) {
                valid(a.abs() == 1.)?;
                if group[j] == none {
                    aux.push((j, a));
                } else {
                    main.push((j, a as i32));
                }
            }
            if main.is_empty() && l > 0. {
                lower.push(i);
                continue;
            }
            if l == 0. {
                let &[(slack, a)] = aux.as_slice() else {
                    return None;
                };
                if a == -1. {
                    continue;
                }
                valid(lp.c[slack] > 0. && !std::mem::replace(&mut used[slack], true))?;
                alone.push(Alone { slack, terms: main });
            } else if u == 0. {
                let &[(col, 1.)] = aux.as_slice() else {
                    return None;
                };
                valid(lp.ux[col] == 1. && lp.c[col] == 0. && day_id[col] == none)?;
                if main.is_empty() {
                    continue;
                }
                let course = group[main[0].0];
                let mut slots = vec![];
                for (j, w) in main {
                    valid(group[j] == course && w == -1 && day[j] == none)?;
                    day[j] = days.len();
                    slots.push(j);
                }
                day_id[col] = days.len();
                courses[course].days.push(days.len());
                days.push(Day { col, slots, course });
            } else if aux.is_empty() {
                if u == 1. && main.len() == 2 {
                    let (a, b) = (main[0].0, main[1].0);
                    valid(main.iter().all(|&(_, a)| a == 1))?;
                    conflicts[a].push(b);
                    conflicts[b].push(a);
                } else {
                    valid(!main.is_empty())?;
                    let cap = positive(u)?;
                    let mut slots = vec![];
                    for (j, w) in main {
                        valid(w == 1 && period[j] == none)?;
                        period[j] = venues.len();
                        slots.push(j);
                    }
                    venues.push(slots.clone());
                    rooms.push(Room {
                        cap,
                        items: slots.into_iter().map(|j| (j, none)).collect(),
                    });
                }
            } else {
                let cap = positive(u)?;
                let mut items = vec![];
                for (k, a) in aux {
                    valid(a == -1. && lp.c[k] > 0. && !std::mem::replace(&mut used[k], true))?;
                    let r = incident(lp, k).find(|&t| lp.lc[t] == 0.)?;
                    let (j, _) = row(lp, r).find(|&(_, v)| v == 1.)?;
                    valid(main.contains(&(j, 1)))?;
                    items.push((j, k));
                }
                valid(main.len() == items.len())?;
                items.sort_unstable_by_key(|&(_, k)| lp.c[k] as i32);
                rooms.push(Room { cap, items });
            }
        }
        for i in lower {
            let (s, _) = row(lp, i).find(|&(j, _)| lp.c[j] > 0.)?;
            valid(!std::mem::replace(&mut used[s], true))?;
            let mut seen = vec![];
            for (j, w) in row(lp, i) {
                valid(w == 1.)?;
                if j == s {
                    continue;
                }
                if day_id[j] == none {
                    valid(incident(lp, j).any(|r| {
                        lp.uc[r] == 0.
                            && lp.row_ptr[r + 1] - lp.row_ptr[r] == 1
                            && row(lp, r).next() == Some((j, 1.))
                    }))?;
                } else {
                    seen.push(day_id[j]);
                }
            }
            let c = days[*seen.first()?].course;
            valid(seen.iter().all(|&d| days[d].course == c) && courses[c].spread.is_none())?;
            let min = positive(lp.lc[i])?;
            valid(min <= 16)?;
            courses[c].spread = Some((s, min, lp.c[s] as i32));
        }
        valid(
            !alone.is_empty()
                && !days.is_empty()
                && venues.len() <= 64
                && !venues.is_empty()
                && courses.iter().all(|c| {
                    c.slots.iter().all(|&j| period[j] != none)
                        && c.days.len() <= 8
                        && (c.spread.is_none() || c.slots.iter().all(|&j| day[j] != none))
                }),
        )?;
        // The two-period exchange relies on an injective map from
        // (course, period) to slot. It cannot revisit a course on that move.
        for c in &courses {
            let mut mask = 0u64;
            for &j in &c.slots {
                let bit = 1u64 << period[j];
                valid(mask & bit == 0 && conflicts[j].iter().all(|&k| period[k] == period[j]))?;
                mask |= bit;
            }
        }
        // Bound signed activity and all intermediate energy sums.
        let weight: i64 = alone
            .iter()
            .map(|r| lp.c[r.slack] as i64 * r.terms.len() as i64)
            .sum();
        valid(weight <= 100_000_000 && alone.iter().all(|r| lp.c[r.slack] < HARD as f64))?;
        Some(Self {
            courses,
            days,
            alone,
            rooms,
            conflicts,
            venues,
            group,
            period,
            day,
        })
    }

    fn lift(&self, lp: &LinearProgram, selected: &[bool]) -> Option<Vec<f64>> {
        let mut x: Vec<_> = selected.iter().map(|&v| f64::from(v)).collect();
        for d in &self.days {
            x[d.col] = f64::from(d.slots.iter().any(|&j| selected[j]));
        }
        for c in &self.courses {
            if let Some((s, min, _)) = c.spread {
                let count = c.days.iter().filter(|&&i| x[self.days[i].col] > 0.).count();
                x[s] = (min - count as i32).max(0) as f64;
            }
        }
        for a in &self.alone {
            x[a.slack] = (-a
                .terms
                .iter()
                .filter(|&&(j, _)| selected[j])
                .map(|&(_, w)| w)
                .sum::<i32>())
            .max(0) as f64;
        }
        for r in &self.rooms {
            let mut open = r.items.iter().filter(|&&(j, _)| selected[j]);
            let n = open.clone().count().saturating_sub(r.cap as usize);
            for &(_, k) in open.by_ref().take(n) {
                if k == usize::MAX {
                    return None;
                }
                x[k] = 1.;
            }
        }
        (eval_primal(lp, &x).0 <= 1e-7).then_some(x)
    }
}

struct Heat<'a> {
    model: &'a Calendar,
    on: Vec<bool>,
    // Signed activity above the hinge threshold, plus marginal cost.
    rows: Vec<(i32, i32)>,
    links: Vec<Vec<(usize, i32)>>,
    days: Vec<i32>,
    missing: Vec<i32>,
    hard: i32,
    soft: i32,

    at: Vec<Vec<usize>>,
}
const HARD: i32 = 100;
impl<'a> Heat<'a> {
    fn new(model: &'a Calendar, lp: &LinearProgram) -> Self {
        let n = lp.num_vars;
        let mut links = vec![vec![]; n];
        let mut rows = vec![];
        for r in &model.rooms {
            for &(j, _) in &r.items {
                links[j].push((rows.len(), 1));
            }
            // Use the cheapest overflow tier as a search guide. The
            // actual reconstruction pays for each selected tier separately.
            let fee = if r.items[0].1 == usize::MAX {
                HARD
            } else {
                (lp.c[r.items[0].1] as i32).clamp(2, 8)
            };
            rows.push((-r.cap, fee));
        }
        for r in &model.alone {
            for &(j, a) in &r.terms {
                links[j].push((rows.len(), -a));
            }
            rows.push((0, lp.c[r.slack] as i32));
        }
        let mut at = vec![vec![usize::MAX; model.venues.len()]; model.courses.len()];
        let mut soft = 0;
        let mut missing = vec![];
        for (i, c) in model.courses.iter().enumerate() {
            for &j in &c.slots {
                at[i][model.period[j]] = j;
            }
            let (_, m, w) = c.spread.unwrap_or_default();
            missing.push(m);
            soft += m * w;
        }
        Self {
            model,
            on: vec![false; n],
            rows,
            links,
            days: vec![0; model.days.len()],
            missing,
            hard: 0,
            soft,
            at,
        }
    }
    fn toggle(&mut self, j: usize) {
        let d = if self.on[j] { -1 } else { 1 };
        self.on[j] = d == 1;
        for &k in &self.model.conflicts[j] {
            self.hard += d * i32::from(self.on[k]);
        }
        let day = self.model.day[j];
        if day != usize::MAX {
            let v = &mut self.days[day];
            *v += d;
            if *v == i32::from(d > 0) {
                let c = self.model.group[j];
                if let Some((_, _, weight)) = self.model.courses[c].spread {
                    let old = self.missing[c];
                    self.missing[c] -= d;
                    self.soft += weight * (self.missing[c].max(0) - old.max(0));
                }
            }
        }
        for &(i, w) in &self.links[j] {
            let (v, p) = &mut self.rows[i];
            let before = (*v).max(0);
            *v += d * w;
            let delta = (*v).max(0) - before;
            if *p == HARD {
                self.hard += delta;
            } else {
                self.soft += delta * *p;
            }
        }
    }
    fn run(&mut self, lp: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<Vec<f64>> {
        let mut slots = vec![];
        for c in &self.model.courses {
            let mut list = c.slots.clone();
            rng.shuffle(&mut list);
            for &j in &list[..c.demand] {
                self.toggle(j);
                slots.push(j);
            }
        }
        let mut best = i32::MAX;
        let mut point = None;
        let mut swaps = vec![];
        let mut pos = vec![0; lp.num_vars];
        for (i, &j) in slots.iter().enumerate() {
            pos[j] = i;
        }
        let mut hash = vec![0u64; lp.num_vars];
        let mut stamp = 0;
        let mut temp = 3.0;
        let mut hard = 6;
        // Reheat after each cooling cycle. The hard pressure rises at
        // the end of a cycle to return to a feasible schedule.
        for step in 0..100_000_000 {
            if step % 2048 == 0 {
                if Instant::now() >= end {
                    break;
                }
                let stage = (step % 400000) as f64 / 400000.;
                temp = if step < 400000 {
                    4.0 * 0.04f64.powf(stage)
                } else {
                    1.6 * 0.1f64.powf(stage)
                };
                hard = if stage > 0.8 { 30 } else { 7 };
            }
            let i = rng.index(slots.len());
            let j = slots[i];
            let c = &self.model.courses[self.model.group[j]];
            let k = c.slots[rng.index(c.slots.len())];
            if self.on[k] {
                continue;
            }
            swaps.clear();
            swaps.push((j, k));
            // Follow alternating period conflicts (a Kempe chain).
            // Unavailable destinations terminate a chain locally. Only the
            // original-space feasibility check may accept a result.
            if rng.unit() < 0.65 {
                stamp += 1;
                hash[j] = stamp;
                let mut p = 0;
                while p < swaps.len() {
                    let (a, b) = swaps[p];
                    p += 1;
                    for &u in &self.model.conflicts[b] {
                        if !self.on[u] || hash[u] == stamp {
                            continue;
                        }
                        let v = self.at[self.model.group[u]][self.model.period[a]];
                        if v == usize::MAX || self.on[v] {
                            continue;
                        }
                        hash[u] = stamp;
                        swaps.push((u, v));
                    }
                }
            }
            let old = self.hard * hard + self.soft;
            for &(a, b) in &swaps {
                self.toggle(a);
                self.toggle(b);
            }
            let delta = self.hard * hard + self.soft - old;
            if delta > 0 && rng.unit() >= (-(delta as f64) / temp).exp() {
                for &(a, b) in &swaps {
                    self.toggle(b);
                    self.toggle(a);
                }
            } else {
                for &(a, b) in &swaps {
                    let num = pos[a];
                    slots[num] = b;
                    pos[b] = num;
                }
                if self.hard == 0
                    && self.soft < best
                    && let Some(x) = self.model.lift(lp, &self.on)
                {
                    let value = eval_primal(lp, &x).1 as i32;
                    if value < best {
                        best = value;
                        point = Some(x);
                    }
                }
            }
        }
        point
    }
}

// Replace a whole day by its lecture count. When exactly one slot in
// the support is active, all isolation rows with that negative term
// must pay. Distinct private slacks make the charges additive.
struct Charge {
    days: Vec<usize>,
    value: i32,
}
type Pattern = (i32, [u8; 8]);
struct Block<'a> {
    model: &'a Calendar,
    patterns: &'a [Vec<Pattern>],
    checks: Vec<Vec<&'a Charge>>,
    load: Vec<u8>,
    best: i32,
    end: Instant,
    visits: usize,
}
impl Block<'_> {
    fn visit(&mut self, ids: &[usize], cost: i32) -> Option<()> {
        let Some((&i, rest)) = ids.split_first() else {
            self.best = self.best.min(cost);
            return Some(());
        };
        self.visits += 1;
        if self.visits.is_multiple_of(512) {
            valid(Instant::now() < self.end)?;
        }
        for (fee, pattern) in &self.patterns[i] {
            let mut next = cost + fee;
            if next >= self.best {
                break;
            }
            for (&d, &v) in self.model.courses[i].days.iter().zip(pattern) {
                self.load[d] = v;
            }
            for r in &self.checks[rest.len()] {
                if r.days.iter().map(|&d| self.load[d] as usize).sum::<usize>() == 1 {
                    next += r.value;
                }
            }
            if next < self.best {
                self.visit(rest, next)?;
            }
        }
        Some(())
    }
}

impl Calendar {
    fn patterns(&self, i: usize, charges: &[Charge]) -> Vec<Pattern> {
        let c = &self.courses[i];
        if c.spread.is_none() {
            return vec![];
        }
        let (_, min, w) = c.spread.unwrap();
        let mut states = vec![(0, [0u8; 8])];
        for (k, &d) in c.days.iter().enumerate() {
            let mut next = vec![];
            for (n, mut p) in states {
                for a in 0..=(c.demand - n).min(self.days[d].slots.len()) {
                    p[k] = a as u8;
                    next.push((n + a, p));
                    if next.len() > 4096 {
                        return vec![];
                    }
                }
            }
            states = next;
        }
        let mut unary = [0; 8];
        for r in charges {
            if r.days.len() == 1
                && let Some(k) = c.days.iter().position(|&d| d == r.days[0])
            {
                unary[k] += r.value;
            }
        }
        let mut out: Vec<_> = states
            .into_iter()
            .filter(|&(n, _)| n == c.demand)
            .map(|(_, p)| {
                let used = p.iter().filter(|&&a| a > 0).count();
                let cost = w * (min - used as i32).max(0)
                    + p.iter()
                        .zip(unary)
                        .filter(|&(&v, _)| v == 1)
                        .map(|(_, x)| x)
                        .sum::<i32>();
                (cost, p)
            })
            .collect();
        out.sort_unstable();
        out
    }
    fn bound(&self, lp: &LinearProgram, end: Instant) -> i32 {
        let mut sets = BTreeMap::<Vec<usize>, BTreeMap<usize, i32>>::new();
        for r in &self.alone {
            let mut ds: Vec<_> = r.terms.iter().map(|&(j, _)| self.day[j]).collect();
            ds.sort_unstable();
            ds.dedup();
            if !ds.is_empty() && ds.len() <= 4 && !ds.contains(&usize::MAX) {
                let fees = sets.entry(ds).or_default();
                for &(j, a) in &r.terms {
                    if a == -1 {
                        *fees.entry(j).or_default() += lp.c[r.slack] as i32;
                    }
                }
            }
        }
        let mut charges = vec![];
        let mut blocks = std::collections::BTreeSet::new();
        // A singleton in a larger set is also a singleton in every
        // subset containing that slot. Pool residual fees across subsets
        // when availability changes by period. Spend each (row, slot)
        // credit at most once. Two different slots of one row cannot
        // both trigger credits: each charged set contains the entire row.
        let mut supports: Vec<_> = sets.keys().cloned().collect();
        supports.sort_by_key(Vec::len);
        for days in supports {
            let subsets: Vec<Vec<_>> = (1..(1 << days.len()))
                .rev()
                .map(|mask| {
                    days.iter()
                        .enumerate()
                        .filter_map(|(k, &d)| (mask & (1 << k) != 0).then_some(d))
                        .collect()
                })
                .filter(|s| sets.contains_key(s))
                .collect();
            let slots = || days.iter().flat_map(|&d| &self.days[d].slots);
            let value = slots()
                .map(|j| subsets.iter().filter_map(|s| sets[s].get(j)).sum::<i32>())
                .min()
                .unwrap();
            if value == 0 {
                continue;
            }
            for j in slots() {
                let mut due = value;
                for s in &subsets {
                    if let Some(w) = sets.get_mut(s).unwrap().get_mut(j) {
                        let pay = due.min(*w);
                        *w -= pay;
                        due -= pay;
                        if due == 0 {
                            break;
                        }
                    }
                }
            }
            let mut ids: Vec<_> = days.iter().map(|&d| self.days[d].course).collect();
            ids.sort_unstable();
            ids.dedup();
            if ids.len() > 1 && blocks.len() < 128 {
                blocks.insert(ids);
            }
            charges.push(Charge { days, value });
        }
        let patterns: Vec<_> = (0..self.courses.len())
            .map(|i| self.patterns(i, &charges))
            .collect();
        let base: Vec<_> = patterns
            .iter()
            .map(|ps| ps.first().map_or(0, |p| p.0))
            .collect();
        let mut total = base.iter().sum::<i32>();
        let initial: Vec<_> = blocks.iter().cloned().collect();
        for (k, a) in initial.iter().enumerate() {
            for b in &initial[..k] {
                if a.iter().any(|j| b.contains(j)) {
                    let mut joint = a.clone();
                    joint.extend_from_slice(b);
                    joint.sort_unstable();
                    joint.dedup();
                    if joint.len() <= 4 && blocks.len() < 512 {
                        blocks.insert(joint);
                    }
                }
            }
        }
        // Price a few interacting courses jointly. A partial enumeration
        // never certifies a gain. Only disjoint improvements can be added.
        let mut gains = vec![];
        for ids in blocks {
            if Instant::now() >= end {
                break;
            }
            if ids.iter().any(|&i| patterns[i].is_empty()) {
                continue;
            }
            let mut checks = vec![vec![]; ids.len()];
            for r in &charges {
                if r.days.len() < 2 {
                    continue;
                }
                let mut last = 0;
                if r.days.iter().all(|&d| {
                    if let Some(k) = ids.iter().position(|&v| v == self.days[d].course) {
                        last = last.max(k);
                        true
                    } else {
                        false
                    }
                }) {
                    checks[ids.len() - 1 - last].push(r);
                }
            }
            let mut b = Block {
                model: self,
                patterns: &patterns,
                checks,
                load: vec![0; self.days.len()],
                best: i32::MAX,
                end,
                visits: 0,
            };
            if b.visit(&ids, 0).is_none() {
                break;
            }
            let gain = b.best - ids.iter().map(|&i| base[i]).sum::<i32>();
            if gain > 0 {
                gains.push((gain, ids));
            }
        }
        gains.sort_by_key(|(v, g)| (std::cmp::Reverse(*v), g.len()));
        let mut taken = vec![false; patterns.len()];
        for (gain, ids) in gains {
            if ids.iter().all(|&j| !taken[j]) {
                total += gain;
                for i in ids {
                    taken[i] = true;
                }
            }
        }
        total
    }
}

pub(super) fn build(lp: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<Proposal> {
    let model = Calendar::read(lp)?;
    let now = Instant::now();
    let bound = model.bound(lp, now + end.saturating_duration_since(now) / 8);
    let point = Heat::new(&model, lp).run(lp, rng, end);
    Some(Proposal {
        point,
        bound: bound as f64,
        iters: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    const SMALL: &str = "Minimize
 obj: 5 p + 2 s + 2 t
Subject To
 quota: a + b = 1
 r0: a <= 2
 r1: b <= 2
 day0: d - a <= 0
 day1: e - b <= 0
 spread: d + e + p >= 1
 first: s - a >= 0
 last: t - b >= 0
Binary
 a b d e p s t
End";
    fn parse(text: &str) -> LinearProgram {
        crate::lp_fmt::parse(text).unwrap().lp
    }
    #[test]
    fn compare_with_exhaustive_original_optimum() {
        // When v is off, a or b must pay. When v is on, g must pay.
        // The a credit and b credit come from different supports.
        let joint = "Minimize
 obj: 5 p + 5 q + 2 s + 2 t + 2 z + 5 g
Subject To
 a + b = 1
 u + v = 1
 a + u <= 2
 b + v <= 2
 d - a - b <= 0
 e - u <= 0
 f - v <= 0
 d + p >= 1
 e + f + q >= 1
 s - a >= 0
 t - b + v >= 0
 z - v + b >= 0
 g - v >= 0
Binary
 a b u v d e f p q s t z g
End";
        for (text, expected) in [
            (joint.to_owned(), 2),
            (SMALL.to_owned(), 2),
            (SMALL.replace("= 1\n r0", "= 2\n r0"), 4),
            (SMALL.replace("p >= 1", "p >= 2"), 7),
        ] {
            let lp = parse(&text);
            let m = Calendar::read(&lp).unwrap();
            let best = (0..(1 << lp.num_vars))
                .filter_map(|bits| {
                    let x: Vec<_> = (0..lp.num_vars)
                        .map(|j| f64::from(bits & (1 << j) != 0))
                        .collect();
                    let (err, z) = eval_primal(&lp, &x);
                    (err == 0.).then_some(z as i32)
                })
                .min();
            assert_eq!(best, Some(expected));
            assert_eq!(
                m.bound(&lp, Instant::now() + Duration::from_secs(1)),
                expected
            );
            if m.courses.len() == 2 {
                // An expired joint search can only return unary charges.
                assert_eq!(m.bound(&lp, Instant::now()), 0);
            }
            let mut heat = Heat::new(&m, &lp);
            let init = heat.soft;
            for c in &m.courses {
                for &j in &c.slots[..c.demand] {
                    heat.toggle(j);
                }
            }
            assert_eq!(
                eval_primal(&lp, &m.lift(&lp, &heat.on).unwrap()).1,
                heat.soft as f64
            );
            for c in &m.courses {
                for &j in &c.slots[..c.demand] {
                    heat.toggle(j);
                }
            }
            assert_eq!((heat.soft, heat.hard), (init, 0));
        }
    }
    #[test]
    fn reject_reused_slack_and_ambiguous_days() {
        for text in [
            SMALL.replace("t - b", "s - b"),
            SMALL.replace("e - b", "e - a"),
            SMALL.replace("+ 2 s", "- 2 s"),
        ] {
            assert!(Calendar::read(&parse(&text)).is_none());
        }
    }
}
