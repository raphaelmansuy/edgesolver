//! Bias a restart toward the endpoints of an overloaded machine.
//! The order here is a heuristic, never a premise of a global exclusion.
use super::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Start {
    Forward,
    Backward,
    Tail,
    Head,
    Own,
    Peer,
}
use Start::*;

pub(super) struct Policy {
    priority: Vec<usize>,
    release: Vec<u32>,
    round: usize,
    role: usize,
    stalled: usize,
    best: u32,
    patience: usize,
    rng: Rng,
    row: Vec<usize>,
    ends: Vec<usize>,
    mark: Vec<bool>,
    suffix: Vec<usize>,
    pub(super) locked: Vec<bool>,
}

impl Policy {
    pub(super) fn new(shop: &Shop, remaining: &[u32], worker: usize, seed: u64) -> Self {
        let t = &shop.tasks;
        let n = t.len();
        let mut release = vec![0; n];
        for (root, task) in t.iter().enumerate() {
            if task.prev != NIL {
                continue;
            }
            let mut j = root;
            while j != NIL {
                release[j] = remaining[root] - remaining[j];
                j = t[j].next;
            }
        }
        let mut priority: Vec<_> = (0..shop.by_machine.len()).collect();
        // A machine cannot finish earlier than its load plus the least
        // incoming and outgoing work. Include the cuts for omitting a
        // uniquely short head or tail, e.g. a single terminal operation.
        priority.sort_by_cached_key(|&m| {
            let mut load = 0u64;
            let mut head = [(u32::MAX, 0); 2];
            let mut tail = head;
            for &i in &shop.by_machine[m] {
                let p = t[i].duration;
                load += p as u64;
                for (pair, x) in [(&mut head, release[i]), (&mut tail, remaining[i] - p)] {
                    if x < pair[0].0 {
                        pair[1] = pair[0];
                        pair[0] = (x, p)
                    } else if x < pair[1].0 {
                        pair[1] = (x, p)
                    }
                }
            }
            let score = load
                + head[0].0 as u64
                + tail[0].0 as u64
                + [head, tail]
                    .into_iter()
                    .map(|a| (a[1].0 - a[0].0).saturating_sub(a[0].1))
                    .max()
                    .unwrap() as u64;
            std::cmp::Reverse(score)
        });
        Self {
            priority,
            release,
            role: worker % 4,
            round: 0,
            stalled: 0,
            best: u32::MAX,
            patience: 1500,
            rng: Rng(seed ^ 0x9e3779b97f4a7c15),
            row: vec![],
            ends: vec![NIL; shop.by_machine.len()],
            mark: vec![false; n],
            suffix: vec![],
            locked: vec![false; n],
        }
    }
    pub(super) fn next(&mut self, staged: bool) -> Start {
        self.locked.fill(false);
        let k = self.round;
        self.round += 1;
        // One worker keeps the original construction. Others try the time
        // reversal and complementary endpoints even on their first start.
        let cycle = if staged {
            [Forward, Forward, Own, Peer, Backward, Forward, Own, Peer]
        } else {
            match self.role {
                0 => [Forward, Tail, Peer, Peer, Backward, Head, Own, Peer],
                1 => [Backward, Peer, Head, Peer, Forward, Tail, Own, Peer],
                2 => [Tail, Tail, Tail, Peer, Head, Backward, Tail, Own],
                _ => [Head, Peer, Head, Peer, Tail, Forward, Head, Own],
            }
        };
        if self.stalled >= 3 && k % 4 != 1 {
            // Avoid synchronizing retries after workers meet at one elite.
            let choices = if staged {
                [Forward, Backward, Peer, Own]
            } else {
                [Head, Tail, Forward, Backward]
            };
            return choices[self.rng.index(4)];
        }
        cycle[k % cycle.len()]
    }
    pub(super) fn observe(&mut self, cost: u32) {
        if cost < self.best {
            self.best = cost;
            self.stalled = 0;
            self.patience = (self.patience + 400).min(4200);
        } else {
            self.stalled += 1;
            self.patience = (self.patience * 3 / 4).max(450);
        }
    }
    pub(super) fn head(&self, i: usize) -> u32 {
        self.release[i]
    }
    pub(super) fn limit(&self) -> usize {
        if self.stalled > 0 && self.stalled.is_multiple_of(6) {
            4000
        } else {
            self.patience
        }
    }

    // Grow a prefix and suffix independently. Split each job once,
    // so every edge joining the two sets points from front to back.
    pub(super) fn balanced(
        &mut self,
        shop: &Shop,
        plan: &mut Schedule,
        rem: &[u32],
        slots: &mut [usize],
        free: &mut [u32],
    ) {
        let ts = &shop.tasks;
        let front = &mut self.mark;
        slots.fill(NIL);
        for (i, t) in ts.iter().enumerate() {
            if t.prev != NIL {
                continue;
            }
            let mut j = i;
            while j != NIL && u64::from(self.release[j]) * 100 < u64::from(rem[i]) * 45 {
                front[j] = true;
                j = ts[j].next;
            }
        }
        self.ends.fill(NIL);
        for forward in [true, false] {
            let end = if forward {
                &mut self.ends[..]
            } else {
                &mut slots[..]
            };
            self.row.clear();
            free.fill(0);
            for (i, t) in ts.iter().enumerate() {
                if front[i] == forward && (if forward { t.prev } else { t.next }) == NIL {
                    self.row.push(i)
                }
            }
            while !self.row.is_empty() {
                let time = |i: usize| {
                    free[ts[i].machine].max(at(
                        &plan.finish,
                        if forward { ts[i].prev } else { ts[i].next },
                    ))
                };
                let (_, _, pos) = self
                    .row
                    .iter()
                    .enumerate()
                    .map(|(k, &i)| {
                        let priority = if forward {
                            rem[i]
                        } else {
                            self.release[i] + ts[i].duration
                        };
                        (time(i), std::cmp::Reverse(priority), k)
                    })
                    .min()
                    .unwrap();
                let i = self.row.swap_remove(pos);
                let m = ts[i].machine;
                let done = time(i) + ts[i].duration;
                plan.finish[i] = done;
                free[m] = done;
                if forward {
                    plan.link(end[m], i)
                } else {
                    plan.link(i, end[m])
                }
                end[m] = i;
                let j = if forward { ts[i].next } else { ts[i].prev };
                if j != NIL && front[j] == forward {
                    self.row.push(j)
                }
            }
        }
        front.fill(false);
        for (&a, &b) in self.ends.iter().zip(slots.iter()) {
            plan.link(a, b)
        }
    }
    // Work in reversed time to place a prefix. Move complete job cones to
    // the end in the chosen direction. Stable deletion leaves the remaining
    // DAG acyclic. Reappend whole paths in a common order on every machine.
    pub(super) fn order(
        &mut self,
        shop: &Shop,
        plan: &mut Schedule,
        remaining: &[u32],
        reverse: bool,
    ) {
        let tasks = &shop.tasks;
        let pick = if self.stalled >= 2 {
            self.rng.index(self.priority.len().min(3))
        } else {
            0
        };
        let m = self.priority[pick];
        self.row.clear();
        self.row.extend_from_slice(&shop.by_machine[m]);
        let key = |i: usize| {
            if reverse {
                self.release[i]
            } else {
                remaining[i] - tasks[i].duration
            }
        };
        self.row
            .sort_unstable_by_key(|&i| (key(i), std::cmp::Reverse(tasks[i].duration)));
        // In an uninterrupted suffix the job in position i has the work
        // of all later positions to absorb its tail. Include the most
        // restrictive position and vary the amount of neighboring work.
        let mut extra = 0;
        let mut boundary = 1;
        let mut covered = 0u32;
        for (k, &i) in self.row.iter().enumerate() {
            let delay = key(i).saturating_sub(covered);
            if delay > extra {
                extra = delay;
                boundary = k + 1;
            }
            covered += tasks[i].duration;
        }
        let depth = (boundary + self.rng.index(2)).min(self.row.len()).min(12);
        self.rng.shuffle(&mut self.row[..depth]);
        self.row[..depth].sort_by_key(|&i| key(i));
        self.suffix.clear();

        let (prev, next) = if reverse {
            (&mut plan.after, &mut plan.before)
        } else {
            (&mut plan.before, &mut plan.after)
        };
        for &i in self.row[..depth].iter().rev() {
            let mut j = i;
            while j != NIL && !self.mark[j] {
                self.mark[j] = true;
                self.suffix.push(j);
                j = if reverse {
                    tasks[j].prev
                } else {
                    tasks[j].next
                };
            }
        }
        // If a job visits a machine more than once, its selected path
        // can intersect another path. Preserve job order in the union.
        for &j in &self.suffix {
            let (p, q) = (prev[j], next[j]);
            if p != NIL {
                next[p] = q
            }
            if q != NIL {
                prev[q] = p
            }
            prev[j] = NIL;
            next[j] = NIL;
        }
        self.ends.fill(NIL);
        for (i, task) in tasks.iter().enumerate() {
            if next[i] == NIL && !self.mark[i] {
                self.ends[task.machine] = i
            }
        }
        for &i in &self.suffix {
            let incoming = if reverse {
                tasks[i].next
            } else {
                tasks[i].prev
            };
            if incoming != NIL && self.mark[incoming] {
                continue;
            }
            let mut j = i;
            while j != NIL {
                let machine = tasks[j].machine;
                let p = self.ends[machine];
                if p != NIL {
                    next[p] = j
                }
                prev[j] = p;
                self.ends[machine] = j;
                self.locked[j] = true;
                j = if reverse {
                    tasks[j].prev
                } else {
                    tasks[j].next
                };
            }
        }
        for &i in &self.suffix {
            self.mark[i] = false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::generate;
    use super::*;

    #[test]
    fn distinct_starts_and_adaptive_patience() {
        let shop = generate(&mut Rng(3), 40, 5, false);
        let rem = remaining_work(&shop);
        for (worker, mode) in [Forward, Backward, Tail, Head].into_iter().enumerate() {
            let mut p = Policy::new(&shop, &rem, worker, 15);
            assert_eq!(p.next(false), mode);
            assert_eq!(p.limit(), 1500);
            p.observe(400);
            assert_eq!(p.limit(), 1900);
            for _ in 0..5 {
                p.observe(401);
            }
            assert_eq!(p.limit(), 450);
            p.observe(400);
            assert_eq!(p.limit(), 4000);
            p.observe(399);
            assert_eq!(p.limit(), 850);
            for x in (1..30).rev() {
                p.observe(x);
            }
            assert_eq!(p.limit(), 4200);
            let mut staged = Policy::new(&shop, &rem, worker, 15);
            for _ in 0..40 {
                assert!(!matches!(staged.next(true), Head | Tail));
                staged.observe(100);
            }
        }
    }

    #[test]
    fn rank_by_required_delivery_and_reserve_last_two_slots() {
        let mut shop = generate(&mut Rng(1), 4, 2, false);
        shop.by_machine = vec![vec![1, 2, 4, 6], vec![0, 3, 5, 7]];
        for (i, task) in shop.tasks.iter_mut().enumerate() {
            task.machine = usize::from(shop.by_machine[1].contains(&i));
            task.duration = [1, 3, 10, 8, 10, 9, 10, 10][i];
        }
        let rem = remaining_work(&shop);
        let mut p = Policy::new(&shop, &rem, 2, 19);
        assert_eq!(p.priority[0], 0);
        let mut plan = Schedule::new(8);
        for row in &shop.by_machine {
            for w in row.windows(2) {
                plan.link(w[0], w[1]);
            }
        }
        assert!(plan.evaluate(&shop.tasks).is_some());
        p.order(&shop, &mut plan, &rem, false);
        assert_eq!((plan.after[2], plan.after[1]), (1, NIL));
        assert!(p.locked[2] && p.locked[3] && p.locked[1]);
        assert!(plan.evaluate(&shop.tasks).is_some());
        p.next(false);
        assert!(!p.locked.iter().any(|&v| v));
    }

    #[test]
    fn splice_and_rotate_keep_locked_paths_intact() {
        let opt = Options {
            iterations: 10_000_000,
            ..Default::default()
        };
        let mut run = Run {
            m: &Model::default(),
            opt: &opt,
            clock: Instant::now(),
            probes: 0,
            visits: 0,
            bound: None,
            nodes: 0,
            failures: 0,
            repairs: 0,
            starts: 0,
            best: vec![],
            x: vec![],
        };
        let mut moves = 0;
        for width in [33, 65, 100, 129] {
            let mut shop = generate(&mut Rng(37), width, 7, true);
            // Coalesce two machines so some selected paths intersect.
            if width == 65 {
                for i in shop.by_machine.pop().unwrap() {
                    shop.tasks[i].machine = 0;
                    shop.by_machine[0].push(i);
                }
            }
            let t = &shop.tasks;
            let rem = remaining_work(&shop);
            let mut plan = Schedule::new(t.len());
            let mut policy = Policy::new(&shop, &rem, 3, 7);
            let machines = shop.by_machine.len();
            policy.balanced(
                &shop,
                &mut plan,
                &rem,
                &mut vec![NIL; machines],
                &mut vec![0; machines],
            );
            plan.evaluate(t).unwrap();
            let mut local = Local {
                paths: None,
                policy: Some(policy),
                forbidden: vec![],
                narrow: false,
                extend: true,
                block: vec![],
                rng: Rng(29),
                terminals: t
                    .iter()
                    .enumerate()
                    .filter_map(|(i, task)| (task.next == NIL).then_some(i))
                    .collect(),
            };
            for reverse in [true, false, true, false] {
                let p = local.policy.as_mut().unwrap();
                p.next(false);
                p.order(&shop, &mut plan, &rem, reverse);
                p.observe(100);
                plan.evaluate(t).unwrap();
                let locked = |plan: &Schedule, p: &Policy| {
                    let mut result = Vec::new();
                    for (m, row) in shop.by_machine.iter().enumerate() {
                        let mut prev = NIL;
                        let mut i = *row.iter().find(|&&i| plan.before[i] == NIL).unwrap();
                        for k in 0..row.len() {
                            assert_eq!(t[i].machine, m);
                            assert_eq!(plan.before[i], prev);
                            if p.locked[i] {
                                result.push((m, k, i));
                            }
                            if prev != NIL && p.locked[prev] != p.locked[i] {
                                assert_eq!(p.locked[prev], reverse);
                            }
                            prev = i;
                            i = plan.after[i];
                        }
                        assert_eq!(i, NIL);
                    }
                    result
                };
                let frozen = locked(&plan, p);
                assert!(!frozen.is_empty());
                for step in 0..30 {
                    let (cost, i) = local.terminal(&plan);
                    let Some(mv) = local.choose(t, &plan, i, step, cost, &mut run) else {
                        break;
                    };
                    plan.insert(t, mv);
                    moves += 1;
                    let old = (plan.finish.clone(), plan.tail.clone());
                    plan.evaluate(t).unwrap();
                    assert_eq!(old, (plan.finish.clone(), plan.tail.clone()));
                    assert_eq!(frozen, locked(&plan, local.policy.as_ref().unwrap()));
                }
            }
        }
        assert!(moves > 100);
        assert_eq!((run.nodes, run.bound), (0, None));
    }
}
