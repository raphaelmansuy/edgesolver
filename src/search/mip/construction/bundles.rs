//! Two levels of binary assignments coupled by product indicators.
//! Fix the capacity-constrained assignment first. Its product indicators
//! then become ordinary resource incidences in the second assignment.
use super::super::{eval_primal, fbbt};
use super::{Instant, LinearProgram, Rng, row, unique_columns, valid};
use std::rc::Rc;

struct Choice {
    set: Vec<usize>,
    load: Vec<(usize, i32)>,
}
type Task = Rc<Vec<Choice>>;

struct Packing {
    tasks: Vec<Task>,
    caps: Vec<i32>,
}
impl Packing {
    fn add(&mut self, mut options: Vec<Choice>, n: usize) -> Option<()> {
        options.retain(|o| o.load.iter().all(|&(r, w)| w <= self.caps[r]));
        valid(!options.is_empty() && self.tasks.len() + n <= 1024)?;
        let task = Rc::new(options);
        self.tasks.extend(std::iter::repeat_n(task, n));
        Some(())
    }

    fn place(&self, rng: &mut Rng, end: Instant, iters: usize) -> Option<Vec<usize>> {
        let mut room = self.caps.clone();
        let mut order: Vec<_> = (0..self.tasks.len()).collect();
        let mut state = vec![0; order.len()];
        let mut tabu = vec![0; state.len()];
        // Prefer a task on an overloaded resource. Short tabu tenure
        // discourages immediately undoing a displacement.
        let mut candidates = vec![];
        for step in 0..iters {
            if step % 64 == 0 && Instant::now() >= end {
                break;
            }
            if step % 5000 == 0 {
                rng.shuffle(&mut order);
                order.sort_by_key(|&i| self.tasks[i].len());
                room.clone_from(&self.caps);
                for &i in &order {
                    let g = &self.tasks[i];
                    let j = (0..g.len()).min_by_key(|&j| (g[j].damage(&room), rng.next()))?;
                    state[i] = j;
                    g[j].apply(&mut room, -1);
                }
            }
            candidates.clear();
            for (i, t) in self.tasks.iter().enumerate() {
                if t[state[i]].load.iter().any(|&(r, _)| room[r] < 0) {
                    candidates.push(i);
                }
            }
            if candidates.is_empty() {
                return Some(
                    self.tasks
                        .iter()
                        .enumerate()
                        .flat_map(|(i, t)| t[state[i]].set.iter().copied())
                        .collect(),
                );
            }
            let i = *candidates
                .iter()
                .min_by_key(|&&i| (self.tasks[i].len() == 1, tabu[i] > step, rng.next()))?;
            let task = &self.tasks[i];
            let old = state[i];
            task[old].apply(&mut room, 1);
            let noise = if rng.unit() < 0.12 { 3 } else { 1 };
            let k = (0..task.len()).filter(|&j| j != old).min_by_key(|&j| {
                (
                    task[j].damage(&room) * 10 + rng.index(noise * 10) as i64,
                    rng.next(),
                )
            })?;
            task[k].apply(&mut room, -1);
            tabu[i] = step + 3;
            state[i] = k;
        }
        None
    }
}
impl Choice {
    fn apply(&self, room: &mut [i32], sign: i32) {
        for &(r, w) in &self.load {
            room[r] += sign * w;
        }
    }
    fn damage(&self, room: &[i32]) -> i64 {
        self.load
            .iter()
            .map(|&(r, w)| i64::from((w - room[r].max(0)).max(0)))
            .sum()
    }
    fn new(set: Vec<usize>, use_by: &[Vec<(usize, i32)>]) -> Self {
        let mut load: Vec<(usize, i32)> = vec![];
        for &j in &set {
            for &(r, w) in &use_by[j] {
                if let Some((_, v)) = load.iter_mut().find(|(i, _)| *i == r) {
                    *v += w;
                } else {
                    load.push((r, w))
                }
            }
        }
        Self { set, load }
    }
}

struct Layer {
    primary: Vec<bool>,
    event: Vec<bool>,
    allocation: Packing,
    // (selector, occupied resource, alternatives)
    links: Vec<(usize, usize, Vec<usize>)>,
    events: Vec<(usize, Vec<usize>)>,
}

impl Layer {
    fn read(lp: &LinearProgram) -> Option<Self> {
        let n = lp.num_vars;
        valid(
            n <= 50000
                && lp.num_cons <= 50000
                && lp.row_val.len() <= 500000
                && lp.is_int.iter().all(|&b| b)
                && lp.lx.iter().all(|&v| v == 0.)
                && lp.ux.iter().all(|&v| v == 1.)
                && lp.lc.iter().filter(|&&v| v == -1.).count() >= 20
                && unique_columns(lp),
        )?;
        // In a sum of occupancies equal to k times a selector, each
        // occupied slot identifies the selector used by its product row.
        let mut owner = vec![None; n];
        let mut primary = vec![false; n];
        for i in 0..lp.num_cons {
            if lp.lc[i] != 0. || lp.uc[i] != 0. {
                continue;
            }
            let mut neg = row(lp, i).filter(|&(_, w)| w < 0.);
            let Some((j, _)) = neg.next() else { continue };
            if neg.next().is_some() {
                continue;
            }
            for (u, w) in row(lp, i) {
                if w == 1. {
                    owner[u] = Some(j);
                }
            }
        }
        let mut links = vec![];
        let mut event = vec![false; n];
        for i in 0..lp.num_cons {
            if lp.lc[i] != -1. {
                continue;
            }
            let (u, _) = row(lp, i).find(|&(_, a)| a == 1.)?;
            let j = owner[u]?;
            valid(row(lp, i).any(|t| t == (j, -1.)))?;
            primary[j] = true;
            let mut opts = vec![];
            for (k, w) in row(lp, i) {
                if k != u && k != j {
                    valid(w == -1.)?;
                    event[k] = true;
                    opts.push(k)
                }
            }
            valid(!opts.is_empty() && opts.len() <= 128)?;
            links.push((j, u, opts));
        }
        valid(links.iter().all(|&(_, u, _)| !event[u]))?;
        let mut events = vec![];
        let mut enroll = vec![];
        let mut paired = vec![None; n];
        let mut use_by = vec![vec![]; n];
        let mut caps = vec![];
        for i in 0..lp.num_cons {
            if lp.row_ptr[i] == lp.row_ptr[i + 1] {
                continue;
            }
            if lp.lc[i] == lp.uc[i]
                && (1. ..=16.).contains(&lp.lc[i])
                && row(lp, i).all(|(_, a)| a == 1.)
            {
                let vars: Vec<_> = row(lp, i).map(|(j, _)| j).collect();
                if vars.iter().all(|&j| event[j]) && vars.len() > 1 {
                    events.push((lp.lc[i] as usize, vars));
                } else if vars.iter().all(|&j| primary[j]) {
                    valid(vars.len() <= 32 && lp.lc[i] == 1.)?;
                    enroll.push(vars);
                }
            } else if row(lp, i).all(|(j, _)| primary[j]) {
                if lp.lc[i] == 0. && lp.row_ptr[i + 1] - lp.row_ptr[i] == 2 {
                    let mut cols = row(lp, i);
                    let (a, c) = cols.next()?;
                    let (b, _) = cols.next()?;
                    let (a, b) = if c > 0. { (a, b) } else { (b, a) };
                    paired[b] = Some(a);
                } else {
                    valid((0. ..=10000.).contains(&lp.uc[i]))?;
                    for (j, w) in row(lp, i) {
                        valid((1. ..=10000.).contains(&w))?;
                        use_by[j].push((caps.len(), w as i32));
                    }
                    caps.push(lp.uc[i] as i32);
                }
            }
        }
        valid(!events.is_empty() && !enroll.is_empty())?;
        let mut part = vec![None; n];
        for (i, vars) in enroll.iter().enumerate() {
            for &j in vars {
                valid(part[j].replace(i).is_none())?;
            }
        }
        let mut used = vec![false; enroll.len()];
        valid(use_by.iter().all(|l| l.len() <= 64))?;
        let mut allocation = Packing {
            tasks: vec![],
            caps,
        };
        // Combine an implication with the two exact-one constraints it
        // links before placing either task. Extra restrictions are only
        // search heuristics and are never used to infer infeasibility.
        for linked in [true, false] {
            for (i, vars) in enroll.iter().enumerate() {
                let parent = vars.iter().find_map(|&j| paired[j]);
                if used[i] || linked != parent.is_some() {
                    continue;
                }
                let mut choices = vec![];
                if let Some(a) = parent {
                    let k = part[a]?;
                    if !used[k] {
                        used[k] = true;
                        for &j in vars {
                            for &p in &enroll[k] {
                                if paired[j].is_none_or(|v| v == p) {
                                    choices.push(Choice::new(vec![j, p], &use_by));
                                }
                            }
                        }
                    }
                }
                if choices.is_empty() {
                    for &j in vars {
                        choices.push(Choice::new(vec![j], &use_by));
                    }
                }
                used[i] = true;
                allocation.add(choices, 1)?;
            }
        }
        Some(Self {
            primary,
            event,
            allocation,
            links,
            events,
        })
    }
}

// The matrix, event bundles and room rows stay fixed when a penalty
// changes. Only product memberships depend on the current enrollment.
struct Resources {
    caps: Vec<i32>,
    batches: Vec<Vec<Vec<usize>>>,
    use_by: Vec<Vec<(usize, i32)>>,
    fixed: Vec<usize>,
    active: Vec<bool>,
}
impl Resources {
    fn new(lp: &LinearProgram, model: &Layer) -> Self {
        let mut use_by = vec![vec![]; lp.num_vars];
        let mut caps = vec![];
        let mut batches = vec![vec![]; lp.num_vars];
        for i in 0..lp.num_cons {
            if lp.uc[i] == 0.
                && lp.lc[i] == f64::NEG_INFINITY
                && lp.row_ptr[i + 1] - lp.row_ptr[i] <= 13
                && row(lp, i).any(|(_, w)| w <= -2.)
            {
                let set: Vec<_> = row(lp, i)
                    .filter(|&(j, a)| model.event[j] && a == 1.)
                    .map(|(j, _)| j)
                    .collect();
                if let Some(&j) = set.first() {
                    batches[j].push(set)
                }
            }
            if (1. ..=1000.).contains(&lp.uc[i])
                && lp.lc[i] != lp.uc[i]
                && row(lp, i).all(|(_, w)| w == 1.)
            {
                for (j, _) in row(lp, i) {
                    use_by[j].push((caps.len(), 1));
                }
                caps.push(lp.uc[i] as i32);
            }
        }
        for i in 0..lp.num_cons {
            if lp.lc[i] != 0. || lp.uc[i] != 0. {
                continue;
            }
            if !row(lp, i).any(|(j, w)| w == 1. && !model.event[j]) {
                continue;
            }
            let mut added = false;
            for (v, w) in row(lp, i) {
                if model.event[v] && w == -1. {
                    use_by[v].push((caps.len(), 1));
                    added = true;
                }
            }
            if added {
                caps.push(1);
            }
        }
        let fixed = use_by.iter().map(Vec::len).collect();
        Self {
            caps,
            batches,
            use_by,
            fixed,
            active: vec![],
        }
    }
    fn schedule(&mut self, model: &Layer, x: &[f64], hi: &[f64]) -> Option<Packing> {
        let use_by = &mut self.use_by;
        let batches = &self.batches;
        if self.active.len() != model.links.len()
            || model
                .links
                .iter()
                .enumerate()
                .any(|(k, &(j, _, _))| self.active[k] != (x[j] == 1.))
        {
            self.active.clear();
            for (list, &n) in use_by.iter_mut().zip(&self.fixed) {
                list.truncate(n);
            }
            for (j, u, vars) in &model.links {
                if x[*j] == 1. {
                    let extra = use_by[*u].clone();
                    for &v in vars {
                        valid(use_by[v].len() + extra.len() <= 128)?;
                        use_by[v].extend_from_slice(&extra);
                    }
                }
                // Record a membership only after all its incidences
                // have been installed, including on the last link.
                self.active.push(x[*j] == 1.);
            }
        }
        let mut remaining = 100_000usize;
        let mut pack = Packing {
            tasks: vec![],
            caps: self.caps.clone(),
        };
        for (count, cols) in &model.events {
            let forced: Vec<_> = cols.iter().copied().filter(|&j| x[j] == 1.).collect();
            if !forced.is_empty() {
                pack.add(vec![Choice::new(forced.clone(), use_by)], 1)?;
            }
            let n = count.checked_sub(forced.len())?;
            if n == 0 {
                continue;
            }
            let mut choices = vec![];
            if n > 1 {
                for group in cols.iter().flat_map(|&j| &batches[j]) {
                    if group.len() < n {
                        continue;
                    }
                    remaining = remaining.checked_sub(1usize << group.len())?;
                    for bits in 0..1usize << group.len() {
                        if bits.count_ones() as usize != n {
                            continue;
                        }
                        let set: Vec<_> = group
                            .iter()
                            .enumerate()
                            .filter(|(p, _)| bits >> p & 1 == 1)
                            .map(|(_, &j)| j)
                            .collect();
                        if set.iter().all(|&j| hi[j] > 0.) {
                            choices.push(Choice::new(set, use_by));
                        }
                    }
                }
            }
            if choices.is_empty() {
                let items = cols
                    .iter()
                    .copied()
                    .filter(|&j| hi[j] > x[j])
                    .map(|j| Choice::new(vec![j], use_by))
                    .collect();
                pack.add(items, n)?;
            } else {
                pack.add(choices, 1)?;
            }
        }
        Some(pack)
    }
}

// A fee can depend on a count of distinct occupied slots or days.
// Count an indicator only on its zero-to-one transition.
struct Fees {
    signals: Vec<Vec<usize>>,
    terms: Vec<Vec<usize>>,
    costs: Vec<(i32, i32, i32)>,
}
impl Fees {
    fn read(lp: &LinearProgram, event: &[bool]) -> Option<Self> {
        let mut signals = vec![vec![]; lp.num_vars];
        let mut parent = vec![vec![]; lp.num_vars];
        let mut terms = vec![vec![]; lp.num_vars];
        let mut costs = vec![];
        for i in 0..lp.num_cons {
            if lp.lc[i] == 0. && lp.uc[i] == 0. {
                if let Some((y, _)) = row(lp, i).find(|&(j, w)| !event[j] && w == 1.) {
                    for (j, w) in row(lp, i) {
                        if event[j] && w == -1. {
                            signals[j].push(y);
                        }
                    }
                }
            } else if lp.uc[i] == 0.
                && let Some((y, _)) = row(lp, i).find(|&(_, w)| w < -1.)
            {
                for (j, w) in row(lp, i) {
                    if !event[j] && w == 1. {
                        parent[j].push(y);
                    }
                }
            }
            if let Some((p, w)) = row(lp, i).find(|&(j, _)| lp.c[j] > 0.) {
                let (rhs, sign) = if w == -1. && lp.uc[i] >= 0. && lp.uc[i] <= 128. {
                    (lp.uc[i] as i32, 1)
                } else if w == 1. && lp.lc[i] == 1. {
                    (-1, -1)
                } else {
                    continue;
                };
                for (j, a) in row(lp, i) {
                    if j != p && a == 1. {
                        terms[j].push(costs.len())
                    }
                }
                valid((1. ..=10000.).contains(&lp.c[p]) && lp.c[p].fract() == 0.)?;
                costs.push((rhs, sign, lp.c[p] as i32));
            }
        }
        for list in &mut signals {
            for k in 0..list.len() {
                valid(list.len() + parent[list[k]].len() <= 128)?;
                list.extend_from_slice(&parent[list[k]]);
            }
        }
        valid(!costs.is_empty() && terms.iter().map(Vec::len).sum::<usize>() <= 100000)?;
        Some(Self {
            signals,
            terms,
            costs,
        })
    }
}

struct Energy<'a> {
    fees: &'a Fees,
    room: Vec<i32>,
    active: Vec<i32>,
    balance: Vec<i32>,
    hard: i32,
    price: i32,
    score: i32,
}
impl Energy<'_> {
    fn apply(&mut self, choice: &Choice, d: i32, cycle: Cycle) {
        for &(r, v) in &choice.load {
            let s = &mut self.room[r];
            let old = (*s).min(0);
            *s -= d * v;
            self.hard += old - (*s).min(0);
        }
        for &j in &choice.set {
            for &y in &self.fees.signals[j] {
                self.active[y] += d;
                if self.active[y] != i32::from(d == 1) {
                    continue;
                }
                for &r in &self.fees.terms[y] {
                    let b = &mut self.balance[r];
                    let (_, sign, w) = self.fees.costs[r];
                    let old = (*b).min(0);
                    *b -= d * sign;
                    let change = old - (*b).min(0);
                    self.price += change * w.min(cycle.cap());
                    self.score += change * w;
                }
            }
        }
    }
}
// A short, cooler search favors small improvements. A longer cycle
// lets a different enrollment cross a higher barrier. The capped price
// affects acceptance only. Retain solutions using the actual weights.
#[derive(Clone, Copy)]
enum Cycle {
    Short,
    Long,
}
impl Cycle {
    fn cap(self) -> i32 {
        match self {
            Self::Short => 2,
            Self::Long => 3,
        }
    }
    fn length(self) -> usize {
        match self {
            Self::Short => 150000,
            Self::Long => 300000,
        }
    }
}
impl Packing {
    fn anneal(&self, fees: &Fees, rng: &mut Rng, end: Instant, cycle: Cycle) -> Option<Vec<usize>> {
        let mut e = Energy {
            fees,
            room: self.caps.clone(),
            active: vec![0; fees.signals.len()],
            balance: fees.costs.iter().map(|t| t.0).collect(),
            hard: 0,
            price: 0,
            score: 0,
        };
        for &(b, _, w) in &fees.costs {
            if b < 0 {
                e.price += w.min(cycle.cap());
                e.score += w;
            }
        }
        let mut state = vec![];
        for task in &self.tasks {
            let j = rng.index(task.len());
            state.push(j);
            e.apply(&task[j], 1, cycle);
        }
        let mut best = i32::MAX;
        let mut answer = None;
        let mut temp = 5.;
        let mut hard = 5;
        let length = cycle.length();
        for t in 0..4 * length {
            if t % 1024 == 0 {
                if Instant::now() >= end {
                    break;
                }
                let stage = (t % length) as f64 / length as f64;
                (temp, hard) = match cycle {
                    Cycle::Short => (
                        if t < length {
                            1.5 * 0.09f64.powf(stage)
                        } else {
                            0.77 * 0.15f64.powf(stage)
                        },
                        if stage > 0.88 { 16 } else { 3 },
                    ),
                    Cycle::Long => (
                        if t < length {
                            4. * 0.04f64.powf(stage)
                        } else {
                            1.6 * 0.1f64.powf(stage)
                        },
                        if stage > 0.8 { 20 } else { 5 },
                    ),
                };
            }
            let i = rng.index(state.len());
            let g = &self.tasks[i];
            let a = state[i];
            let b = rng.index(g.len());
            if a == b {
                continue;
            }
            let old = e.hard * hard + e.price;
            e.apply(&g[a], -1, cycle);
            e.apply(&g[b], 1, cycle);
            let delta = e.hard * hard + e.price - old;
            if delta > 0 && rng.unit() >= (-(delta as f64) / temp).exp() {
                e.apply(&g[b], -1, cycle);
                e.apply(&g[a], 1, cycle);
            } else {
                state[i] = b;
                if e.hard == 0 && e.score < best {
                    best = e.score;
                    answer = Some(state.clone());
                    if best == 0 {
                        break;
                    }
                }
            }
        }
        answer.map(|state| {
            self.tasks
                .iter()
                .zip(state)
                .flat_map(|(g, j)| g[j].set.iter().copied())
                .collect()
        })
    }
}

// Stable incidence order for schedules. Names only break ties between
// structurally similar variables. No part of a name is interpreted.
fn order(lp: &LinearProgram) -> (LinearProgram, Vec<usize>) {
    let mut columns: Vec<_> = (0..lp.num_vars).collect();
    columns.sort_by_key(|&j| {
        (
            lp.col_ptr[j + 1] - lp.col_ptr[j],
            lp.c[j].to_bits(),
            lp.var_names.get(j),
        )
    });
    let mut inverse = vec![0; lp.num_vars];
    for (k, &j) in columns.iter().enumerate() {
        inverse[j] = k;
    }
    let mut rows: Vec<_> = (0..lp.num_cons)
        .map(|i| {
            let mut list: Vec<_> = row(lp, i).map(|(j, w)| (inverse[j], w.to_bits())).collect();
            list.sort_unstable();
            (lp.lc[i].to_bits(), lp.uc[i].to_bits(), list)
        })
        .collect();
    rows.sort_unstable();
    let triplets = rows
        .iter()
        .enumerate()
        .flat_map(|(i, (_, _, r))| r.iter().map(move |&(j, v)| (i, j, f64::from_bits(v))))
        .collect();
    let ordered = LinearProgram::from_triplets(
        lp.num_vars,
        lp.num_cons,
        lp.c0,
        columns.iter().map(|&j| lp.c[j]).collect(),
        lp.lx.clone(),
        lp.ux.clone(),
        rows.iter().map(|r| f64::from_bits(r.0)).collect(),
        rows.iter().map(|r| f64::from_bits(r.1)).collect(),
        lp.is_int.clone(),
        columns
            .iter()
            .filter_map(|&j| lp.var_names.get(j).cloned())
            .collect(),
        triplets,
    );
    (ordered, columns)
}

pub(super) fn build(orig: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<Vec<f64>> {
    let model = Layer::read(orig)?;
    valid(Instant::now() < end)?;
    let (lp, columns) = order(orig);
    let now = Instant::now();
    let until = now + end.saturating_duration_since(now) / 2;
    let mut best = None;
    let mut score = f64::INFINITY;
    if let Some(ordered) = Layer::read(&lp)
        && let Some(sol) = solve(&lp, &ordered, &mut Rng(rng.0), until, Cycle::Short)
    {
        let mut x = vec![0.; orig.num_vars];
        for (&j, v) in columns.iter().zip(sol) {
            x[j] = v;
        }
        let (err, z) = eval_primal(orig, &x);
        if err <= 1e-7 {
            score = z;
            best = Some(x);
        }
    }
    if score > 0.
        && Instant::now() < end
        && let Some(x) = solve(orig, &model, rng, end, Cycle::Long)
        && eval_primal(orig, &x).1 < score
    {
        best = Some(x);
    }
    best
}
fn solve(
    lp: &LinearProgram,
    model: &Layer,
    rng: &mut Rng,
    end: Instant,
    cycle: Cycle,
) -> Option<Vec<f64>> {
    let mut resources = Resources::new(lp, model);
    let fees = Fees::read(lp, &model.event)?;
    let mut best = None;
    let mut score = f64::INFINITY;
    while Instant::now() < end {
        let Some(assign) = model.allocation.place(rng, end, 5000) else {
            continue;
        };
        let mut lo = lp.lx.clone();
        let mut hi = lp.ux.clone();
        for (j, &p) in model.primary.iter().enumerate() {
            if p {
                hi[j] = 0.;
            }
        }
        for j in assign {
            lo[j] = 1.;
            hi[j] = 1.;
        }
        if !fbbt(lp, &mut lo, &mut hi) {
            continue;
        }
        let Some(pack) = resources.schedule(model, &lo, &hi) else {
            continue;
        };
        let Some(point) = pack.anneal(&fees, rng, end, cycle) else {
            continue;
        };
        for (j, &p) in model.event.iter().enumerate() {
            if p {
                hi[j] = lo[j];
            }
        }
        for j in point {
            lo[j] = 1.;
            hi[j] = 1.;
        }
        if !fbbt(lp, &mut lo, &mut hi) {
            continue;
        }
        let (err, z) = eval_primal(lp, &lo);
        if err <= 1e-7 && z < score {
            score = z;
            best = Some(lo);
            if z == 0.
                || matches!(cycle, Cycle::Short)
                    && z <= fees.costs.iter().map(|t| t.2).min().unwrap() as f64 * 2.
            {
                break;
            }
        }
    }
    best
}
#[test]
fn combine_shared_loads_and_repair_a_displaced_task() {
    let loads = vec![vec![(0, 1)], vec![(0, 1)], vec![(1, 1)]];
    let mut packing = Packing {
        tasks: vec![],
        caps: vec![1, 1],
    };
    packing
        .add(
            vec![
                Choice::new(vec![0, 1], &loads),
                Choice::new(vec![0], &loads),
            ],
            1,
        )
        .unwrap();
    assert_eq!(packing.tasks[0].len(), 1);
    packing
        .add(
            vec![Choice::new(vec![1], &loads), Choice::new(vec![2], &loads)],
            1,
        )
        .unwrap();
    let end = Instant::now() + std::time::Duration::from_secs(1);
    assert_eq!(packing.place(&mut Rng(0), end, 50), Some(vec![0, 2]));
    assert!(
        packing
            .add(vec![Choice::new(vec![0, 1], &loads)], 1)
            .is_none()
    );
}

#[test]
fn shared_signals_pay_once_and_undo_exactly() {
    let fees = Fees {
        signals: vec![vec![2], vec![2], vec![]],
        terms: vec![vec![], vec![], vec![0, 1]],
        costs: vec![(0, 1, 10), (-1, -1, 3)],
    };
    let mut e = Energy {
        fees: &fees,
        room: vec![1],
        active: vec![0; 3],
        balance: vec![0, -1],
        hard: 0,
        price: 2,
        score: 3,
    };
    let loads = vec![vec![(0, 1)], vec![(0, 1)]];
    for (j, d, expected) in [
        (0, 1, (0, 2, 10)),
        (1, 1, (1, 2, 10)),
        (0, -1, (0, 2, 10)),
        (1, -1, (0, 2, 3)),
    ] {
        e.apply(&Choice::new(vec![j], &loads), d, Cycle::Short);
        assert_eq!((e.hard, e.price, e.score), expected);
    }
    assert_eq!(e.room, [1]);
    assert_eq!(e.balance, [0, -1]);
    assert_eq!(e.active, [0; 3]);
}
