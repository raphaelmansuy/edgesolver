//! Cap-conditioned disjunctions on congested machine intervals.
//! All branches operate on the full job chains. Only conflicts prove a cut.
use super::*;

#[derive(Default)]
pub(super) struct Trail {
    pub(super) changes: Vec<(usize, Window)>,
    pub(super) active: bool,
}

#[derive(Clone, Copy)]
struct Cut {
    m: usize,
    r: u32,
    q: u32,
    work: u32,
    reverse: bool,
}
impl Cut {
    fn load(self) -> u32 {
        self.r + self.work + self.q
    }
}

impl Tree<'_> {
    fn undo_trial(&mut self) {
        self.trail.active = false;
        for (i, old) in self.trail.changes.drain(..).rev() {
            self.w[i] = old;
        }
        for m in self.pending.drain(..) {
            self.dirty[m] = false;
        }
    }

    // The maximum r + sum(p) + q over all intersections of release
    // and delivery suffixes. Retain the actual subset for branching.
    fn tight(&self, m: usize, rows: &mut Vec<(u32, u32, u32)>) -> Cut {
        rows.clear();
        for &i in &self.shop.by_machine[m] {
            rows.push((self.w[i].r, self.w[i].q, self.shop.tasks[i].duration));
        }
        rows.sort_unstable_by_key(|v| std::cmp::Reverse(v.0));
        let mut best = Cut {
            m,
            r: 0,
            q: 0,
            work: 0,
            reverse: false,
        };
        for &(_, q, _) in rows.iter() {
            let mut work = 0;
            for &(r, d, p) in rows.iter() {
                if d < q {
                    continue;
                }
                work += p;
                if r + q + work > best.load() {
                    best = Cut {
                        m,
                        r,
                        q,
                        work,
                        reverse: false,
                    };
                }
            }
        }
        best
    }

    // Every member must be executed between r and H-q. If i is
    // first it must start no later than H-q-work. Mirror for last.
    fn endpoint(&mut self, c: Cut, i: usize) -> bool {
        let p = self.shop.tasks[i].duration;
        if c.reverse {
            self.raise::<false>(i, c.r + c.work - p)
        } else {
            self.raise::<true>(i, c.q + c.work - p)
        }
    }

    pub(super) fn probe_cuts(
        &mut self,
        limit: usize,
        filter: &mut Filter,
        stop: &mut impl FnMut() -> bool,
    ) -> Option<bool> {
        let mut rows = vec![];
        let mut cuts: Vec<_> = (0..self.shop.by_machine.len())
            .map(|m| self.tight(m, &mut rows))
            .collect();
        cuts.sort_unstable_by_key(|c| std::cmp::Reverse(c.load()));
        let mut ids = vec![];
        let mut left = limit;
        for mut c in cuts {
            if c.load() > self.cap {
                return Some(false);
            }
            for rev in [false, true] {
                c.reverse = rev;
                ids.clear();
                // Membership is frozen within a test. A previously derived
                // cut remains valid after a monotone tightening.
                let mut work = 0;
                for &i in &self.shop.by_machine[c.m] {
                    let w = self.w[i];
                    if w.r < c.r || w.q < c.q {
                        continue;
                    }
                    work += self.shop.tasks[i].duration;
                    ids.push(i);
                }
                c.work = work;
                if c.load() > self.cap {
                    return Some(false);
                }
                let slack = self.cap - c.load();
                ids.retain(|&i| {
                    if rev {
                        self.w[i].q <= c.q + slack
                    } else {
                        self.w[i].r <= c.r + slack
                    }
                });
                if ids.is_empty() {
                    return Some(false);
                }
                if ids.len() > 5 {
                    continue;
                }
                let mut survivor = None;
                for &i in &ids {
                    if ids.len() > 1 {
                        if left == 0 {
                            return Some(true);
                        }
                        if stop() {
                            return None;
                        }
                        left -= 1;

                        self.trail.active = true;
                        let possible = self.endpoint(c, i)
                            && self.sweep(2 * self.shop.by_machine.len(), filter) != Some(false);
                        self.undo_trial();
                        if !possible {
                            continue;
                        }
                    }
                    if survivor.is_some() {
                        survivor = Some(NIL);
                        break;
                    }
                    survivor = Some(i);
                }
                let Some(i) = survivor else {
                    return Some(false);
                };
                if i != NIL
                    && (!self.endpoint(c, i)
                        || !self.sweep(4 * self.shop.by_machine.len(), filter)?)
                {
                    return Some(false);
                }
            }
        }
        Some(true)
    }

    // Failed time bounds. Conditionally place each selected task in
    // the first/last quarter of its window. A contradiction excludes
    // that whole interval, including the tested integer endpoint.
    pub(super) fn shave(
        &mut self,
        filter: &mut Filter,
        limit: usize,
        stop: &mut impl FnMut() -> bool,
    ) -> Option<bool> {
        let mut candidates = Vec::new();
        let mut rows = vec![];
        let mut peaks = vec![];
        for m in 0..self.shop.by_machine.len() {
            peaks.push(self.tight(m, &mut rows).load());
        }
        for (i, t) in self.shop.tasks.iter().enumerate() {
            let w = self.w[i];
            let slack = self.cap - w.r - w.q - t.duration;
            if slack == 0 {
                continue;
            }
            let pressure = self.cap.checked_sub(peaks[t.machine]);
            let Some(gap) = pressure else {
                return Some(false);
            };
            let rank = (slack + gap) as u64 * 1024 / (t.duration as u64 + 1);
            candidates.push((rank, i));
        }
        if candidates.len() > limit {
            candidates.select_nth_unstable(limit);
            candidates.truncate(limit);
        }
        candidates.sort_unstable();
        let m = self.shop.by_machine.len();
        for (_, i) in candidates {
            for early in [true, false] {
                let w = self.w[i];
                let p = self.shop.tasks[i].duration;
                let slack = self.cap - w.r - w.q - p;
                if slack == 0 {
                    break;
                }
                if stop() {
                    return None;
                }
                let step = slack / 4;
                self.trail.active = true;
                let ok = if early {
                    self.raise::<true>(i, w.q + slack - step)
                } else {
                    self.raise::<false>(i, w.r + slack - step)
                };
                let conflict = !ok || self.sweep(2 * m, filter) == Some(false);
                self.undo_trial();
                if conflict {
                    let ok = if early {
                        self.raise::<false>(i, w.r + step + 1)
                    } else {
                        self.raise::<true>(i, w.q + step + 1)
                    };
                    if !ok || !self.sweep(16 * m, filter)? {
                        return Some(false);
                    }
                }
            }
        }
        Some(true)
    }
}

// Balanced tree over increasing releases. The mandatory set has
// completion map max(t+work,end). For one optional leaf, maximize
// either work or end, retaining a responsible task for each.
#[derive(Clone, Copy, Default)]
struct Node {
    work: u32,
    end: u32,
    extra: (u32, usize),
    delayed: (u32, usize),
}
impl Node {
    fn join(l: Self, r: Self) -> Self {
        let mut delayed = r.delayed;
        if l.delayed.0 != 0 {
            delayed = delayed.max((l.delayed.0 + r.work, l.delayed.1));
        }
        if r.extra.0 != 0 {
            delayed = delayed.max((l.end + r.work + r.extra.0, r.extra.1));
        }
        Self {
            work: l.work + r.work,
            end: r.end.max(l.end + r.work),
            extra: l.extra.max(r.extra),
            delayed,
        }
    }
}
#[derive(Default)]
pub(super) struct Filter {
    tree: Vec<Node>,
    base: usize,
    tasks: Vec<(u32, u32, u32, usize)>,
    order: Vec<usize>,
    query: Vec<usize>,
}
impl Filter {
    fn set(&mut self, i: usize, mode: u8) {
        let (r, _, p, _) = self.tasks[i];
        let mut k = self.base + i;
        self.tree[k] = match mode {
            1 => Node {
                work: p,
                end: r + p,
                ..Node::default()
            },
            2 => Node {
                extra: (p, i),
                delayed: (r + p, i),
                ..Node::default()
            },
            _ => Node::default(),
        };
        while k > 1 {
            k /= 2;
            self.tree[k] = Node::join(self.tree[2 * k], self.tree[2 * k + 1]);
        }
    }
    fn except(&self, i: usize) -> u32 {
        let mut k = self.base + i;
        let mut node = Node::default();
        while k > 1 {
            node = if k.is_multiple_of(2) {
                Node::join(node, self.tree[k + 1])
            } else {
                Node::join(self.tree[k - 1], node)
            };
            k /= 2;
        }
        node.end
    }
    fn scan<const REV: bool>(&mut self, t: &mut Tree<'_>, m: usize) -> bool {
        let ids = &t.shop.by_machine[m];
        self.tasks.clear();
        for &i in ids {
            let w = t.w[i];
            let (r, q) = if REV { (w.q, w.r) } else { (w.r, w.q) };
            self.tasks.push((r, q, t.shop.tasks[i].duration, i));
        }
        self.tasks.sort_unstable_by_key(|v| v.0);
        let n = ids.len();
        self.base = n.next_power_of_two();
        self.tree.resize(self.base * 2, Node::default());
        self.order.clear();
        self.order.extend(0..n);
        let a = &self.tasks;
        self.order
            .sort_unstable_by_key(|&i| std::cmp::Reverse(a[i].1 + a[i].2));
        // Detectable predecessors and not-last. Sweep the latest
        // starts, excluding the queried task from its own envelope.
        for latest in [false, true] {
            self.tree.fill(Node::default());
            self.query.clear();
            self.query.extend(0..n);
            let a = &self.tasks;
            let end = |i: usize| {
                if latest {
                    t.cap - a[i].1
                } else {
                    a[i].0 + a[i].2
                }
            };
            self.query.sort_unstable_by_key(|&i| end(i));
            let mut k = 0;
            for z in 0..n {
                let j = self.query[z];
                let (r, q, p, id) = self.tasks[j];
                let e = if latest { t.cap - q } else { r + p };
                while k < n {
                    let i = self.order[k];
                    if t.cap - self.tasks[i].1 - self.tasks[i].2 >= e {
                        break;
                    }
                    self.set(i, 1);
                    k += 1;
                }
                if k == 0 {
                    continue;
                }
                let finish = if t.cap - q - p < e {
                    self.except(j)
                } else {
                    self.tree[1].end
                };
                if !latest {
                    if finish > r && !t.raise::<REV>(id, finish) {
                        return false;
                    }
                } else if finish + p + q > t.cap {
                    let last = self.order[k - 1];
                    let min_tail = self.tasks[last].1 + self.tasks[last].2;
                    let ok = if REV {
                        t.raise::<false>(id, min_tail)
                    } else {
                        t.raise::<true>(id, min_tail)
                    };
                    if !ok {
                        return false;
                    }
                }
            }
        }
        // Decreasing deadlines. An optional task whose presence
        // overloads the current prefix must follow the whole prefix.
        self.tree.fill(Node::default());
        for i in 0..n {
            self.set(i, 1);
        }
        let a = &self.tasks;
        self.order.sort_unstable_by_key(|&i| a[i].1);
        for k in 0..n {
            let i = self.order[k];
            let deadline = t.cap - self.tasks[i].1;
            if self.tree[1].end > deadline {
                return false;
            }
            while self.tree[1].delayed.0 > deadline {
                let j = self.tree[1].delayed.1;
                if !t.raise::<REV>(self.tasks[j].3, self.tree[1].end) {
                    return false;
                }
                self.set(j, 0);
            }
            self.set(i, 2);
        }
        true
    }
}

impl Tree<'_> {
    // Only changed machines need to be revisited.
    pub(super) fn sweep(&mut self, mut fuel: usize, filter: &mut Filter) -> Option<bool> {
        while !self.pending.is_empty() {
            let m = *self.pending.last().unwrap();
            if fuel == 0 {
                return None;
            }
            fuel -= 1;
            self.pending.pop();
            self.dirty[m] = false;
            if !filter.scan::<false>(self, m) || !filter.scan::<true>(self, m) {
                return Some(false);
            }
        }
        Some(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::search::shop::tests::{enumerate, generate};

    #[test]
    fn reversible_sweep_restores_every_changed_window() {
        let mut rng = Rng(3901);
        let shop = generate(&mut rng, 12, 12, false);
        let mut t = Tree::allocate(&shop);
        let mut filter = Filter::default();
        assert!(t.initialize(250));
        assert_eq!(t.sweep(1024, &mut filter), Some(true));
        let old = t.w.clone();
        for fuel in [0, 1, 12, 144] {
            for i in 0..shop.tasks.len() {
                t.trail.active = true;
                let r = t.cap - t.w[i].q - shop.tasks[i].duration;
                assert!(t.raise::<false>(i, r));
                let _ = t.sweep(fuel, &mut filter);
                t.undo_trial();
                assert_eq!(t.w, old);
                assert!(t.pending.is_empty() && !t.dirty.contains(&true));
            }
        }
    }

    #[test]
    fn partial_and_full_screens_preserve_exhaustive_optima() {
        let mut rng = Rng(608);
        let mut rejected = 0;
        let mut tightened = 0;
        for k in 0..600 {
            let (j, m) = [(4, 2), (3, 3), (2, 6), (3, 4)][k % 4];
            let shop = generate(&mut rng, j, m, false);
            let mut best = u32::MAX;
            enumerate(
                &shop,
                &mut (0..j).map(|v| v * m).collect::<Vec<_>>(),
                &mut vec![0; j],
                &mut vec![0; m],
                &mut best,
            );
            let mut t = Tree::allocate(&shop);
            for cap in [best - 1, best, best + 3] {
                for mut fuel in [k % 7, 10000] {
                    if !t.initialize(cap) {
                        assert!(cap < best);
                        continue;
                    }
                    let orig = t.w.clone();
                    let result = t.screen(&mut Filter::default(), false, &mut || {
                        if fuel == 0 {
                            return true;
                        }
                        fuel -= 1;
                        false
                    });
                    assert!(!t.trail.active && t.trail.changes.is_empty());
                    if result == Some(false) {
                        assert!(cap < best, "case {k} cap {cap}");
                        rejected += 1;
                    } else if cap >= best {
                        if orig != t.w {
                            tightened += 1
                        }
                        // Any retained root restrictions must still allow
                        // a complete extension at this cap.
                        let mut plan = Schedule::new(j * m);
                        let mut engine = learn::Engine::new(&shop, cap, &plan);
                        engine.install_windows(t.w.iter().map(|w| (w.r, w.q)));
                        assert!(matches!(engine.solve(|| false), Outcome::Witness));
                        assert!(engine.witness(&mut plan).unwrap() <= cap);
                    }
                }
            }
        }
        assert!(rejected > 100 && tightened > 100);
    }

    #[test]
    fn optional_envelope_has_a_real_overloading_task() {
        let mut rng = Rng(90);
        for n in 2usize..=64 {
            let mut f = Filter {
                base: n.next_power_of_two(),
                ..Filter::default()
            };
            f.tree.resize(2 * f.base, Node::default());
            for i in 0..n {
                f.tasks
                    .push((rng.index(250) as u32, 0, 1 + rng.index(12) as u32, i));
            }
            f.tasks.sort_unstable();
            let mut modes = vec![0; n];
            for _ in 0..100 {
                let j = rng.index(n);
                modes[j] = rng.index(3) as u8;
                f.set(j, modes[j]);
                let finish = |extra| {
                    f.tasks
                        .iter()
                        .enumerate()
                        .fold(0u32, |end, (i, &(r, _, p, _))| {
                            if modes[i] == 1 || extra == i {
                                end.max(r) + p
                            } else {
                                end
                            }
                        })
                };
                let mandatory = finish(NIL);
                let optional = (0..n)
                    .filter(|&i| modes[i] == 2)
                    .map(finish)
                    .max()
                    .unwrap_or(0);
                let root = f.tree[1];
                assert_eq!(root.end, mandatory);
                assert_eq!(root.delayed.0.max(mandatory), optional.max(mandatory));
                if root.delayed.0 > mandatory {
                    assert_eq!(modes[root.delayed.1], 2);
                    assert_eq!(finish(root.delayed.1), optional);
                }
            }
        }
    }
}
