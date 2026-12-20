//! Large shops use relaxation bounds and bounded root propagation.
//! Leave full verification to the common final result check.
use super::*;
mod delay;
mod wave;
use std::{cmp::Reverse, collections::BinaryHeap};

fn dispatch(shop: &Shop, plan: &mut Schedule, rem: &[u32], backward: bool, style: usize) {
    let tasks = &shop.tasks;
    // Heap entries are lower envelopes of completion times, one live
    // minimum per machine. Earlier arrivals can invalidate a queued key.
    let mut ready = BinaryHeap::new();
    let mut waiting = vec![Vec::new(); shop.by_machine.len()];
    let mut free = vec![0; waiting.len()];
    let mut last = vec![NIL; waiting.len()];
    let mut head = vec![0; if backward { tasks.len() } else { 0 }];
    let average = tasks.iter().map(|t| t.duration).sum::<u32>() as i64 / tasks.len() as i64;
    let wide = tasks.len() / waiting.len() >= waiting.len().saturating_mul(3);
    plan.before.fill(NIL);
    plan.after.fill(NIL);
    for (i, t) in tasks.iter().enumerate() {
        if backward && t.prev == NIL {
            let mut k = i;
            while k != NIL {
                head[k] = rem[i] - rem[k];
                k = tasks[k].next;
            }
        }
        if (if backward { t.next } else { t.prev }) == NIL {
            ready.push(Reverse((t.duration, t.machine)));
            waiting[t.machine].push((i, 0));
        }
    }
    let mut due = vec![u32::MAX; waiting.len()];
    for &Reverse((k, m)) in &ready {
        due[m] = due[m].min(k);
    }
    while let Some(Reverse((cut, m))) = ready.pop() {
        if due[m] != cut {
            continue;
        }
        due[m] = u32::MAX;
        let mut best = None;
        for (pos, &(i, r)) in waiting[m].iter().enumerate() {
            let p = tasks[i].duration;
            if r < cut || (r == cut && p == 0) {
                let work = if backward { head[i] + p } else { rem[i] };
                // Keep downstream machines supplied. Queue length, scaled
                // by mean processing time, approximates their pending work.
                let key = if wide && style > 0 {
                    let j = if backward {
                        tasks[i].prev
                    } else {
                        tasks[i].next
                    };
                    let pressure = if j == NIL {
                        0
                    } else {
                        waiting[tasks[j].machine].len() as i64
                    };
                    i64::from(work) * 10 - pressure * average * [0, 5, 9, 3][style]
                } else {
                    i64::from(work) - i64::from(p) * style as i64
                };
                best = best.max(Some((key, pos)));
            }
        }
        let (i, r) = waiting[m].swap_remove(best.unwrap().1);
        let end = free[m].max(r) + tasks[i].duration;
        free[m] = end;
        if backward {
            plan.link(i, last[m])
        } else {
            plan.link(last[m], i)
        }
        last[m] = i;
        if let Some(next) = waiting[m]
            .iter()
            .map(|&(j, r)| end.max(r) + tasks[j].duration)
            .min()
        {
            due[m] = next;
            ready.push(Reverse((next, m)));
        }
        let next = if backward {
            tasks[i].prev
        } else {
            tasks[i].next
        };
        if next != NIL {
            let l = tasks[next].machine;
            let cost = free[l].max(end) + tasks[next].duration;
            waiting[l].push((next, end));
            if cost < due[l] {
                due[l] = cost;
                ready.push(Reverse((cost, l)));
            }
        }
    }
}

struct Progress {
    best: u32,
    lower: u32,
    order: Elite,
    role: usize,
    scratch: Option<Schedule>,
}

impl Progress {
    fn consider(&mut self, cost: u32, plan: &Schedule) -> bool {
        if cost >= self.best {
            return false;
        }
        self.best = cost;
        self.order.save(plan);
        true
    }

    fn done(&self, run: &Run<'_>) -> bool {
        run.done()
            || self.best == self.lower
            || (self.best != u32::MAX && run.m.threshold.is_some_and(|x| self.best as f64 <= x))
    }

    fn restore(&self, plan: &mut Schedule, t: &[Task]) -> Result<()> {
        self.order.restore(plan);
        if plan.evaluate(t).map(|v| v.0) != Some(self.best) {
            return Err("invalid large schedule".into());
        }
        Ok(())
    }

    // Score against a frozen order, applying rotations only while the
    // crossed chain is intact. Only an acyclic batch can win.
    fn batch(
        &mut self,
        t: &[Task],
        plan: &mut Schedule,
        mut cost: u32,
        refine: bool,
        local: &mut Local,
        run: &mut Run<'_>,
    ) -> Result<()> {
        let mut candidate = self
            .scratch
            .take()
            .unwrap_or_else(|| Schedule::new(t.len()));
        let mut last = 0;
        let patience = 18;
        for round in 1..=500 {
            if self.done(run) || round > last + patience {
                break;
            }
            candidate.after.copy_from_slice(&plan.after);
            candidate.before.copy_from_slice(&plan.before);
            let mut count = 0;
            let scale = if refine {
                [50, 100, 200, 400][self.role]
            } else {
                4 + round.min(100) as u32
            };
            let cutoff = cost - cost / scale;
            for (x, a) in t.iter().enumerate() {
                let y = plan.after[x];
                // Reject stale arcs even if they still look critical.
                if y == NIL || candidate.after[x] != y || plan.finish[x] + plan.tail[y] < cutoff {
                    continue;
                }
                if plan.tail[y] <= at(&plan.tail, a.next) {
                    continue;
                }
                if run.probes + 1 >= run.opt.iterations {
                    break;
                }
                run.probes += 1;
                let before = plan.before[x];
                let after = plan.after[y];
                let first = Segment::one(*a, plan);
                let mut mid = Segment::one(t[y], plan);
                let mut score = mid
                    .then(first)
                    .score(at(&plan.finish, before), at(&plan.tail, after));
                let mut best = Move {
                    a: x,
                    b: y,
                    later: true,
                };
                if refine {
                    let mut prev = y;
                    // Extend a rotation into an unchanged segment. The
                    // complete candidate is always checked for cycles.
                    for _ in 0..4 {
                        let z = plan.after[prev];
                        if z == NIL
                            || candidate.after[prev] != z
                            || candidate.before[z] != prev
                            || run.opt.iterations - run.probes <= 2
                        {
                            break;
                        }
                        let last = Segment::one(t[z], plan);
                        let head = at(&plan.finish, before);
                        let tail = at(&plan.tail, plan.after[z]);
                        let back = last.then(first).then(mid).score(head, tail);
                        mid = mid.then(last);
                        let front = mid.then(first).score(head, tail);
                        run.probes += 2;
                        if front < score {
                            score = front;
                            best = Move {
                                a: x,
                                b: z,
                                later: true,
                            };
                        }
                        if back < score {
                            score = back;
                            best = Move {
                                a: z,
                                b: x,
                                later: false,
                            };
                        }
                        prev = z;
                    }
                }
                if score >= plan.finish[x] + plan.tail[y] {
                    continue;
                }
                if (refine && local.rng.index(4) != 0)
                    || (!refine && local.extend && local.rng.index(4) == 0)
                {
                    continue;
                }
                candidate.rotate(best);
                count += 1;
            }
            if count == 0 {
                break;
            }
            run.probes += 1;
            run.repairs += 1;
            if let Some((v, _)) = candidate.evaluate(t) {
                cost = v;
                if self.consider(v, &candidate) {
                    last = round;
                }
                std::mem::swap(plan, &mut candidate);
            }
        }
        self.scratch = Some(candidate);
        if self.best != cost {
            self.restore(plan, t)?;
        }
        Ok(())
    }
}

pub(super) struct Prepared {
    guide: wave::Guide,
    shop: Shop,
    remaining: Vec<u32>,
    lower: u32,
}
impl Prepared {
    pub(super) fn new(shop: Shop) -> Self {
        let (remaining, lower) = initial_bound(&shop);
        Self {
            guide: wave::Guide::default(),
            shop,
            remaining,
            lower,
        }
    }
}

pub(super) fn search(run: &mut Run<'_>, prepared: &Prepared, worker: usize) -> Result<bool> {
    let shop = &prepared.shop;
    let rem = &prepared.remaining;
    let lower = prepared.lower;
    let t = &shop.tasks;
    let mut plan = Schedule::new(t.len());
    let mut state = Progress {
        best: u32::MAX,
        lower,
        order: Elite::default(),
        role: worker % 4,
        scratch: None,
    };
    let mut local = Local {
        paths: None,
        policy: None,
        forbidden: vec![],
        narrow: false,
        extend: worker % 2 == 1,
        block: vec![],
        terminals: t
            .iter()
            .enumerate()
            .filter_map(|(i, t)| (t.next == NIL).then_some(i))
            .collect(),
        rng: Rng(run.opt.seed),
    };
    // Each shifted path must touch a given machine at most once so
    // that the separate arc deltas add exactly.
    let long = shop.by_machine.len() >= 3 * local.terminals.len() && delay::eligible(shop);
    for start in 0..run.opt.starts {
        if state.done(run) {
            break;
        }
        run.starts += 1;
        local.forbidden.clear();
        let role = worker.wrapping_add(start);
        dispatch(shop, &mut plan, rem, role % 2 == 1, role / 2 % 4);
        let cost = plan.evaluate(t).ok_or("cyclic dispatch")?.0;
        state.consider(cost, &plan);
        run.probes += 1;
        if state.done(run) {
            break;
        }
        // Keep other portfolio workers searching while one worker
        // probes the root. Only full contradictions lift the bound.
        if start == 0 && worker == 0 && !long {
            state.lower = proof::Tree::root_bound(shop, lower, || {
                if run.done() {
                    return true;
                }
                run.nodes += 1;
                run.probes += 1;
                false
            });
            if state.done(run) {
                break;
            }
        }
        if long {
            let fraction = if local.terminals.len() <= 16 {
                0
            } else {
                [35, 48, 26, 60][role % 4]
            };
            let target = lower + ((state.best - lower) as u64 * fraction / 100) as u32;
            delay::improve(
                shop,
                rem,
                target,
                &mut local.rng,
                &mut plan,
                run,
                &mut state,
            );
            state.restore(&mut plan, t)?;
        } else if t.len() >= 250_000 && t.len() <= u32::MAX as usize {
            state.waves(prepared, &mut plan, cost, &mut local, run)?;
        } else {
            state.batch(t, &mut plan, cost, false, &mut local, run)?;
        }
        let square = shop.by_machine.len() * 2 >= local.terminals.len()
            && local.terminals.len() * 2 >= shop.by_machine.len()
            && t.len() < 250_000;
        let mut stale = 0;
        let (_, mut i) = local.terminal(&plan);
        for step in 0..20000 {
            if state.done(run) || stale > 1500 {
                break;
            }

            // A single critical path ignores the many nearly tied paths
            // in a square shop. Alternate tabu walks and broad repairs.
            if square && step > 0 && step % [90, 140, 180, 240][state.role] == 0 {
                state.restore(&mut plan, t)?;
                local.forbidden.clear();
                let previous = state.best;
                state.batch(t, &mut plan, state.best, true, &mut local, run)?;
                if state.best < previous {
                    stale = 0;
                }
                i = local.terminal(&plan).1;
                if state.done(run) {
                    break;
                }
            }
            let Some(mv) = local.choose(t, &plan, i, step, state.best, run) else {
                break;
            };
            let until = step + 5 + local.rng.index(12);
            local.forbid(&plan, mv, until);
            // Multiple paths can wake the same task many times. Bound
            // queue growth and tail latency by switching to a DAG pass.
            let (heads, tails) = plan.rotate(mv);
            let limit = t.len();
            let visited = plan.repair_until::<false>(t, heads, limit).and_then(|n| {
                plan.repair_until::<true>(t, tails, limit - n as usize)
                    .map(|m| n + m)
            });
            if let Some(n) = visited {
                run.visits += n;
            } else {
                plan.evaluate(t).ok_or("cycle in dense rotation")?;
                run.visits += limit as u64;
            }
            run.probes += 1;
            let (cost, terminal) = local.terminal(&plan);
            i = terminal;
            if state.consider(cost, &plan) {
                stale = 0;
            } else {
                stale += 1;
            }
        }
    }
    state.restore(&mut plan, t)?;
    // No peer reads this unverified vector. The ordinary portfolio
    // reduction always calls finish(), which checks the winning assignment
    // against the full original HXM graph before disclosing any result.
    run.x.resize(run.m.vars.len(), 0.);
    plan.export(run.m, t, &mut run.x);
    run.best = vec![0., state.best as f64];
    run.bound = Some(state.lower);
    Ok(state.lower == state.best)
}

#[cfg(test)]
mod tests {
    use super::super::tests::generate;
    use super::*;

    #[test]
    fn heap_dispatch_covers_ties_terminal_zeros_and_reverse_time() {
        let mut rng = Rng(58);
        for (jobs, machines) in [(2, 70), (33, 7), (80, 80), (300, 3)] {
            let mut shop = generate(&mut rng, jobs, machines, true);
            let mut plan = Schedule::new(shop.tasks.len());
            for uniform in [false, true] {
                if uniform {
                    for t in &mut shop.tasks {
                        t.duration = t.duration.min(1);
                    }
                }
                let (rem, lb) = initial_bound(&shop);
                for backward in [false, true] {
                    for style in 0..4 {
                        dispatch(&shop, &mut plan, &rem, backward, style);
                        assert!(plan.evaluate(&shop.tasks).unwrap().0 >= lb);
                        for (m, row) in shop.by_machine.iter().enumerate() {
                            let mut i = *row.iter().find(|&&i| plan.before[i] == NIL).unwrap();
                            let mut prev = NIL;
                            for _ in row {
                                assert_eq!(shop.tasks[i].machine, m);
                                assert_eq!(plan.before[i], prev);
                                prev = i;
                                i = plan.after[i];
                            }
                            assert_eq!(i, NIL);
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn bounded_repair_recovers_from_partial_updates() {
        let shop = generate(&mut Rng(90), 200, 10, false);
        let t = &shop.tasks;
        let mut plan = Schedule::new(t.len());
        dispatch(&shop, &mut plan, &remaining_work(&shop), false, 0);
        plan.evaluate(t).unwrap();
        let x = (0..t.len())
            .find(|&i| plan.after[i] != NIL && plan.tail[plan.after[i]] > at(&plan.tail, t[i].next))
            .unwrap();
        let mv = Move {
            a: x,
            b: plan.after[x],
            later: true,
        };
        let mut full = Schedule::new(t.len());
        full.before.clone_from(&plan.before);
        full.after.clone_from(&plan.after);
        full.evaluate(t).unwrap();
        full.insert(t, mv);
        let (seeds, _) = plan.rotate(mv);
        assert_eq!(plan.repair_until::<false>(t, seeds, 1), None);
        plan.evaluate(t).unwrap();
        assert_eq!(plan.finish, full.finish);
        assert_eq!(plan.tail, full.tail);
        assert!(plan.queue.is_empty() && plan.degree.iter().all(|&x| x == 0));
    }
}
