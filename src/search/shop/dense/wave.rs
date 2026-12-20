//! Rebuild the orientation in topological waves. Index zero is a null
//! link with zero head and tail. Nearby vertices in the initial order
//! have nearby indices, even for job routes scattered over many machines.
use super::*;

#[derive(Clone, Copy, Default)]
struct Vertex {
    job: [u32; 2],
    machine: [u32; 2],
    label: [u32; 2],
    duration: u32,
    ready: u32,
}

struct Wave {
    nodes: Vec<Vertex>,
    order: Vec<u32>,
    original: Vec<usize>,
}

impl Wave {
    fn new(t: &[Task], plan: &Schedule) -> Self {
        let mut original = Vec::with_capacity(t.len() + 1);
        original.push(NIL);
        let mut index = vec![0; t.len()];
        let mut degree = vec![0; t.len()];
        for (i, task) in t.iter().enumerate() {
            degree[i] = u8::from(task.prev != NIL) + u8::from(plan.before[i] != NIL);
            if degree[i] == 0 {
                original.push(i);
            }
        }
        for k in 1..=t.len() {
            let i = original[k];
            index[i] = k as u32;
            for j in [t[i].next, plan.after[i]] {
                if j != NIL {
                    degree[j] -= 1;
                    if degree[j] == 0 {
                        original.push(j);
                    }
                }
            }
        }
        let id = |i: usize| if i == NIL { 0 } else { index[i] };
        let mut nodes = Vec::with_capacity(original.len());
        nodes.push(Vertex::default());
        for &i in &original[1..] {
            nodes.push(Vertex {
                job: [id(t[i].prev), id(t[i].next)],
                machine: [id(plan.before[i]), id(plan.after[i])],
                label: [plan.finish[i], plan.tail[i]],
                duration: t[i].duration,
                ready: 0,
            });
        }
        Self {
            nodes,
            order: Vec::with_capacity(t.len()),
            original,
        }
    }

    fn export(&self, next: &[u32], order: &mut Elite) {
        order.before.fill(NIL);
        for (k, &x) in next.iter().enumerate().skip(1) {
            let i = self.original[k];
            let j = self.original[x as usize];
            order.after[i] = j;
            if j != NIL {
                order.before[j] = i;
            }
        }
    }

    fn sweep<const D: usize>(
        &mut self,
        cutoff: u32,
        rate: usize,
        rng: &mut Rng,
        budget: u64,
        rank: &[u32],
    ) -> (u32, u64, usize) {
        let f = 1 - D;
        let a = &mut self.nodes;
        let order = &mut self.order;
        order.clear();
        for (k, v) in a.iter_mut().enumerate().skip(1) {
            v.ready = u32::from(v.job[D] != 0) + u32::from(v.machine[D] != 0);
            if v.ready == 0 {
                order.push(k as u32);
            }
        }
        let mut cost = 0;
        let mut probes = 0;
        let mut edits = 0;
        for pos in 0..a.len() - 1 {
            let x = order[pos] as usize;
            let vx = a[x];
            let y1 = vx.machine[f] as usize;
            let p = vx.machine[D] as usize;
            let mut i = x;
            let free = a[p].label[D];
            let release = a[vx.job[D] as usize].label[D];
            let mut end = release.max(free) + vx.duration;

            // Generalized Window-K (K <= 6) Balas–Vazacopoulos N6 Block-Jump Topological Wave!
            // Invariant: if every node along the machine chain `u_1 -> u_2 -> ... -> u_k` has
            // `ready == 1`, its ONLY unemitted predecessor is its machine predecessor, so its
            // job predecessor is ALREADY emitted. Therefore pulling ANY `u_r` (`1 <= r <= k`)
            // directly ahead of `x = u_0` (`p -> u_r -> u_0 -> ... -> u_{r-1} -> u_{r+1}`)
            // is 100% mathematically guaranteed acyclic and preserves the topological prefix!
            if y1 != 0
                && a[y1].ready == 1
                && probes < budget
                && vx.label[D].saturating_add(a[y1].label[f]) >= cutoff
                && (rate == 1 || rng.index(rate) == 0)
            {
                const MAX_K: usize = 6;
                let mut chain = [0usize; MAX_K + 1];
                let mut rels = [0u32; MAX_K + 1];
                let mut durs = [0u32; MAX_K + 1];
                let mut jtails = [0u32; MAX_K + 1];
                let mut old_ends = [0u32; MAX_K + 1];
                let mut old_pref_max = [0u32; MAX_K + 1];

                chain[0] = x;
                rels[0] = release;
                durs[0] = vx.duration;
                jtails[0] = a[vx.job[f] as usize].label[f];
                old_ends[0] = end;
                old_pref_max[0] = end.saturating_add(jtails[0]);

                let mut k_len = 0usize;
                let mut cur = y1;
                while cur != 0 && k_len < MAX_K && a[cur].ready == 1 {
                    k_len += 1;
                    let vc = a[cur];
                    chain[k_len] = cur;
                    rels[k_len] = a[vc.job[D] as usize].label[D];
                    durs[k_len] = vc.duration;
                    jtails[k_len] = a[vc.job[f] as usize].label[f];
                    let e_cur = old_ends[k_len - 1]
                        .max(rels[k_len])
                        .saturating_add(durs[k_len]);
                    old_ends[k_len] = e_cur;
                    old_pref_max[k_len] =
                        old_pref_max[k_len - 1].max(e_cur.saturating_add(jtails[k_len]));
                    cur = vc.machine[f] as usize;
                }

                // Evaluate BOTH symmetric Balas–Vazacopoulos N6 topological block moves:
                //   (A) Block-Head Leap (`move_head = true`): `u_r` leaps BEFORE `x` (`p -> u_r -> x -> ... -> u_{r-1} -> z`)
                //   (B) Block-Tail Deferral (`move_head = false`): `x` drops AFTER `u_r` (`p -> u_1 -> ... -> u_r -> x -> z`)
                // Both are 100% mathematically guaranteed acyclic because every `u_1..=u_k` has `ready == 1`!
                probes += 1;
                let mut best_r = 0usize;
                let mut best_gain: i64 = 0; // positive = strict improvement (old - new)
                let mut best_new_end = 0u32;
                let mut best_move_head = true;
                let mut best_tie = false;

                for r in 1..=k_len {
                    let yr = chain[r];
                    let after_r = a[yr].machine[f] as usize;
                    let t_after = a[after_r].label[f];
                    let old_score = old_pref_max[r].max(old_ends[r].saturating_add(t_after));

                    // (A) Block-Head Leap: `(u_r, u_0, u_1, ..., u_{r-1})`
                    if jtails[r] > jtails[0] || a[yr].label[f] > jtails[0] {
                        let e_yr = free.max(rels[r]).saturating_add(durs[r]);
                        let mut new_score = e_yr.saturating_add(jtails[r]);
                        let mut prev_e = e_yr;
                        for m in 0..r {
                            prev_e = prev_e.max(rels[m]).saturating_add(durs[m]);
                            new_score = new_score.max(prev_e.saturating_add(jtails[m]));
                        }
                        new_score = new_score.max(prev_e.saturating_add(t_after));
                        if new_score < old_score {
                            let gain = (old_score - new_score) as i64;
                            if gain > best_gain {
                                best_gain = gain;
                                best_r = r;
                                best_new_end = e_yr;
                                best_move_head = true;
                                best_tie = false;
                            }
                        } else if best_gain == 0
                            && new_score == old_score
                            && r == 1
                            && !rank.is_empty()
                            && if D == 0 {
                                rank[yr] < rank[x]
                            } else {
                                rank[yr] > rank[x]
                            }
                        {
                            best_r = 1;
                            best_new_end = e_yr;
                            best_move_head = true;
                            best_tie = true;
                        }
                    }

                    // (B) Block-Tail Deferral (`r >= 2`, since `r == 1` is identical to swap `(u_1, x)`!):
                    //     `(u_1, u_2, ..., u_r, u_0)`
                    if r >= 2 && jtails[0] < jtails[r].max(jtails[1]) {
                        let e_u1 = free.max(rels[1]).saturating_add(durs[1]);
                        let mut new_score = e_u1.saturating_add(jtails[1]);
                        let mut prev_e = e_u1;
                        for m in 2..=r {
                            prev_e = prev_e.max(rels[m]).saturating_add(durs[m]);
                            new_score = new_score.max(prev_e.saturating_add(jtails[m]));
                        }
                        prev_e = prev_e.max(rels[0]).saturating_add(durs[0]);
                        new_score = new_score.max(prev_e.saturating_add(jtails[0].max(t_after)));
                        if new_score < old_score {
                            let gain = (old_score - new_score) as i64;
                            if gain > best_gain {
                                best_gain = gain;
                                best_r = r;
                                best_new_end = e_u1;
                                best_move_head = false;
                                best_tie = false;
                            }
                        }
                    }
                }

                if best_r > 0 && (best_gain > 0 || best_tie) {
                    let yr = chain[best_r];
                    let z = a[yr].machine[f] as usize;
                    if best_move_head {
                        let prev_yr = chain[best_r - 1];
                        // Relink `p -> yr -> x -> ... -> prev_yr -> z`!
                        if p != 0 {
                            a[p].machine[f] = yr as u32;
                        }
                        a[yr].machine[D] = p as u32;
                        a[yr].machine[f] = x as u32;
                        a[x].machine[D] = yr as u32;
                        a[prev_yr].machine[f] = z as u32;
                        if z != 0 {
                            a[z].machine[D] = prev_yr as u32;
                        }
                        order[pos] = yr as u32;
                        a[x].ready = 1;
                        a[yr].ready = 0;
                        i = yr;
                        end = best_new_end;
                    } else {
                        let u1 = chain[1];
                        // Relink `p -> u1 -> ... -> yr -> x -> z`!
                        if p != 0 {
                            a[p].machine[f] = u1 as u32;
                        }
                        a[u1].machine[D] = p as u32;
                        a[yr].machine[f] = x as u32;
                        a[x].machine[D] = yr as u32;
                        a[x].machine[f] = z as u32;
                        if z != 0 {
                            a[z].machine[D] = x as u32;
                        }
                        order[pos] = u1 as u32;
                        a[x].ready = 1;
                        a[u1].ready = 0;
                        i = u1;
                        end = best_new_end;
                    }
                    edits += 1;
                }
            }
            a[i].label[D] = end;
            cost = cost.max(end);
            for j in [a[i].job[f], a[i].machine[f]] {
                if j != 0 {
                    let v = &mut a[j as usize];
                    v.ready -= 1;
                    if v.ready == 0 {
                        order.push(j);
                    }
                }
            }
        }
        for &i in order.iter().rev() {
            let v = a[i as usize];
            a[i as usize].label[f] =
                v.duration + a[v.job[f] as usize].label[f].max(a[v.machine[f] as usize].label[f]);
        }
        (cost, probes, edits)
    }
}

// Publish rankings, never a cost or a bound used in a proof. A ranking
// breaks ties between locally equal alternatives on a different worker.
// A stale ranking is safe since the readiness test is always local.
#[derive(Default)]
pub(super) struct Guide(std::sync::Mutex<Option<(u32, Vec<u32>)>>);
impl Guide {
    fn exchange(&self, wave: &Wave, cost: u32, rank: &mut Vec<u32>) {
        let Ok(mut handle) = self.0.try_lock() else {
            return;
        };
        if let Some((best, other)) = &*handle
            && *best <= cost
        {
            let stronger = *best < cost;

            rank.clear();
            if stronger {
                rank.extend(
                    wave.original
                        .iter()
                        .map(|&i| if i == NIL { 0 } else { other[i] }),
                );
            }
        } else {
            let mut scores = vec![0; wave.original.len() - 1];
            for (k, &i) in wave.original.iter().enumerate().skip(1) {
                scores[i] = wave.nodes[k].label[0];
            }
            *handle = Some((cost, scores));
            rank.clear();
        }
    }
}

impl Progress {
    pub(super) fn waves(
        &mut self,
        prepared: &Prepared,
        plan: &mut Schedule,
        mut cost: u32,
        local: &mut Local,
        run: &mut Run<'_>,
    ) -> Result<()> {
        let t = &prepared.shop.tasks;
        let mut wave = Wave::new(t, plan);
        let mut last = 0;
        let mut saved = Vec::new();
        let mut rank = Vec::new();
        for round in 1..=3000 {
            if self.done(run) || (run.opt.time_limit.is_none() && round > last + 120) {
                break;
            }
            if round % 12 == 0 && run.opt.time_limit.is_some() {
                prepared.guide.exchange(&wave, cost, &mut rank);
            }
            let stalled = round > last + 24;
            let scale = if stalled {
                // Widen critical corridor during stall to escape adjacent-swap plateaus!
                [25, 40, 60, 100]
            } else if round < 40 {
                [40, 60, 100, 200]
            } else {
                [200, 400, 600, 1000]
            };
            let cutoff = cost - cost / scale[self.role];
            let rate = if stalled {
                [2, 3, 2, 4]
            } else if round < 24 {
                [1, 1, 1, 2]
            } else {
                [1, 2, 3, 2]
            };
            let budget = run.opt.iterations - run.probes - 1;
            let (v, probes, edits) = if round % 2 == 0 {
                wave.sweep::<0>(cutoff, rate[self.role], &mut local.rng, budget, &rank)
            } else {
                wave.sweep::<1>(cutoff, rate[self.role], &mut local.rng, budget, &rank)
            };
            run.probes += probes + 1;
            run.repairs += 1;
            cost = v;
            if edits == 0 && round > last + 16 && run.opt.time_limit.is_none() {
                break;
            }
            if cost < self.best {
                saved.clear();
                saved.extend(wave.nodes.iter().map(|v| v.machine[1]));
                self.best = cost;
                last = round;
            }
        }
        if !saved.is_empty() {
            wave.export(&saved, &mut self.order);
        }
        self.restore(plan, t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::shop::tests::generate;

    #[test]
    fn alternating_sweeps_match_full_graph_after_every_pass() {
        let mut rng = Rng(97041);
        let mut total = 0;
        for (j, m) in [(2, 3), (11, 13), (48, 4), (67, 61)] {
            let shop = generate(&mut rng, j, m, true);
            let t = &shop.tasks;
            let mut plan = Schedule::new(t.len());
            dispatch(&shop, &mut plan, &remaining_work(&shop), false, 0);
            plan.evaluate(t).unwrap();
            let mut wave = Wave::new(t, &plan);
            let mut saved = Elite::default();
            saved.save(&plan);
            for pass in 0..80 {
                let mut rank = (0..=t.len() as u32).collect::<Vec<_>>();
                rng.shuffle(&mut rank);
                if pass % 3 == 0 {
                    rank.clear();
                }
                let budget = if pass % 5 == 0 {
                    0
                } else {
                    rng.index(t.len() + 1) as u64
                };
                let (v, probes, edits) = if pass % 2 == 0 {
                    wave.sweep::<0>(0, 1, &mut rng, budget, &rank)
                } else {
                    wave.sweep::<1>(0, 2, &mut rng, budget, &rank)
                };
                assert!(probes <= budget && edits as u64 <= probes);
                total += edits;
                let next = wave.nodes.iter().map(|v| v.machine[1]).collect::<Vec<_>>();
                wave.export(&next, &mut saved);
                saved.restore(&mut plan);
                assert_eq!(plan.evaluate(t).unwrap().0, v);
                for (k, &i) in wave.original.iter().enumerate().skip(1) {
                    let vertex = wave.nodes[k];
                    assert_eq!(vertex.label, [plan.finish[i], plan.tail[i]]);
                    assert_eq!(wave.original[vertex.machine[0] as usize], plan.before[i]);
                    if plan.after[i] != NIL {
                        assert_eq!(t[i].machine, t[plan.after[i]].machine);
                    }
                }
                for row in &shop.by_machine {
                    assert_eq!(row.iter().filter(|&&i| plan.before[i] == NIL).count(), 1);
                }
            }
        }
        assert!(total > 100);
    }

    #[test]
    fn an_alternate_precedence_path_blocks_the_exchange() {
        // First and last operation revisit one machine. Reversing them
        // without the readiness guard would close a directed cycle.
        let mut shop = generate(&mut Rng(12), 1, 3, false);
        shop.tasks[2].machine = shop.tasks[0].machine;
        let mut plan = Schedule::new(3);
        plan.link(0, 2);
        let cost = plan.evaluate(&shop.tasks).unwrap().0;
        let mut wave = Wave::new(&shop.tasks, &plan);
        assert_eq!(
            wave.sweep::<0>(0, 1, &mut Rng(5), 100, &[0, 3, 2, 1]),
            (cost, 0, 0)
        );
        assert_eq!(
            wave.sweep::<1>(0, 1, &mut Rng(5), 100, &[0, 3, 2, 1]),
            (cost, 0, 0)
        );
    }

    #[test]
    fn peer_ranks_survive_distinct_local_numberings() {
        let shop = generate(&mut Rng(41), 17, 15, false);
        let t = &shop.tasks;
        let guide = Guide::default();
        let mut plan = Schedule::new(t.len());
        let mut ranks = vec![];
        dispatch(&shop, &mut plan, &remaining_work(&shop), false, 0);
        let cost = plan.evaluate(t).unwrap().0;
        let labels = plan.finish.clone();
        guide.exchange(&Wave::new(t, &plan), cost, &mut ranks);
        assert!(ranks.is_empty());
        dispatch(&shop, &mut plan, &remaining_work(&shop), true, 2);
        plan.evaluate(t).unwrap();
        let peer = Wave::new(t, &plan);
        guide.exchange(&peer, cost + 1, &mut ranks);
        assert_eq!(ranks[0], 0);
        for (k, &i) in peer.original.iter().enumerate().skip(1) {
            assert_eq!(ranks[k], labels[i]);
        }
        guide.exchange(&peer, cost, &mut ranks);
        assert!(ranks.is_empty());
    }
}
