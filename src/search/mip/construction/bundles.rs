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

    fn place(
        &self,
        warm: Option<&[f64]>,
        rng: &mut Rng,
        end: Instant,
        iters: usize,
    ) -> Option<Vec<usize>> {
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
                    let j = (0..g.len()).min_by_key(|&j| {
                        (
                            g[j].damage(&room),
                            step == 0 && warm.is_some_and(|x| g[j].set.iter().any(|&v| x[v] == 0.)),
                            rng.next(),
                        )
                    })?;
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

    fn schedule(&self, lp: &LinearProgram, x: &[f64], hi: &[f64]) -> Option<Packing> {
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
                    .filter(|&(j, a)| self.event[j] && a == 1.)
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
            if !row(lp, i).any(|(j, w)| w == 1. && !self.event[j]) {
                continue;
            }
            let mut added = false;
            for (v, w) in row(lp, i) {
                if self.event[v] && w == -1. {
                    use_by[v].push((caps.len(), 1));
                    added = true;
                }
            }
            if added {
                caps.push(1);
            }
        }
        for (j, u, vars) in &self.links {
            if x[*j] == 1. {
                let extra = use_by[*u].clone();
                for &v in vars {
                    valid(use_by[v].len() + extra.len() <= 128)?;
                    use_by[v].extend_from_slice(&extra);
                }
            }
        }
        let mut remaining = 100_000usize;
        let mut pack = Packing {
            tasks: vec![],
            caps,
        };
        for (count, cols) in &self.events {
            let forced: Vec<_> = cols.iter().copied().filter(|&j| x[j] == 1.).collect();
            if !forced.is_empty() {
                pack.add(vec![Choice::new(forced.clone(), &use_by)], 1)?;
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
                            choices.push(Choice::new(set, &use_by));
                        }
                    }
                }
            }
            if choices.is_empty() {
                let items = cols
                    .iter()
                    .copied()
                    .filter(|&j| hi[j] > x[j])
                    .map(|j| Choice::new(vec![j], &use_by))
                    .collect();
                pack.add(items, n)?;
            } else {
                pack.add(choices, 1)?;
            }
        }
        Some(pack)
    }
}

pub(super) fn build(lp: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<Vec<f64>> {
    let model = Layer::read(lp)?;
    let mut calendars = vec![];
    for i in 0..lp.num_cons {
        if lp.uc[i] >= 1.
            && lp.uc[i].is_finite()
            && let Some((fee, _)) = row(lp, i).find(|&(j, a)| a == -1. && lp.c[j] > 0.)
        {
            let days: Vec<_> = row(lp, i)
                .filter(|&(_, a)| a == 1.)
                .map(|(j, _)| j)
                .collect();
            if days.len() as f64 == lp.uc[i] + 1. {
                calendars.push((fee, days));
            }
        }
    }
    let unit =
        lp.c.iter()
            .copied()
            .filter(|&c| c > 0.)
            .fold(f64::INFINITY, f64::min);
    let mut best: Option<Vec<f64>> = None;
    let mut score = f64::INFINITY;
    while Instant::now() < end {
        let warm = best.as_deref().filter(|_| rng.unit() < 0.93);
        let mut lo = lp.lx.clone();
        let mut hi = lp.ux.clone();
        for (j, &p) in model.primary.iter().enumerate() {
            if p {
                hi[j] = 0.;
            }
        }
        if let Some(old) = warm {
            for (j, &p) in model.primary.iter().enumerate() {
                if p {
                    hi[j] = old[j];
                    lo[j] = old[j];
                }
            }
            let Some(target) = (0..lp.num_vars)
                .filter(|&j| old[j] > 0. && lp.c[j] > 0.)
                .max_by_key(|&j| (lp.c[j] * (0.05 + rng.unit())) as u64)
            else {
                break;
            };
            let floor = lp.c[target];
            for (j, &c) in lp.c.iter().enumerate() {
                // Remove one paid violation. Allow a fraction of peer
                // penalties to move at the cheaper levels to escape ties.
                if j == target
                    || (old[j] == 0.
                        && (c > floor
                            || (c == floor && (floor >= 100. * unit || rng.unit() < 0.6))))
                {
                    hi[j] = 0.;
                }
            }
            for (fee, days) in &calendars {
                if hi[*fee] == 0.
                    && let Some(&j) = days.iter().min_by_key(|&&j| (old[j] != 0., rng.next()))
                {
                    hi[j] = 0.;
                }
            }
        } else {
            let Some(assign) = model.allocation.place(None, rng, end, 5000) else {
                continue;
            };
            for j in assign {
                lo[j] = 1.;
                hi[j] = 1.;
            }
        }
        if !fbbt(lp, &mut lo, &mut hi) {
            continue;
        }
        let Some(pack) = model.schedule(lp, &lo, &hi) else {
            continue;
        };
        let Some(point) = pack.place(warm, rng, end, if warm.is_some() { 1600 } else { 15000 })
        else {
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
    assert_eq!(
        packing.place(Some(&[1., 1., 0.]), &mut Rng(0), end, 50),
        Some(vec![0, 2])
    );
    assert!(
        packing
            .add(vec![Choice::new(vec![0, 1], &loads)], 1)
            .is_none()
    );
}
