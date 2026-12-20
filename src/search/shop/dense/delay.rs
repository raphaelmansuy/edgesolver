//! Minimize machine overlaps while preserving fixed job order and a
//! trial horizon. Only an acyclic, fully re-evaluated order can win.
use super::*;

pub(super) fn eligible(shop: &Shop) -> bool {
    let mut seen = vec![NIL; shop.by_machine.len()];
    for (root, task) in shop.tasks.iter().enumerate() {
        if task.prev != NIL {
            continue;
        }
        let mut i = root;
        while i != NIL {
            let t = shop.tasks[i];
            if t.duration == 0 || seen[t.machine] == root {
                return false;
            }
            seen[t.machine] = root;
            i = t.next;
        }
    }
    true
}

#[derive(Clone, Copy, Default)]
struct Change {
    first: usize,
    time: u32,
    later: bool,
}

struct Delays<'a> {
    t: &'a [Task],
    time: Vec<u32>,
    low: Vec<u32>,
    high: Vec<u32>,
    prev: Vec<usize>,
    next: Vec<usize>,
    conflict: Vec<usize>,
    pos: Vec<usize>,
}

impl<'a> Delays<'a> {
    fn new(shop: &'a Shop, rem: &[u32], target: u32) -> Self {
        let t = &shop.tasks;
        let n = t.len();
        let mut low = vec![0; n];
        let mut high = vec![0; n];
        let mut time = vec![0; n];
        for (root, task) in t.iter().enumerate() {
            if task.prev != NIL {
                continue;
            }
            let mut i = root;
            while i != NIL {
                low[i] = rem[root] - rem[i];
                high[i] = target - rem[i];
                time[i] = low[i]
                    + ((high[i] - low[i]) as u64 * low[i] as u64 / rem[root].max(1) as u64) as u32;
                i = t[i].next;
            }
        }
        if n / shop.by_machine.len() <= 16 {
            relax::seed(shop, rem, target, &mut time);
        }
        let mut d = Self {
            t,
            time,
            low,
            high,
            prev: vec![NIL; n],
            next: vec![NIL; n],
            conflict: vec![],
            pos: vec![NIL; n],
        };
        let mut row = vec![];
        for ids in &shop.by_machine {
            row.clear();
            row.extend_from_slice(ids);
            row.sort_unstable_by_key(|&i| (d.time[i], i));
            for w in row.windows(2) {
                d.next[w[0]] = w[1];
                d.prev[w[1]] = w[0];
                d.update(w[0]);
            }
        }
        d
    }
    fn end(&self, i: usize) -> u32 {
        self.time[i] + self.t[i].duration
    }
    fn gap(&self, i: usize, j: usize) -> u32 {
        if i == NIL || j == NIL {
            0
        } else {
            self.end(i).saturating_sub(self.time[j])
        }
    }
    fn update(&mut self, i: usize) {
        if i == NIL {
            return;
        }
        let conflict = self.gap(i, self.next[i]) > 0;
        let k = self.pos[i];
        if conflict && k == NIL {
            self.pos[i] = self.conflict.len();
            self.conflict.push(i);
        } else if !conflict && k != NIL {
            self.conflict.swap_remove(k);
            if k < self.conflict.len() {
                self.pos[self.conflict[k]] = k;
            }
            self.pos[i] = NIL;
        }
    }
    fn shift<const APPLY: bool>(&mut self, mv: Change) -> Option<i64> {
        let mut i = mv.first;
        let mut time = mv.time;
        let mut delta = 0;
        for _ in 0..64 {
            if time < self.low[i] || time > self.high[i] {
                return None;
            }
            let a = self.prev[i];
            let b = self.next[i];
            let mut l = a;
            let mut r = b;
            if mv.later {
                while r != NIL && self.time[r] < time {
                    l = r;
                    r = self.next[r];
                }
            } else {
                while l != NIL && self.time[l] > time {
                    r = l;
                    l = self.prev[l];
                }
            }
            let end = time + self.t[i].duration;
            if APPLY {
                if l != a {
                    if a != NIL {
                        self.next[a] = b;
                    }
                    if b != NIL {
                        self.prev[b] = a;
                    }
                    if l != NIL {
                        self.next[l] = i;
                    }
                    if r != NIL {
                        self.prev[r] = i;
                    }
                    self.prev[i] = l;
                    self.next[i] = r;
                }
                self.time[i] = time;
                self.update(a);
                if l != a {
                    self.update(l);
                }
                self.update(i);
            } else {
                delta -= i64::from(self.gap(a, i)) + i64::from(self.gap(i, b));
                if l != a {
                    delta += i64::from(self.gap(a, b)) - i64::from(self.gap(l, r));
                }
                if l != NIL {
                    delta += i64::from(self.end(l).saturating_sub(time));
                }
                if r != NIL {
                    delta += i64::from(end.saturating_sub(self.time[r]));
                }
            }
            if mv.later {
                i = self.t[i].next;
                if i == NIL || self.time[i] >= end {
                    return Some(delta);
                }
                time = end;
            } else {
                i = self.t[i].prev;
                if i == NIL || self.end(i) <= time {
                    return Some(delta);
                }
                time = time.checked_sub(self.t[i].duration)?;
            }
        }
        None
    }
    fn step(&mut self, rng: &mut Rng) {
        let a = self.conflict[rng.index(self.conflict.len())];
        let b = self.next[a];
        let mut choice = Change::default();
        let mut best = i64::MAX;
        let mut count = 0;
        let random = rng.index(16) == 0;
        for (i, j) in [(a, b), (b, a)] {
            for later in [true, false] {
                let t = if later {
                    self.end(j)
                } else {
                    let Some(x) = self.time[j].checked_sub(self.t[i].duration) else {
                        continue;
                    };
                    x
                };
                let mv = Change {
                    first: i,
                    time: t,
                    later,
                };
                if let Some(delta) = self.shift::<false>(mv) {
                    let score = if random { 0 } else { delta };
                    if score < best {
                        best = score;
                        count = 0;
                    }
                    if score == best {
                        count += 1;
                        if rng.index(count) == 0 {
                            choice = mv;
                        }
                    }
                }
            }
        }
        if count > 0 {
            self.shift::<true>(choice).unwrap();
        }
    }
}

// A corridor is a search target only. Even if machine conflicts
// remain, sorting by tentative start can yield a useful DAG.
pub(super) fn improve(
    shop: &Shop,
    rem: &[u32],
    target: u32,
    rng: &mut Rng,
    plan: &mut Schedule,
    run: &mut Run<'_>,
    state: &mut Progress,
) {
    let mut d = Delays::new(shop, rem, target);
    let mut remaining = usize::MAX;
    let mut steps = 0;
    loop {
        let stop = d.conflict.is_empty()
            || steps
                >= if shop.tasks.len() / shop.by_machine.len() <= 16 {
                    16_384
                } else {
                    1_500_000
                }
            || state.done(run)
            || run.opt.iterations - run.probes <= 5;
        if (stop || steps % 32768 == 0 && d.conflict.len() < remaining)
            && run.probes < run.opt.iterations
        {
            remaining = d.conflict.len();
            std::mem::swap(&mut d.next, &mut plan.after);
            std::mem::swap(&mut d.prev, &mut plan.before);
            if let Some((cost, _)) = plan.evaluate(&shop.tasks) {
                state.consider(cost, plan);
            }
            std::mem::swap(&mut d.next, &mut plan.after);
            std::mem::swap(&mut d.prev, &mut plan.before);
            run.probes += 1;
            run.repairs += 1;
        }
        // Charge all four separation directions, leaving one order
        // evaluation in reserve even with a fixed probe budget.
        if stop || run.opt.iterations - run.probes <= 4 || state.done(run) {
            break;
        }
        d.step(rng);
        run.probes += 4;
        steps += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::tests::generate;
    use super::*;

    fn check(d: &Delays<'_>, shop: &Shop) -> i64 {
        let mut score = 0;
        let mut active = 0;
        for (m, row) in shop.by_machine.iter().enumerate() {
            let mut prev = NIL;
            let mut i = *row.iter().find(|&&i| d.prev[i] == NIL).unwrap();
            for _ in row {
                let task = d.t[i];
                assert_eq!(task.machine, m);
                assert_eq!(d.prev[i], prev);
                if prev != NIL {
                    assert!(d.time[prev] <= d.time[i]);
                }
                assert!((d.low[i]..=d.high[i]).contains(&d.time[i]));
                if task.prev != NIL {
                    assert!(d.end(task.prev) <= d.time[i]);
                }
                let gap = d.gap(i, d.next[i]);
                score += i64::from(gap);
                if gap > 0 {
                    active += 1;
                    assert_eq!(d.conflict[d.pos[i]], i);
                } else {
                    assert_eq!(d.pos[i], NIL);
                }
                prev = i;
                i = d.next[i];
            }
            assert_eq!(i, NIL);
        }
        assert_eq!(active, d.conflict.len());
        score
    }

    #[test]
    fn corridor_deltas_match_full_overlap_and_preserve_jobs() {
        let mut rng = Rng(8);
        let mut shop = generate(&mut rng, 9, 35, false);
        assert!(eligible(&shop));
        let (rem, lb) = initial_bound(&shop);
        let mut d = Delays::new(&shop, &rem, lb + 60);
        let mut hits = [0; 2];
        for _ in 0..1800 {
            let i = rng.index(d.t.len());
            let time = d.low[i] + rng.index((d.high[i] - d.low[i] + 1) as usize) as u32;
            let later = time > d.time[i];
            let mv = Change {
                first: i,
                time,
                later,
            };
            let before = check(&d, &shop);
            let delta = d.shift::<false>(mv);
            assert_eq!(before, check(&d, &shop));
            if let Some(v) = delta {
                d.shift::<true>(mv).unwrap();
                assert_eq!(before + v, check(&d, &shop));
                hits[later as usize] += 1;
            }
            if !d.conflict.is_empty() {
                d.step(&mut rng);
            }
        }
        assert!(hits.iter().all(|&n| n > 300));
        check(&d, &shop);
        shop.tasks[1].machine = shop.tasks[0].machine;
        assert!(!eligible(&shop));
        assert!(!eligible(&generate(&mut rng, 10, 32, true)));
    }

    #[test]
    fn oversized_or_out_of_window_shift_has_no_effect() {
        let shop = generate(&mut Rng(10), 2, 100, false);
        let (rem, lb) = initial_bound(&shop);
        let mut d = Delays::new(&shop, &rem, lb + 200);
        let old = d.time.clone();
        for time in [d.high[0], d.high[0] + 1] {
            assert!(
                d.shift::<false>(Change {
                    first: 0,
                    time,
                    later: true
                })
                .is_none()
            );
            assert_eq!(old, d.time);
        }
    }
}
