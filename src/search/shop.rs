//! Exact bounds and critical-path local search for fixed-order job shops.
//! Only certify a bound when all machine arcs and terminal operations match.
use super::{kernels::call, *};

mod bottleneck;
mod dense;

use bottleneck::Start;
pub(crate) mod certify;
mod learn;
mod lns;
mod orders;
use orders::Orders;
mod proof;
mod relax;
mod sparse;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

pub(super) struct Exchange {
    lower: AtomicU32,
    upper: AtomicU32,
    elite: std::sync::Mutex<Elite>,
    large: std::sync::OnceLock<Option<dense::Prepared>>,
}
impl Exchange {
    pub(super) fn new() -> Self {
        Self {
            lower: AtomicU32::new(0),
            upper: AtomicU32::new(u32::MAX),
            elite: std::sync::Mutex::new(Elite::default()),
            large: std::sync::OnceLock::new(),
        }
    }
}
#[derive(Default)]
struct Elite {
    before: Vec<usize>,
    after: Vec<usize>,
}
impl Elite {
    fn save(&mut self, plan: &Schedule) {
        self.before.clone_from(&plan.before);
        self.after.clone_from(&plan.after);
    }
    fn restore(&self, plan: &mut Schedule) {
        plan.before.copy_from_slice(&self.before);
        plan.after.copy_from_slice(&self.after);
    }
}
const NIL: usize = usize::MAX;
#[derive(Clone, Copy)]
struct Task {
    start: usize,
    end: usize,
    machine: usize,
    job: usize,
    next: usize,
    prev: usize,
    duration: u32,
}

struct Shop {
    tasks: Vec<Task>,
    by_machine: Vec<Vec<usize>>,
    bound: u32,
}

impl Shop {
    // Policy for restarts, never a correctness or proof eligibility test.
    fn prefer_sparse(&self) -> bool {
        self.by_machine
            .iter()
            .any(|m| m.len().saturating_mul(m.len() - 1) / 2 > 512)
            || self.tasks.len() > 1024
    }
    // Detect an upstream and downstream stage without inspecting names
    // or reference scores. Machines may occur in only one of the halves.
    fn staged(&self) -> bool {
        let split = self.by_machine.len() / 2;
        if split == 0 {
            return false;
        }
        let mut side = vec![0; self.by_machine.len()];
        for (root, t) in self.tasks.iter().enumerate() {
            if t.prev != NIL {
                continue;
            }
            let mut i = root;
            let mut k = 0;
            while i != NIL {
                let v = &mut side[self.tasks[i].machine];
                *v |= if k < split { 1 } else { 2 };
                if *v == 3 {
                    return false;
                }
                k += 1;
                i = self.tasks[i].next;
            }
            if k != self.by_machine.len() {
                return false;
            }
        }
        true
    }
    fn recognize(m: &Model) -> Option<Self> {
        let n = m.intervals.len();
        let &[(root, false)] = m.objectives.as_slice() else {
            return None;
        };
        let ends = call(m, root, "max")?;
        if m.lists.is_empty()
            || m.vars.len() != 3 * n
            || m.lists.iter().map(Vec::len).sum::<usize>() != n
            || m.lengths.iter().any(Option::is_some)
        {
            return None;
        }
        let mut id = vec![NIL; m.nodes.len()];
        for (i, v) in m.vars.iter().enumerate() {
            id[v.node] = i;
        }
        let mut tasks = Vec::with_capacity(n);
        let mut endpoint = vec![NIL; m.nodes.len()];
        for (i, &(a, z)) in m.intervals.iter().enumerate() {
            let (start, end) = (id[a], id[z]);
            if m.vars[start].lo != 0. || m.vars[end].lo != 0. {
                return None;
            }
            tasks.push(Task {
                start,
                end,
                machine: NIL,
                job: NIL,
                next: NIL,
                prev: NIL,
                duration: u32::MAX,
            });
            endpoint[a] = i;
            endpoint[z] = i;
        }
        let mut machine_pos = vec![(NIL, NIL); m.vars.len()];
        let mut by_machine = vec![];
        for (l, list) in m.lists.iter().enumerate() {
            if list.len() < 2 {
                return None;
            }
            for (k, &p) in list.iter().enumerate() {
                machine_pos[p] = (l, k);
            }
            by_machine.push(vec![NIL; list.len()]);
        }
        let mut arcs = vec![false; m.vars.len()];
        for &c in &m.constraints {
            if kernels::number(m, c) == Some(1.) {
                continue;
            }
            if let Op::Machine(l) = m.nodes[c].op {
                let list = m.lists.get(l)?;
                let (slots, pairs) = m.nodes[c].args.split_at(list.len());
                if pairs.len() != 2 * list.len()
                    || slots
                        .iter()
                        .zip(list)
                        .any(|(&s, &v)| m.vars[v].node != s || arcs[v])
                {
                    return None;
                }
                for &v in &list[..list.len() - 1] {
                    arcs[v] = true
                }
                for (j, pair) in pairs.as_chunks::<2>().0.iter().enumerate() {
                    let i = endpoint[pair[0]];
                    if m.intervals.get(i) != Some(&(pair[0], pair[1])) || tasks[i].machine != NIL {
                        return None;
                    }
                    tasks[i].machine = l;
                    tasks[i].job = j;
                    by_machine[l][j] = i;
                }
                continue;
            }
            if let Some(&[diff, rhs]) = call(m, c, "==") {
                let &[z, a] = call(m, diff, "-")? else {
                    return None;
                };
                let i = endpoint[a];
                let d = kernels::number(m, rhs)?;
                if *m.intervals.get(i)? != (a, z)
                    || !(0.0..=1e9).contains(&d)
                    || d.fract() != 0.
                    || tasks[i].duration != u32::MAX
                {
                    return None;
                }
                tasks[i].duration = d as u32;
                continue;
            }
            let &[a, b] = call(m, c, "<=")? else {
                return None;
            };
            let (i, j) = (endpoint[a], endpoint[b]);
            if i != NIL && j != NIL {
                if i == j && m.intervals[i] == (a, b) {
                    continue;
                }
                if m.intervals[i].1 != a
                    || m.intervals[j].0 != b
                    || tasks[i].next != NIL
                    || tasks[j].prev != NIL
                {
                    return None;
                }
                tasks[i].next = j;
                tasks[j].prev = i;
                continue;
            }
            let (left, right) = (&m.nodes[a], &m.nodes[b]);
            if !matches!(left.op, Op::At(_)) || !matches!(right.op, Op::At(_)) {
                return None;
            }
            let index = id[left.args[0]];
            let &(l, pos) = machine_pos.get(index)?;
            let list = m.lists.get(l)?;
            if list.get(pos + 1) != Some(&id[right.args[0]])
                || arcs[index]
                || left.args.len() != list.len() + 1
                || right.args.len() != left.args.len()
            {
                return None;
            }
            arcs[index] = true;
            for (j, (&z, &a)) in left.args[1..].iter().zip(&right.args[1..]).enumerate() {
                let i = endpoint[z];
                if m.intervals.get(i) != Some(&(a, z)) {
                    return None;
                }
                let t = &mut tasks[i];
                if pos == 0 {
                    if t.machine != NIL {
                        return None;
                    }
                    t.machine = l;
                    t.job = j;
                }
                if by_machine[l][j] != NIL && by_machine[l][j] != i {
                    return None;
                }
                by_machine[l][j] = i;
            }
        }
        let horizon = tasks
            .iter()
            .try_fold(0_u32, |s, t| s.checked_add(t.duration))?;
        if horizon == u32::MAX
            || tasks.iter().any(|t| {
                t.machine == NIL
                    || (t.duration == 0 && t.next != NIL)
                    || m.vars[t.end].hi < horizon as f64
                    || m.vars[t.start].hi < horizon as f64
            })
        {
            return None;
        }
        let mut bound = 0;
        for (l, list) in m.lists.iter().enumerate() {
            if list[..list.len() - 1].iter().any(|&idx| !arcs[idx]) {
                return None;
            }
            bound = bound.max(by_machine[l].iter().map(|&i| tasks[i].duration).sum());
        }
        // Walk backward from objective roots. Every operation must feed one
        // terminal and every job must be acyclic.
        let mut visited = vec![false; n];
        for &z in ends {
            let mut i = endpoint[z];
            if m.intervals.get(i)?.1 != z || tasks[i].next != NIL {
                return None;
            }
            let mut time = 0;
            while i != NIL {
                if visited[i] {
                    return None;
                }
                visited[i] = true;
                time += tasks[i].duration;
                i = tasks[i].prev;
            }
            bound = bound.max(time);
        }
        visited.iter().all(|&v| v).then_some(Self {
            tasks,
            by_machine,
            bound,
        })
    }
}

struct Schedule {
    before: Vec<usize>,
    after: Vec<usize>,
    finish: Vec<u32>,
    queue: Vec<usize>,
    degree: Vec<u8>,
    tail: Vec<u32>,
}
impl Schedule {
    fn new(n: usize) -> Self {
        Self {
            before: vec![NIL; n],
            after: vec![NIL; n],
            finish: vec![0; n],
            queue: Vec::with_capacity(n),
            degree: vec![0; n],
            tail: vec![0; n],
        }
    }
    fn link(&mut self, a: usize, b: usize) {
        if a != NIL {
            self.after[a] = b
        }
        if b != NIL {
            self.before[b] = a
        }
    }
    // Topological longest paths in the two-successor graph. Incomplete
    // traversal rejects a cyclic ordering without touching the incumbent.
    fn evaluate(&mut self, tasks: &[Task]) -> Option<(u32, usize)> {
        self.queue.clear();
        for (i, t) in tasks.iter().enumerate() {
            self.finish[i] = t.duration;
            self.degree[i] = (t.prev != NIL) as u8 + (self.before[i] != NIL) as u8;
            if self.degree[i] == 0 {
                self.queue.push(i)
            }
        }
        let mut last = (0, 0);
        for k in 0..tasks.len() {
            let i = *self.queue.get(k)?;
            let end = self.finish[i];
            if end > last.0 {
                last = (end, i)
            }
            for j in [tasks[i].next, self.after[i]] {
                if j != NIL {
                    self.finish[j] = self.finish[j].max(end + tasks[j].duration);
                    self.degree[j] -= 1;
                    if self.degree[j] == 0 {
                        self.queue.push(j)
                    }
                }
            }
        }
        for &i in self.queue.iter().rev() {
            self.tail[i] = tasks[i].duration
                + at(&self.tail, tasks[i].next).max(at(&self.tail, self.after[i]));
        }
        self.queue.clear();
        Some(last)
    }
    fn serial(
        &mut self,
        tasks: &[Task],
        remaining: &[u32],
        ready: &mut [usize],
        first: &mut [usize],
        rank: &mut [(bool, u32)],
        ranked: bool,
    ) {
        // Serial generation. Preserve earlier jobs' start times, filling
        // unused machine gaps before appending to the end of a queue.

        if ranked {
            for &i in ready.iter() {
                let mut j = i;
                for _ in 0..first.len() / 2 {
                    if j == NIL {
                        break;
                    }
                    j = tasks[j].next;
                }
                let back = at(remaining, j);
                let front = remaining[i] - back;
                rank[i] = if front <= back {
                    (false, front)
                } else {
                    (true, u32::MAX - back)
                }
            }
            ready.sort_unstable_by_key(|&i| rank[i]);
        }
        first.fill(NIL);
        for &job in ready.iter() {
            let mut i = job;
            let mut end = 0;
            while i != NIL {
                let Task {
                    machine: m,
                    duration: p,
                    next,
                    ..
                } = tasks[i];
                let mut prev = NIL;
                let mut cur = first[m];
                while cur != NIL && end + p > self.finish[cur] - tasks[cur].duration {
                    end = end.max(self.finish[cur]);
                    prev = cur;
                    cur = self.after[cur];
                }
                if prev == NIL {
                    first[m] = i
                }
                self.link(prev, i);
                self.link(i, cur);
                end += p;
                self.finish[i] = end;
                i = next;
            }
        }
    }

    fn export(&self, m: &Model, tasks: &[Task], x: &mut [f64]) {
        for (i, t) in tasks.iter().enumerate() {
            x[t.start] = (self.finish[i] - t.duration) as f64;
            x[t.end] = self.finish[i] as f64;
            if self.before[i] == NIL {
                let mut cur = i;
                for &slot in &m.lists[t.machine] {
                    x[slot] = tasks[cur].job as f64;
                    cur = self.after[cur];
                }
            }
        }
    }
}

fn at(v: &[u32], i: usize) -> u32 {
    if i == NIL { 0 } else { v[i] }
}

#[derive(Clone, Copy)]
struct Move {
    a: usize, // operation to move
    b: usize, // operation crossed last
    later: bool,
}

impl Schedule {
    fn wake(&mut self, i: usize) {
        if i != NIL && self.degree[i] == 0 {
            self.degree[i] = 1;
            self.queue.push(i);
        }
    }

    // Recompute only nodes reached by changed labels. A node may be
    // revisited when job and machine paths reconverge at different depths.
    fn repair<const REV: bool>(&mut self, tasks: &[Task], seeds: [usize; 3]) -> u64 {
        self.repair_until::<REV>(tasks, seeds, usize::MAX).unwrap()
    }
    fn repair_until<const REV: bool>(
        &mut self,
        tasks: &[Task],
        seeds: [usize; 3],
        limit: usize,
    ) -> Option<u64> {
        for i in seeds {
            self.wake(i)
        }
        let mut pos = 0;
        while pos < self.queue.len() {
            if pos == limit {
                return None;
            }
            let i = self.queue[pos];
            self.degree[i] = 0;
            pos += 1;
            let t = tasks[i];
            let (v, a, b, x, y) = if REV {
                (
                    &mut self.tail,
                    t.next,
                    self.after[i],
                    t.prev,
                    self.before[i],
                )
            } else {
                (
                    &mut self.finish,
                    t.prev,
                    self.before[i],
                    t.next,
                    self.after[i],
                )
            };
            let new = at(v, a).max(at(v, b)).saturating_add(t.duration);
            if new != v[i] {
                v[i] = new;
                self.wake(x);
                self.wake(y);
            }
        }
        self.queue.clear();
        Some(pos as u64)
    }

    fn rotate(&mut self, mv: Move) -> ([usize; 3], [usize; 3]) {
        let Move { a, b, later } = mv;
        let (p, q) = (self.before[a], self.after[a]);
        self.link(p, q);
        let (left, right) = if later {
            (b, self.after[b])
        } else {
            (self.before[b], b)
        };
        self.link(left, a);
        self.link(a, right);
        ([q, a, right], [p, a, left])
    }
    fn insert(&mut self, tasks: &[Task], mv: Move) -> u64 {
        let (heads, tails) = self.rotate(mv);
        self.repair::<false>(tasks, heads) + self.repair::<true>(tasks, tails)
    }

    // Score paths intersecting the reordered segment. Paths bypassing it
    // cannot get longer. This is a ranking estimate, never a certificate.
    #[cfg(test)]
    fn estimate(&self, t: &[Task], window: &[usize], later: bool) -> u32 {
        let mut end = at(&self.finish, self.before[window[0]]);
        let mut bound = 0;
        let len = window.len();
        for k in 0..len {
            let i = window[if later {
                if k + 1 == len { 0 } else { k + 1 }
            } else if k == 0 {
                len - 1
            } else {
                k - 1
            }];
            end = end
                .max(at(&self.finish, t[i].prev))
                .saturating_add(t[i].duration);
            bound = bound.max(end.saturating_add(at(&self.tail, t[i].next)));
        }
        bound.max(end.saturating_add(at(&self.tail, self.after[window[len - 1]])))
    }
}

// Max-plus summary of a chain. Given entering time x the exit time
// is max(x+p, r) and the largest path to a job exit is max(x+q, c).
// Composition is associative. A growing prefix and suffix suffice for
// every boundary insertion, without rescanning crossed operations.
#[derive(Clone, Copy, Default)]
struct Segment {
    p: u32,
    r: u32,
    q: u32,
    c: u32,
}
impl Segment {
    fn one(t: Task, plan: &Schedule) -> Self {
        let p = t.duration;
        let r = at(&plan.finish, t.prev) + p;
        let tail = at(&plan.tail, t.next);
        Self {
            p,
            r,
            q: p + tail,
            c: r.saturating_add(tail),
        }
    }
    fn then(self, b: Self) -> Self {
        Self {
            p: self.p + b.p,
            r: self.r.saturating_add(b.p).max(b.r),
            q: self.q.max(self.p.saturating_add(b.q)),
            c: self.c.max(b.c).max(self.r.saturating_add(b.q)),
        }
    }
    fn score(self, left: u32, right: u32) -> u32 {
        self.c.max(left.saturating_add(self.q)).max(
            self.r
                .max(left.saturating_add(self.p))
                .saturating_add(right),
        )
    }
}

// Counts are a search heuristic only. A tight machine arc lies on as
// many longest paths as there are tight prefixes times tight suffixes.
// Recompute intermittently, using positive durations as a topological key.
#[derive(Default)]
struct CriticalPaths {
    order: Vec<usize>,
    counts: Vec<(u32, u32)>,
}
impl CriticalPaths {
    fn sample(&mut self, t: &[Task], p: &Schedule, end: u32) {
        self.order.clear();
        self.counts.resize(t.len(), (0, 0));
        self.counts.fill((0, 0));
        self.order.extend((0..t.len()).filter(|&j| {
            p.finish[j] - t[j].duration == end.saturating_sub(p.tail[j]) && p.tail[j] <= end
        }));
        self.order.sort_unstable_by_key(|&j| p.finish[j]);
        for &j in &self.order {
            let mut n = 0u32;
            for i in [p.before[j], t[j].prev] {
                if i != NIL && p.finish[i] == p.finish[j] - t[j].duration {
                    n = n.saturating_add(self.counts[i].0);
                }
            }
            self.counts[j].0 = n.max(1);
        }
        for &j in self.order.iter().rev() {
            let mut n = 0u32;
            for i in [p.after[j], t[j].next] {
                if i != NIL && p.finish[j] == p.finish[i] - t[i].duration {
                    n = n.saturating_add(self.counts[i].1);
                }
            }
            self.counts[j].1 = n.max(1);
        }
    }
    fn weight(&self, t: &[Task], p: &Schedule, a: usize, b: usize) -> u64 {
        if a == NIL || b == NIL || p.finish[a] != p.finish[b] - t[b].duration {
            return 0;
        }
        u64::from(self.counts[a].0) * u64::from(self.counts[b].1)
    }
}

struct Local {
    paths: Option<CriticalPaths>,
    policy: Option<bottleneck::Policy>,
    forbidden: Vec<(usize, usize, usize)>,
    narrow: bool,
    extend: bool,
    block: Vec<usize>,
    terminals: Vec<usize>,
    rng: Rng,
}

impl Local {
    fn forbid(&mut self, plan: &Schedule, mv: Move, until: usize) {
        let (a, b) = (mv.a, mv.b);
        let (u, v) = if mv.later {
            (b, plan.after[b])
        } else {
            (plan.before[b], b)
        };
        for (j, k) in [(plan.before[a], a), (a, plan.after[a]), (u, v)] {
            if j != NIL && k != NIL {
                self.forbidden.push((j, k, until));
            }
        }
    }
    fn terminal(&mut self, plan: &Schedule) -> (u32, usize) {
        let mut best = (0, 0);
        let mut count = 0;
        for &i in &self.terminals {
            let end = plan.finish[i];
            if end > best.0 {
                best = (end, i);
                count = 1;
            } else if end == best.0 {
                count += 1;
                if self.rng.index(count) == 0 {
                    best.1 = i
                }
            }
        }
        best
    }

    fn choose(
        &mut self,
        t: &[Task],
        plan: &Schedule,
        mut i: usize,
        step: usize,
        best: u32,
        run: &mut Run<'_>,
    ) -> Option<Move> {
        self.forbidden.retain(|&(_, _, until)| until > step);
        let mut selected = None;
        let mut value = u32::MAX;
        let mut ties = 0;
        let mut coverage = 0;
        let sampled = self.paths.as_mut().filter(|_| step % 64 == 31);
        let sampled = sampled.map(|paths| {
            paths.sample(t, plan, plan.finish[i]);
            &*paths
        });
        let mut consider = |a: usize, b: usize, later: bool, score: u32, rng: &mut Rng| {
            if score > value {
                return;
            }
            let left = plan.before[a];
            let right = plan.after[a];
            let (u, v) = if later {
                (b, plan.after[b])
            } else {
                (plan.before[b], b)
            };
            if score >= best
                && self.forbidden.iter().any(|&(j, k, _)| {
                    (j == left && k == right) || (j == u && k == a) || (j == a && k == v)
                })
            {
                return;
            }
            let hit = sampled.map_or(0, |p| {
                p.weight(t, plan, left, a)
                    .max(p.weight(t, plan, a, right))
                    .max(p.weight(t, plan, u, v))
            });
            if score == value && hit < coverage {
                return;
            }
            if score < value || hit > coverage {
                coverage = hit;
                value = score;
                ties = 0
            }
            ties += 1;
            if rng.index(ties) == 0 {
                selected = Some(Move { a, b, later })
            }
        };
        loop {
            self.block.clear();
            self.block.push(i);
            loop {
                let p = plan.before[i];
                let start = plan.finish[i] - t[i].duration;
                if p == NIL
                    || plan.finish[p] != start
                    || (t[i].prev != NIL
                        && plan.finish[t[i].prev] == start
                        && self.rng.index(2) == 0)
                {
                    break;
                }
                self.block.push(p);
                i = p;
            }
            self.block.reverse();
            let n = self.block.len();
            // Move a boundary operation inward or an interior one outward.
            // A path from the crossed segment to a moved operation (or
            // vice versa) would contradict the strict head/tail test.
            let mut middle = [Segment::default(); 2];
            for len in 2..=if self.narrow { n.min(2) } else { n } {
                for (side, start) in [0, n - len]
                    .into_iter()
                    .take(if len == n { 1 } else { 2 })
                    .enumerate()
                {
                    let window = &self.block[start..start + len];
                    let (x, y) = (window[0], window[len - 1]);
                    if self.narrow
                        && !(start == 0 && t[x].prev != NIL || start + len == n && t[y].next != NIL)
                    {
                        continue;
                    }
                    let first = Segment::one(t[x], plan);
                    let last = Segment::one(t[y], plan);
                    let mid = middle[side];
                    middle[side] = if side == 0 {
                        mid.then(last)
                    } else {
                        first.then(mid)
                    };
                    if self
                        .policy
                        .as_ref()
                        .is_some_and(|p| p.locked[x] || p.locked[y])
                    {
                        continue;
                    }
                    for later in [true, false] {
                        if len == 2 && !later {
                            continue;
                        }
                        if later {
                            if plan.tail[y] <= at(&plan.tail, t[x].next) {
                                continue;
                            }
                        } else if plan.finish[x] <= at(&plan.finish, t[y].prev) {
                            continue;
                        }
                        if run.probes + 1 >= run.opt.iterations {
                            return selected;
                        }
                        run.probes += 1;
                        let rotated = if later {
                            mid.then(last).then(first)
                        } else {
                            last.then(first).then(mid)
                        };
                        let score = rotated.score(
                            at(&plan.finish, plan.before[x]),
                            at(&plan.tail, plan.after[y]),
                        );
                        #[cfg(test)]
                        assert_eq!(score, plan.estimate(t, window, later));
                        let (a, b) = if later { (x, y) } else { (y, x) };
                        consider(a, b, later, score, &mut self.rng);
                    }
                }
            }
            if self.extend && !self.narrow && n > 1 {
                // Continue a boundary rotation past a non-tight machine
                // arc. The crossed chain still admits a constant-time
                // max-plus update per extra position.
                for later in [true, false] {
                    let a = if later {
                        self.block[0]
                    } else {
                        self.block[n - 1]
                    };
                    if self.policy.as_ref().is_some_and(|p| p.locked[a]) {
                        continue;
                    }
                    // The full window was visited on side zero only.
                    // Complete the other summary with the missing first task.
                    let mut mid = if later {
                        middle[0]
                    } else {
                        Segment::one(t[self.block[0]], plan).then(middle[1])
                    };
                    let mut b = if later {
                        self.block[n - 1]
                    } else {
                        self.block[0]
                    };
                    for _ in 0..20 {
                        b = if later { plan.after[b] } else { plan.before[b] };
                        if b == NIL || self.policy.as_ref().is_some_and(|p| p.locked[b]) {
                            break;
                        }
                        let one = Segment::one(t[b], plan);
                        mid = if later { mid.then(one) } else { one.then(mid) };
                        if (later && plan.tail[b] <= at(&plan.tail, t[a].next))
                            || (!later && plan.finish[b] <= at(&plan.finish, t[a].prev))
                        {
                            break;
                        }
                        if run.probes + 1 >= run.opt.iterations {
                            return selected;
                        }
                        run.probes += 1;
                        let first = Segment::one(t[a], plan);
                        let rotated = if later {
                            mid.then(first)
                        } else {
                            first.then(mid)
                        };
                        let (x, y) = if later { (a, b) } else { (b, a) };
                        let score = rotated.score(
                            at(&plan.finish, plan.before[x]),
                            at(&plan.tail, plan.after[y]),
                        );
                        #[cfg(test)]
                        {
                            let mut window = vec![x];
                            while *window.last().unwrap() != y {
                                window.push(plan.after[*window.last().unwrap()]);
                            }
                            assert_eq!(score, plan.estimate(t, &window, later));
                        }
                        consider(a, b, later, score, &mut self.rng);
                    }
                }
            }
            i = t[i].prev;
            if i == NIL {
                break;
            }
        }
        selected
    }
}

fn publish(
    run: &mut Run<'_>,
    plan: &Schedule,
    shop: &Shop,
    cost: u32,
    x: &mut [f64],
    exchange: &Exchange,
) -> Result<()> {
    plan.export(run.m, &shop.tasks, x);
    let score = run.m.score(&run.m.full(x)?)?;
    if score != [0., cost as f64] {
        return Err("schedule verification failed".into());
    }
    run.observe(&score, x);
    if cost < exchange.upper.load(Relaxed) {
        let mut global = exchange
            .elite
            .lock()
            .map_err(|_| "failed to share job-shop order")?;
        if cost < exchange.upper.load(Relaxed) {
            global.save(plan);
            exchange.upper.store(cost, Relaxed);
        }
    }
    Ok(())
}

fn remaining_work(shop: &Shop) -> Vec<u32> {
    let tasks = &shop.tasks;
    // Most work remaining first provides an informed initial conflict order.
    let n = tasks.len();
    let mut remaining = vec![0u32; n];
    for (i, t) in tasks.iter().enumerate() {
        if t.next == NIL {
            let mut j = i;
            let mut sum = 0;
            while j != NIL {
                sum += tasks[j].duration;
                remaining[j] = sum;
                j = tasks[j].prev;
            }
        }
    }
    remaining
}
fn initial_bound(shop: &Shop) -> (Vec<u32>, u32) {
    let (remaining, lower) = load_bound(shop);
    let (_, lower) = relax::strengthen(shop, &remaining, lower);
    (remaining, lower)
}
fn load_bound(shop: &Shop) -> (Vec<u32>, u32) {
    let tasks = &shop.tasks;
    let n = tasks.len();
    let remaining = remaining_work(shop);
    // Machine release/load/delivery bound. Consider every suffix of
    // release times intersected with each distinct tail threshold.
    let mut release = vec![0; n];
    for (i, t) in tasks.iter().enumerate() {
        if t.prev == NIL {
            let mut j = i;
            while j != NIL {
                release[j] = remaining[i] - remaining[j];
                j = tasks[j].next;
            }
        }
    }
    let mut lower = shop.bound;
    // Insert in decreasing delivery time. At each threshold the root
    // gives max_r(r + work released at or after r) among active leaves.
    // The two fields encode the completion map t -> max(t + work, end).
    let mut ready = Vec::new();
    let mut tree = Vec::new();
    for ids in &shop.by_machine {
        let size = ids.len().next_power_of_two();
        tree.clear();
        tree.resize(size * 2, (0u32, 0u32));
        ready.clear();
        ready.extend(ids.iter().map(|&i| (i, 0)));
        ready.sort_unstable_by_key(|&(i, _)| release[i]);
        for (k, row) in ready.iter_mut().enumerate() {
            row.1 = size + k;
        }
        ready.sort_unstable_by_key(|&(i, _)| std::cmp::Reverse(remaining[i] - tasks[i].duration));
        for &(i, mut k) in &ready {
            let p = tasks[i].duration;
            tree[k] = (p, release[i] + p);
            while k > 1 {
                k /= 2;
                let (x, a) = tree[2 * k];
                let (y, b) = tree[2 * k + 1];
                tree[k] = (x + y, a.saturating_add(y).max(b));
            }
            lower = lower.max(tree[1].1.saturating_add(remaining[i] - p));
        }
    }
    (remaining, lower)
}

pub(super) fn search(
    run: &mut Run<'_>,
    shared: Option<&Exchange>,
    worker: usize,
) -> Result<Option<bool>> {
    let m = run.m;
    if m.intervals.len() > 8192 {
        // Scope immutable preparation to this solve. No worker publishes
        // provisional schedules or uses a peer as a proof premise.
        let private = Exchange::new();
        let cache = &shared.unwrap_or(&private).large;
        return cache
            .get_or_init(|| Shop::recognize(m).map(dense::Prepared::new))
            .as_ref()
            .map(|p| dense::search(run, p, worker))
            .transpose();
    }
    let Some(shop) = Shop::recognize(m) else {
        return Ok(None);
    };
    let private = Exchange::new();
    let exchange = shared.unwrap_or(&private);

    let tasks = &shop.tasks;
    let n = tasks.len();

    let mut plan = Schedule::new(n);
    let mut local = Local {
        paths: (run.opt.time_limit.is_some()
            && n <= 2500
            && tasks.iter().all(|t| t.duration > 0)
            && std::env::var("EDGESOLVER_CRITICAL_PATHS").is_ok_and(|v| v == "1"))
        .then(CriticalPaths::default),
        policy: None,
        forbidden: Vec::with_capacity(64),
        narrow: false,
        extend: false,
        block: Vec::with_capacity(n),
        terminals: tasks
            .iter()
            .enumerate()
            .filter_map(|(i, t)| (t.next == NIL).then_some(i))
            .collect(),
        rng: Rng(run.opt.seed),
    };
    let mut x = vec![0.; m.vars.len()];
    let mut ready: Vec<usize> = Vec::with_capacity(n);
    let mut free = vec![0_u32; shop.by_machine.len()];
    let mut tail = vec![NIL; free.len()];
    let mut first = vec![NIL; free.len()];
    let mut rank = vec![(false, 0); n];
    let mut best = u32::MAX;
    let mut attempted = false;
    let mut elite = Elite::default();
    let varied = worker % 2 == 1;
    let wide = shop.prefer_sparse();
    let staged = shop.staged();
    let mut repair =
        (!wide && learn::Engine::eligible(&shop)).then(|| lns::Repair::new(&shop, run.opt.seed));
    let mut sparse = (wide || repair.is_none()).then(|| sparse::Sparse::new(&shop, run.opt.seed));
    let (remaining, lower) = initial_bound(&shop);
    if wide {
        local.policy = Some(bottleneck::Policy::new(
            &shop,
            &remaining,
            worker,
            run.opt.seed,
        ));
    }
    exchange.lower.fetch_max(lower, Relaxed);
    for start in 0..run.opt.starts {
        if run.done() {
            break;
        }
        run.starts += 1;
        let mode = local.policy.as_mut().map_or(
            [Start::Forward, Start::Forward, Start::Own, Start::Peer][start % 4],
            |p| p.next(staged),
        );
        local.extend = wide && (worker > 0 || start > 0) && (!staged || worker % 2 == 1);
        let backward = mode == Start::Backward;
        if matches!(mode, Start::Own | Start::Peer)
            || (start > 0 && matches!(mode, Start::Tail | Start::Head))
        {
            if shared.is_some() && mode != Start::Own {
                exchange
                    .elite
                    .lock()
                    .map_err(|_| "failed to read job-shop order")?
                    .restore(&mut plan);
            } else {
                elite.restore(&mut plan);
            }
            if matches!(mode, Start::Peer | Start::Own) {
                if let Some(r) = &mut sparse {
                    // Keep unperturbed restarts in the portfolio for mixed routes.
                    if staged || (start % 4 == 3 && (worker == 0 || start % 16 == 15)) {
                        r.attempt(&shop, &mut plan, run)?;
                    }
                } else if start % 4 == 3
                    && let Some(r) = &mut repair
                {
                    r.attempt(&shop, &mut plan, run, exchange)?;
                }
            }
            if run.probes >= run.opt.iterations {
                break;
            }
            local.narrow = varied && start % 8 == 6;
            local.forbidden.clear();
        } else {
            ready.clear();
            free.fill(0);
            tail.fill(NIL);
            local.forbidden.clear();
            local.narrow = if wide && (mode != Start::Forward || !staged) {
                false
            } else {
                start % 3 != 1
            };
            plan.after.fill(NIL);
            for (i, t) in tasks.iter().enumerate() {
                if (if backward { t.next } else { t.prev }) == NIL {
                    ready.push(i)
                }
            }
            if !staged && wide && start == 0 && worker == 3 {
                let policy = local.policy.as_mut().unwrap();
                policy.balanced(&shop, &mut plan, &remaining, &mut tail, &mut free);
                ready.clear();
            }
            if staged && !backward && (wide || (n >= 300 && varied)) && start % 4 == 1 {
                local.rng.shuffle(&mut ready);
                plan.serial(
                    tasks,
                    &remaining,
                    &mut ready,
                    &mut first,
                    &mut rank,
                    (start / 4 + worker).is_multiple_of(2),
                );
                ready.clear();
            }
            while !ready.is_empty() {
                let release = |i: usize| {
                    let t = &tasks[i];
                    free[t.machine].max(at(&plan.finish, if backward { t.next } else { t.prev }))
                };
                let (cut, l) = ready
                    .iter()
                    .map(|&i| (release(i) + tasks[i].duration, tasks[i].machine))
                    .min()
                    .unwrap();
                let mut pick = 0;
                let mut count = 0;
                for (pos, &i) in ready.iter().enumerate() {
                    if tasks[i].machine == l
                        && (release(i) < cut || (tasks[i].duration == 0 && release(i) == cut))
                    {
                        count += 1;
                        let prefer = if start == 0 {
                            if backward {
                                let head = |i: usize| {
                                    local.policy.as_ref().unwrap().head(i) + tasks[i].duration
                                };
                                count == 1 || head(i) > head(ready[pick])
                            } else {
                                count == 1 || remaining[i] > remaining[ready[pick]]
                            }
                        } else {
                            local.rng.index(count) == 0
                        };
                        if prefer {
                            pick = pos
                        }
                    }
                }
                let i = ready.swap_remove(pick);
                let end = release(i) + tasks[i].duration;
                plan.finish[i] = end;
                free[l] = end;
                if backward {
                    plan.link(i, tail[l]);
                    plan.before[i] = NIL;
                } else {
                    plan.link(tail[l], i);
                }
                tail[l] = i;
                let child = if backward {
                    tasks[i].prev
                } else {
                    tasks[i].next
                };
                if child != NIL {
                    ready.push(child)
                }
            }
        }
        if matches!(mode, Start::Head | Start::Tail) {
            local
                .policy
                .as_mut()
                .unwrap()
                .order(&shop, &mut plan, &remaining, mode == Start::Head);
        }
        plan.evaluate(tasks).ok_or("cyclic dispatch")?;
        let patience = local
            .policy
            .as_ref()
            .map_or(if varied && !local.narrow { 3000 } else { 1500 }, |p| {
                p.limit()
            });
        let mut stale = 0;

        let mut local_best = u32::MAX;
        for step in 0..20000 {
            let (cost, i) = local.terminal(&plan);
            if cost < local_best {
                local_best = cost;
                if wide && step > 0 && cost <= best.saturating_add(best / 100) {
                    stale = 0;
                }
                if cost <= exchange.upper.load(Relaxed).saturating_add(cost / 15)
                    && let Some(r) = &mut repair
                {
                    r.remember(cost, &plan)
                }
            }
            if cost < best {
                elite.save(&plan);
                best = cost;
                stale = 0;
                publish(run, &plan, &shop, cost, &mut x, exchange)?;
            } else {
                run.probes += 1;
                stale += 1;
            }
            if exchange.lower.load(Relaxed) >= exchange.upper.load(Relaxed) || run.done() {
                break;
            }
            if wide && step > 0 && step % 256 == 0 && shared.is_some() && !staged {
                let upper = exchange.upper.load(Relaxed);
                if local_best > upper.saturating_add(upper / 70) && stale > 256 {
                    break;
                }
            }
            if stale > patience {
                break;
            }
            let Some(mv) = local.choose(tasks, &plan, i, step, best, run) else {
                break;
            };
            let until = step
                + if wide && !staged && worker == 2 {
                    8 + local.rng.index(9 + n / 24)
                } else if varied {
                    4 + local.rng.index(9 + n / 50)
                } else {
                    5 + local.rng.index(9)
                };
            local.forbid(&plan, mv, until);
            run.visits += plan.insert(tasks, mv);
        }
        if exchange.lower.load(Relaxed) >= exchange.upper.load(Relaxed) || run.done() {
            break;
        }

        if let Some(p) = &mut local.policy {
            p.observe(local_best);
        }
        if !attempted
            && (start == if wide { 0 } else { 2.min(run.opt.starts - 1) }
                || run.probes >= run.opt.iterations / 4)
            && let Some(mut tree) = proof::Tree::new(&shop)
        {
            attempted = true;
            if tree.improve(run, exchange, worker, shared.is_some(), &mut plan, &mut x)? {
                elite.save(&plan);
                best = run.best[1] as u32;
            }
        }
        if exchange.lower.load(Relaxed) >= exchange.upper.load(Relaxed) {
            break;
        }
    }
    let bound = exchange.lower.load(Relaxed);
    run.bound = Some(bound);
    Ok(Some(bound == best))
}

#[cfg(test)]
mod tests;
