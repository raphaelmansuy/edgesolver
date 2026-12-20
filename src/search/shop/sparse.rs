//! Ruin and recreate in the precedence DAG. Unscheduled operations stay on
//! their job chains. Only their machine arcs are detached. No pair matrix.
use super::*;

pub(super) struct Sparse {
    draft: Schedule,
    first: Vec<usize>,
    active: Vec<usize>,
    stack: Vec<usize>,
    seen: Vec<usize>,
    epoch: usize,
    weight: [f64; 5],
    size: [usize; 5],
    rounds: usize,
    rng: Rng,
}

impl Sparse {
    pub(super) fn new(shop: &Shop, seed: u64) -> Self {
        let n = shop.tasks.len();
        Self {
            draft: Schedule::new(n),
            first: vec![NIL; shop.by_machine.len()],
            active: Vec::new(),
            stack: Vec::new(),
            seen: vec![0; n],
            epoch: 0,
            weight: [1.; 5],
            size: [12, 16, 12, 20, 12],
            rounds: 0,
            rng: Rng(seed),
        }
    }
    fn choose(&mut self) -> usize {
        let mut arm = self.rounds % 5;
        self.rounds += 1;
        if self.rounds > 5 && self.rng.index(5) != 0 {
            let mut hit = self.rng.unit() * self.weight.iter().sum::<f64>();
            for (a, &w) in self.weight.iter().enumerate() {
                hit -= w;
                if hit <= 0. {
                    arm = a;
                    break;
                }
            }
        }
        arm
    }

    fn destroy(&mut self, t: &[Task], plan: &Schedule, cost: u32, arm: usize) {
        let limit = self.size[arm].min(t.len());
        self.active.clear();
        self.epoch += 1;
        let mut pivot = 0;
        let mut count = 0;
        for (i, item) in t.iter().enumerate() {
            if plan.before[i] == NIL {
                self.first[item.machine] = i
            }
            if plan.finish[i] + (plan.tail[i] - item.duration) == cost {
                count += 1;
                if self.rng.index(count) == 0 {
                    pivot = i
                }
            }
        }
        let mut push = |i: usize| {
            if i != NIL && self.seen[i] != self.epoch && self.active.len() < limit {
                self.seen[i] = self.epoch;
                self.active.push(i);
            }
        };
        push(pivot);
        // Cross a critical machine boundary, then explore either side.
        push(plan.before[pivot]);
        push(plan.after[pivot]);
        let (mut a, mut b) = (pivot, pivot);
        for _ in 0..limit {
            match arm {
                0 => {
                    // contiguous machine window
                    if a != NIL {
                        a = plan.before[a];
                        push(a)
                    }
                    if b != NIL {
                        b = plan.after[b];
                        push(b)
                    }
                }
                1 => {
                    // job and its competing operations
                    if a != NIL {
                        push(plan.before[a]);
                        push(plan.after[a]);
                        a = t[a].prev;
                        push(a)
                    }
                    if b != NIL {
                        push(plan.before[b]);
                        push(plan.after[b]);
                        b = t[b].next;
                        push(b)
                    }
                }
                2 => {
                    // critical path with adjacent competitors
                    if a == NIL {
                        break;
                    }
                    let p = plan.before[a];
                    let q = t[a].prev;
                    push(p);
                    push(q);
                    a = if at(&plan.finish, p) > at(&plan.finish, q) {
                        p
                    } else {
                        q
                    };
                }
                3 | 4 => {
                    // low slack or a time slice around the critical operation
                    let mut best = usize::MAX;
                    let mut pick = pivot;
                    for _ in 0..8 {
                        let i = self.rng.index(t.len());
                        let dist = if arm == 3 {
                            cost - plan.finish[i] - (plan.tail[i] - t[i].duration)
                        } else {
                            plan.finish[i].abs_diff(plan.finish[pivot])
                        };
                        if (dist as usize) < best {
                            best = dist as usize;
                            pick = i
                        }
                    }
                    push(pick);
                }
                _ => unreachable!(),
            }
        }
        self.rng.shuffle(&mut self.active);
        self.draft.before.copy_from_slice(&plan.before);
        self.draft.after.copy_from_slice(&plan.after);
        for &i in &self.active {
            let (p, q) = (self.draft.before[i], self.draft.after[i]);
            if p == NIL {
                self.first[t[i].machine] = q
            }
            self.draft.link(p, q);
            self.draft.before[i] = NIL;
            self.draft.after[i] = NIL;
        }
    }

    // The immediate predecessor and successor on the job remain fixed. A
    // gap (left,right) introduces a cycle iff left is reachable from the job
    // successor or right reaches the job predecessor. Mark both cones once.
    fn mark<const BACK: bool>(&mut self, t: &[Task], root: usize) {
        if root == NIL {
            return;
        }
        self.stack.push(root);
        while let Some(i) = self.stack.pop() {
            if self.seen[i] == self.epoch {
                continue;
            }
            self.seen[i] = self.epoch;
            let pair = if BACK {
                [t[i].prev, self.draft.before[i]]
            } else {
                [t[i].next, self.draft.after[i]]
            };
            for j in pair {
                if j != NIL {
                    self.stack.push(j)
                }
            }
        }
    }
    fn recreate(&mut self, t: &[Task], run: &mut Run<'_>) -> Option<u32> {
        self.draft.evaluate(t)?;
        for k in 0..self.active.len() {
            let i = self.active[k];
            let task = t[i];
            let m = task.machine;
            let release = at(&self.draft.finish, task.prev);
            let tail = at(&self.draft.tail, task.next);
            self.epoch += 1;
            self.mark::<true>(t, task.prev);
            self.epoch += 1;
            self.mark::<false>(t, task.next);
            let mut best = (u32::MAX, u32::MAX);
            let mut chosen = None;
            let (mut left, mut right) = (NIL, self.first[m]);
            let mut ties = 0;
            loop {
                if left != NIL && self.seen[left] == self.epoch {
                    break;
                }
                if right == NIL || self.seen[right] != self.epoch - 1 {
                    if run.probes + 1 >= run.opt.iterations || run.done() {
                        return None;
                    }
                    run.probes += 1;
                    let head = at(&self.draft.finish, left);
                    let back = at(&self.draft.tail, right);
                    let score = head.max(release) + task.duration + back.max(tail);
                    let rank = (
                        score,
                        release.saturating_sub(head) + tail.saturating_sub(back),
                    );
                    if rank < best {
                        best = rank;
                        ties = 0
                    }
                    if rank == best {
                        ties += 1;
                        if self.rng.index(ties) == 0 {
                            chosen = Some((left, right))
                        }
                    }
                }
                if right == NIL {
                    break;
                }
                left = right;
                right = self.draft.after[right];
            }
            let (left, right) = chosen?;
            if left == NIL {
                self.first[m] = i
            }
            self.draft.link(left, i);
            self.draft.link(i, right);
            run.visits += self.draft.repair::<false>(t, [i, right, NIL])
                + self.draft.repair::<true>(t, [i, left, NIL]);
        }
        self.draft.evaluate(t).map(|x| x.0)
    }
    pub(super) fn attempt(
        &mut self,
        shop: &Shop,
        plan: &mut Schedule,
        run: &mut Run<'_>,
    ) -> Result<()> {
        let t = &shop.tasks;
        let cost = plan.evaluate(t).ok_or("invalid sparse guide")?.0;
        let arm = self.choose();
        self.destroy(t, plan, cost, arm);
        run.repairs += 1;
        let Some(new) = self.recreate(t, run) else {
            return Ok(());
        };
        let reward = if new < cost {
            8.
        } else if new == cost {
            1.
        } else {
            0.15
        };
        self.weight[arm] = self.weight[arm] * 0.85 + reward * 0.15;
        let size = &mut self.size[arm];
        if new <= cost {
            *size = (*size + 2).min(64)
        } else {
            *size = size.saturating_sub(1).max(4)
        }
        // An occasional uphill restart can escape an otherwise frozen block.
        // The verified elite remains untouched.
        if new <= cost || (new - cost <= cost / 40 && self.rounds.is_multiple_of(4)) {
            std::mem::swap(plan, &mut self.draft)
        }
        Ok(())
    }
}

#[test]
fn sparse_roundtrips_and_cancellation() {
    for width in [33, 64, 65, 100, 129, 257, 1025] {
        let shop = super::tests::generate(&mut Rng(139), width, 3, true);
        let t = &shop.tasks;
        let mut plan = Schedule::new(t.len());
        for ids in &shop.by_machine {
            for w in ids.windows(2) {
                plan.link(w[0], w[1]);
            }
        }
        let mut spare = Sparse::new(&shop, 9);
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
        let initial = plan.evaluate(t).unwrap().0;
        let mut improved = false;
        for _ in 0..20 {
            spare.attempt(&shop, &mut plan, &mut run).unwrap();
            let old = (plan.finish.clone(), plan.tail.clone());
            improved |= plan.evaluate(t).unwrap().0 < initial;
            assert_eq!(old, (plan.finish.clone(), plan.tail.clone()));
            for (m, ids) in shop.by_machine.iter().enumerate() {
                let mut prev = NIL;
                let mut i = *ids.iter().find(|&&i| plan.before[i] == NIL).unwrap();
                for _ in 0..width {
                    assert_eq!(t[i].machine, m);
                    assert_eq!(plan.before[i], prev);
                    prev = i;
                    i = plan.after[i];
                }
                assert_eq!(i, NIL);
            }
        }
        assert!(improved);
        assert_eq!((run.nodes, run.bound, run.repairs), (0, None, 20));
        assert!(spare.weight.iter().all(|&w| w != 1.));
        let small = Options {
            iterations: run.probes + 2,
            ..Default::default()
        };
        run.opt = &small;
        let old = (plan.before.clone(), plan.after.clone());
        spare.attempt(&shop, &mut plan, &mut run).unwrap();
        assert_eq!(old, (plan.before, plan.after));
        assert_eq!(run.probes, small.iterations - 1);
    }
}
