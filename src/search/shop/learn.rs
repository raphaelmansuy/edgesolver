//! Lazy explanations for a single makespan decision. Literals are machine
//! orders or time thresholds. Each clause forbids a conjunction of facts.
use super::*;
use proof::Outcome;

type Lit = usize;
#[derive(Clone, Copy, Default)]
struct Time {
    value: u32,
    why: usize,
}

#[derive(Clone, Copy)]
enum Change {
    Root,
    Order(Lit),
    Time(usize, Time, u32),
}
struct Event {
    change: Change,
    level: usize,
    start: usize, // antecedents in arena
}
struct Clause {
    used: u64,
    lits: Vec<Lit>,
}

#[derive(Default)]
struct Scratch {
    rows: Vec<(u32, u32, usize)>,
    by_q: Vec<(u32, usize)>,
    omega: Vec<u64>,
    reasons: Vec<usize>,
}

pub(super) struct Engine<'a> {
    shop: &'a Shop,
    cap: u32,
    bounds: Vec<(usize, u32)>,
    // One sorted vector per signed time. Entries are created only when
    // a learned clause uses that threshold.
    cuts: Vec<Vec<(u32, Lit)>>,
    pub(super) temporal: bool,
    decay: f64,
    pub(super) strong: bool,
    times: Vec<Time>, // head and tail, interleaved
    edges: Vec<(usize, usize)>,
    base: Vec<usize>,
    pred: Orders,
    scratch: Scratch,
    assigned: Vec<usize>,
    events: Vec<Event>,
    arena: Vec<usize>,
    levels: Vec<usize>,
    queue: Vec<usize>,
    dirty: Vec<bool>,
    filter: Vec<u64>,
    propagated: usize,
    clauses: Vec<Clause>,
    watch: Vec<Vec<usize>>,
    activity: Vec<f64>,
    phase: Vec<Lit>,
    bump: f64,
    seen: Vec<bool>,
    reason: Vec<usize>,
    work: Vec<usize>,
    learned: Vec<Lit>,
    pub(super) failures: u64,
    pub(super) jumps: u64,
    pub(super) units: u64,
}

impl<'a> Engine<'a> {
    pub(super) fn eligible(shop: &Shop) -> bool {
        proof::Tree::eligible(shop)
            && shop
                .by_machine
                .iter()
                .map(|m| m.len() * (m.len() - 1))
                .sum::<usize>()
                <= 262144
            && shop.tasks.iter().all(|t| t.duration > 0)
    }
    pub(super) fn new(shop: &'a Shop, cap: u32, guide: &Schedule) -> Self {
        debug_assert!(Self::eligible(shop));
        let n = shop.tasks.len();
        let m = shop.by_machine.len();
        let pairs: usize = shop
            .by_machine
            .iter()
            .map(|m| m.len() * (m.len() - 1))
            .sum();
        let mut edges = Vec::with_capacity(pairs);
        let mut base = Vec::with_capacity(m);
        let mut phase = Vec::with_capacity(pairs / 2);
        for ids in &shop.by_machine {
            base.push(edges.len());
            for (pos, &i) in ids.iter().enumerate() {
                for &j in &ids[..pos] {
                    let l = edges.len();
                    phase.push(if guide.finish[i] < guide.finish[j] {
                        l
                    } else {
                        l ^ 1
                    });
                    edges.extend([(i, j), (j, i)]);
                }
            }
        }
        let k = edges.len();
        let rem = remaining_work(shop);
        let mut times = vec![Time::default(); 2 * n];
        for (i, t) in shop.tasks.iter().enumerate() {
            if t.prev != NIL {
                continue;
            }
            let mut j = i;
            while j != NIL {
                times[2 * j].value = rem[i] - rem[j];
                times[2 * j + 1].value = rem[j] - shop.tasks[j].duration;
                j = shop.tasks[j].next;
            }
        }
        Self {
            shop,
            cap,
            bounds: vec![],
            cuts: vec![vec![]; 2 * n],
            temporal: true,
            decay: 1.015,
            strong: false,
            times,
            edges,
            base,
            scratch: Scratch::default(),
            phase,
            pred: Orders::new(shop),
            assigned: vec![0; k],
            events: vec![Event {
                change: Change::Root,
                level: 0,
                start: 0,
            }],
            arena: vec![],
            levels: vec![],
            queue: (0..m).collect(),
            dirty: vec![true; m],
            filter: vec![0; m.div_ceil(64)],
            propagated: 1,
            clauses: vec![],
            watch: vec![vec![]; k],
            activity: vec![0.; k / 2],
            bump: 1.,
            seen: vec![],
            reason: vec![],
            work: vec![],
            learned: vec![],
            failures: 0,
            jumps: 0,
            units: 0,
        }
    }
    // These cap-conditional facts are permanent at level zero. Never
    // import a speculative window or reuse it at a looser cap.
    pub(super) fn install_windows(&mut self, windows: impl Iterator<Item = (u32, u32)>) {
        debug_assert_eq!(self.events.len(), 1);
        for (i, (r, q)) in windows.enumerate() {
            self.times[2 * i].value = r;
            self.times[2 * i + 1].value = q;
        }
    }
    // The higher local index a owns a consecutive row of 2*a literals.
    fn lit(&self, i: usize, b: usize) -> Lit {
        let t = self.shop.tasks[i];
        let a = t.job;
        debug_assert_ne!(a, b);
        let high = a.max(b);
        self.base[t.machine] + high * (high - 1) + 2 * a.min(b) + usize::from(a < b)
    }
    fn mark(&mut self, m: usize) {
        if !self.dirty[m] {
            self.dirty[m] = true;
            self.queue.push(m)
        }
    }
    fn record(&mut self, change: Change) -> usize {
        let id = self.events.len();
        self.events.push(Event {
            change,
            level: self.levels.len(),
            start: self.arena.len(),
        });
        if !self.levels.is_empty() {
            self.arena.extend_from_slice(&self.reason)
        }
        self.reason.clear();
        id
    }
    fn threshold(&mut self, v: usize, b: u32) -> Lit {
        match self.cuts[v].binary_search_by_key(&b, |e| e.0) {
            Ok(k) => self.cuts[v][k].1,
            Err(k) => {
                let l = self.edges.len() + self.bounds.len();
                let neg = self.cap - self.shop.tasks[v / 2].duration - b + 1;
                self.cuts[v].insert(k, (b, l));
                let k = self.cuts[v ^ 1].partition_point(|e| e.0 < neg);
                self.cuts[v ^ 1].insert(k, (neg, l ^ 1));
                self.bounds.extend([(v, b), (v ^ 1, neg)]);
                self.watch.extend([vec![], vec![]]);
                l
            }
        }
    }
    fn fact(&self, l: Lit) -> usize {
        if l < self.edges.len() {
            return self.assigned[l];
        }
        let (v, b) = self.bounds[l - self.edges.len()];
        let mut t = self.times[v];
        if t.value < b {
            return 0;
        }
        while let Change::Time(_, old, _) = self.events[t.why].change {
            if old.value < b {
                break;
            }
            t = old;
        }
        debug_assert_ne!(t.why, 0);
        t.why
    }
    fn assign(&mut self, l: Lit) -> bool {
        if l >= self.edges.len() {
            let (v, b) = self.bounds[l - self.edges.len()];
            return self.raise(v, b);
        }
        if self.assigned[l] != 0 {
            self.reason.clear();
            return true;
        }
        if self.assigned[l ^ 1] != 0 {
            self.reason.push(self.assigned[l ^ 1]);
            return false;
        }
        let (i, j) = self.edges[l];
        let t = &self.shop.tasks;
        self.pred.set(2 * j, t[i].job, true);
        self.pred.set(2 * i + 1, t[j].job, true);
        self.assigned[l] = self.record(Change::Order(l));
        self.mark(t[i].machine);
        true
    }
    fn raise(&mut self, mut v: usize, mut value: u32) -> bool {
        while value > self.times[v].value {
            let t = self.shop.tasks[v / 2];
            if value + t.duration + self.times[v ^ 1].value > self.cap {
                self.reason.push(self.times[v ^ 1].why);
                return false;
            }
            let why = self.record(Change::Time(v, self.times[v], value));
            self.times[v] = Time { value, why };
            self.mark(t.machine);
            let next = if v & 1 == 0 { t.next } else { t.prev };
            if next == NIL {
                break;
            }
            self.reason.push(why);
            v = 2 * next + (v & 1);
            value += t.duration;
        }
        self.reason.clear();
        true
    }
    fn undo(&mut self, level: usize) {
        if level >= self.levels.len() {
            return;
        }
        let at = self.levels[level];
        self.levels.truncate(level);
        self.arena.truncate(self.events[at].start);
        let t = &self.shop.tasks;
        for ev in self.events.drain(at..).rev() {
            match ev.change {
                Change::Order(l) => {
                    self.assigned[l] = 0;
                    let (i, j) = self.edges[l];
                    self.pred.set(2 * j, t[i].job, false);
                    self.pred.set(2 * i + 1, t[j].job, false);
                }
                Change::Time(v, old, _) => self.times[v] = old,
                Change::Root => unreachable!(),
            }
        }
        self.propagated = self.propagated.min(at);
        self.queue.clear();
        self.dirty.fill(false);
        self.filter.fill(0);
    }

    // Watch two members of each nogood. A watch moves only when true.
    fn boolean(&mut self, l: Lit) -> bool {
        let mut k = 0;
        while k < self.watch[l].len() {
            let id = self.watch[l][k];
            if self.clauses[id].lits[0] == l {
                self.clauses[id].lits.swap(0, 1)
            }
            let c = &self.clauses[id].lits;
            debug_assert_eq!(c[1], l);
            let first = c[0];
            if self.fact(first ^ 1) == 0 {
                if let Some(pos) = (2..c.len()).find(|&i| self.fact(c[i]) == 0) {
                    self.watch[c[pos]].push(id);
                    self.clauses[id].lits.swap(1, pos);
                    self.watch[l].swap_remove(k);
                    continue;
                }
                for &x in &c[1..] {
                    self.reason.push(self.fact(x))
                }
                self.units += 1;
                self.clauses[id].used = self.failures;
                if !self.assign(first ^ 1) {
                    return false;
                }
            }
            k += 1;
        }
        true
    }

    // For each u -> v, every known predecessor of u precedes v,
    // and every successor of v follows u.
    fn transitive(&mut self, l: Lit) -> bool {
        let (u, v) = self.edges[l];
        let t = &self.shop.tasks;
        let ids = &self.shop.by_machine[t[u].machine];
        for (a, b, d) in [(u, v, 0), (v, u, 1)] {
            for k in 0..ids.len().div_ceil(64) {
                let mut bits = self.pred.word(2 * a + d, k) & !self.pred.word(2 * b + d, k);
                while bits != 0 {
                    let p = 64 * k + bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    let x = ids[p];
                    let from = self.lit(x, t[a].job) ^ d;
                    let to = self.lit(x, t[b].job) ^ d;
                    self.reason.extend([self.assigned[l], self.assigned[from]]);
                    if !self.assign(to) {
                        return false;
                    }
                }
            }
        }
        true
    }

    fn machine(&mut self, m: usize) -> bool {
        let mut scratch = std::mem::take(&mut self.scratch);
        let ok = self.machine_scan(m, &mut scratch);
        self.scratch = scratch;
        ok
    }
    fn machine_scan(&mut self, m: usize, scratch: &mut Scratch) -> bool {
        let ids = &self.shop.by_machine[m];
        let ts = &self.shop.tasks;
        // If i before j cannot fit, explain the opposite by just two
        // bounds. Reasons for these bounds remain on the reversible trail.
        for (a, &i) in ids.iter().enumerate() {
            let ri = self.times[2 * i];
            let qi = self.times[2 * i + 1];
            for k in 0..a.div_ceil(64) {
                let mut unknown = self.pred.unknown(i, a, k);
                while unknown != 0 {
                    let b = 64 * k + unknown.trailing_zeros() as usize;
                    unknown &= unknown - 1;
                    let j = ids[b];
                    let sum = ts[i].duration + ts[j].duration;
                    let rj = self.times[2 * j];
                    let qj = self.times[2 * j + 1];
                    if ri.value + sum + qj.value > self.cap {
                        self.reason.extend([ri.why, qj.why]);
                        if !self.assign(self.lit(i, b) ^ 1) {
                            return false;
                        }
                    } else if rj.value + sum + qi.value > self.cap {
                        self.reason.extend([rj.why, qi.why]);
                        if !self.assign(self.lit(i, b)) {
                            return false;
                        }
                    }
                }
            }
        }
        for d in 0..2 {
            let rows = &mut scratch.rows;
            rows.resize(ids.len(), (0, 0, 0));
            for (row, &i) in rows.iter_mut().zip(ids) {
                *row = (self.times[2 * i + d].value, ts[i].duration, i);
            }
            rows.sort_unstable_by_key(|r| r.0);
            for &j in ids {
                let v = 2 * j + d;
                let mut end = 0;
                let mut cut = 0;
                for &(r, p, i) in rows.iter() {
                    if self.pred.has(v, ts[i].job) {
                        if r >= end {
                            cut = r;
                            end = r
                        }
                        end += p;
                    }
                }
                if end > self.times[v].value {
                    for &i in ids {
                        if !self.pred.has(v, ts[i].job) || self.times[2 * i + d].value < cut {
                            continue;
                        }
                        let l = self.lit(i, ts[j].job) ^ d;
                        self.reason.push(self.assigned[l]);
                        if cut > 0 {
                            self.reason.push(self.times[2 * i + d].why)
                        }
                    }
                    if !self.raise(v, end) {
                        return false;
                    }
                }
            }
        }
        self.filter[m / 64] |= 1 << (m % 64);
        true
    }
    // Not-last: if the tasks in a release suffix cannot all finish by
    // j's latest start, at least one must follow j. Its shortest possible
    // tail (including processing) is necessary even without knowing which.
    fn not_last(&mut self, ids: &[usize], d: usize, rows: &[(u32, u32, usize)]) -> bool {
        let t = &self.shop.tasks;
        for &j in ids {
            let v = 2 * j + d;
            let q = self.times[v ^ 1];
            let mut extra = 0;
            let mut tail = u32::MAX;
            for &(r, p, i) in rows.iter().rev() {
                if i == j {
                    continue;
                }
                let after = self.times[(2 * i + d) ^ 1].value + p;
                if after <= q.value {
                    continue;
                }
                tail = tail.min(after);
                extra += p;
                if r + extra + t[j].duration + q.value > self.cap {
                    self.reason.push(q.why);
                    for &(s, dur, k) in rows.iter() {
                        if s < r || j == k {
                            continue;
                        }
                        let other = 2 * k + d;
                        if self.times[other ^ 1].value + dur >= tail {
                            self.reason
                                .extend([self.times[other].why, self.times[other ^ 1].why]);
                        }
                    }
                    if !self.raise(v ^ 1, tail) {
                        return false;
                    }
                    break;
                }
            }
        }
        true
    }

    fn edges(&mut self, m: usize) -> bool {
        let mut scratch = std::mem::take(&mut self.scratch);
        let ok = self.edges_scan(m, &mut scratch);
        self.scratch = scratch;
        ok
    }
    fn edges_scan(&mut self, m: usize, scratch: &mut Scratch) -> bool {
        let ids = &self.shop.by_machine[m];
        let ts = &self.shop.tasks;
        for d in 0..2 {
            let rows = &mut scratch.rows;
            rows.resize(ids.len(), (0, 0, 0));
            for (row, &i) in rows.iter_mut().zip(ids) {
                *row = (self.times[2 * i + d].value, ts[i].duration, i);
            }
            rows.sort_unstable_by_key(|r| r.0);
            if self.strong && !self.not_last(ids, d, rows) {
                return false;
            }
            // Release cuts for all distinct deadlines. If the prefix due
            // by D overloads D with j, every prefix member precedes j.
            let omega = &mut scratch.omega;
            omega.resize(ids.len().div_ceil(64), 0);
            omega.fill(0);
            let mut load = 0;
            let by_q = &mut scratch.by_q;
            by_q.resize(ids.len(), (0, 0));
            for (row, &i) in by_q.iter_mut().zip(ids) {
                *row = (self.times[2 * i + (1 - d)].value, i);
            }
            by_q.sort_unstable_by_key(|r| std::cmp::Reverse(r.0));
            for &(q, id) in by_q.iter() {
                omega[ts[id].job / 64] |= 1 << (ts[id].job % 64);
                load += ts[id].duration;
                let deadline = self.cap - q;
                let mut remaining = load;
                let mut ect = 0;
                let mut cut = 0;
                for &(r, p, i) in rows.iter() {
                    if omega[ts[i].job / 64] & (1 << (ts[i].job % 64)) != 0 {
                        if r + remaining > deadline {
                            for &(s, _, j) in rows.iter() {
                                if s >= r && omega[ts[j].job / 64] & (1 << (ts[j].job % 64)) != 0 {
                                    self.reason.extend([
                                        self.times[2 * j + d].why,
                                        self.times[2 * j + (1 - d)].why,
                                    ]);
                                }
                            }
                            return false;
                        }
                        if r + remaining > ect {
                            cut = r;
                            ect = r + remaining
                        }
                        remaining -= p;
                    } else if ect.max(r + remaining) + p > deadline {
                        if omega
                            .iter()
                            .enumerate()
                            .all(|(k, &word)| word & !self.pred.word(2 * i + d, k) == 0)
                        {
                            continue;
                        }
                        let threshold = if r + remaining >= ect { r } else { cut };
                        let at = self.reason.len();
                        self.reason.push(self.times[2 * i + d].why);
                        for &(s, _, j) in rows.iter() {
                            if s >= threshold
                                && omega[ts[j].job / 64] & (1 << (ts[j].job % 64)) != 0
                            {
                                self.reason.extend([
                                    self.times[2 * j + d].why,
                                    self.times[2 * j + (1 - d)].why,
                                ]);
                            }
                        }
                        // A due task outside the overloaded suffix needs
                        // its own deadline as well to force this order.
                        let reasons = &mut scratch.reasons;
                        reasons.clear();
                        reasons.extend_from_slice(&self.reason[at..]);
                        self.reason.truncate(at);
                        for (k, &word) in omega.iter().enumerate() {
                            let mut bits = word & !self.pred.word(2 * i + d, k);
                            while bits != 0 {
                                let j = ids[64 * k + bits.trailing_zeros() as usize];
                                bits &= bits - 1;
                                self.reason.extend_from_slice(reasons);
                                self.reason.push(self.times[2 * j + (1 - d)].why);
                                if !self.assign(self.lit(j, ts[i].job) ^ d) {
                                    return false;
                                }
                            }
                        }
                    }
                }
            }
        }
        true
    }

    fn propagate(&mut self) -> Option<bool> {
        loop {
            while self.propagated < self.events.len() {
                let id = self.propagated;
                self.propagated += 1;
                if let Change::Time(v, old, new) = self.events[id].change {
                    let mut k = self.cuts[v].partition_point(|e| e.0 <= old.value);
                    while k < self.cuts[v].len() && self.cuts[v][k].0 <= new {
                        if !self.boolean(self.cuts[v][k].1) {
                            return Some(false);
                        }
                        k += 1;
                    }
                }
                if let Change::Order(l) = self.events[id].change
                    && (!self.boolean(l) || !self.transitive(l))
                {
                    return Some(false);
                }
            }
            if self.arena.len() > 1 << 20 || self.events.len() > 1 << 17 {
                return None;
            }
            if let Some(m) = self.queue.pop() {
                self.dirty[m] = false;
                if !self.machine(m) {
                    return Some(false);
                }
            } else {
                let Some(k) = self.filter.iter().position(|&word| word != 0) else {
                    break;
                };
                let m = 64 * k + self.filter[k].trailing_zeros() as usize;
                self.filter[k] &= self.filter[k] - 1;
                if !self.edges(m) {
                    return Some(false);
                }
            }
        }
        Some(true)
    }
    // Resolve time labels to their supporting order literals and continue
    // resolution at the highest level until a single order remains there.
    fn analyze(&mut self) -> bool {
        self.failures += 1;
        self.seen.clear();
        self.seen.resize(self.events.len(), false);
        self.learned.clear();
        self.work.clear();
        self.work.append(&mut self.reason);
        let mut level = self.levels.len();
        let mut use_time = self.temporal;
        let mut count = 0;
        let mut cursor = self.events.len();
        loop {
            while let Some(id) = self.work.pop() {
                if self.seen[id] || self.events[id].level == 0 {
                    continue;
                }
                self.seen[id] = true;
                let e = &self.events[id];
                if let Change::Order(l) = e.change {
                    self.activity[l / 2] += self.bump;
                    if e.level > level {
                        level = e.level;
                        count = 0
                    }
                    if e.level == level {
                        count += 1
                    }
                    self.learned.push(id);
                } else if use_time && e.level < level {
                    self.learned.push(id)
                } else {
                    let end = self
                        .events
                        .get(id + 1)
                        .map_or(self.arena.len(), |x| x.start);
                    self.work.extend_from_slice(&self.arena[e.start..end]);
                }
            }
            if count == 0 {
                if self.learned.is_empty() {
                    return false;
                }
                // If a conflict is independent of the last decision,
                // expand all time facts to find the highest order level.
                self.work.append(&mut self.learned);
                for &i in &self.work {
                    self.seen[i] = false
                }
                level = 0;
                use_time = false;
                continue;
            }
            if count == 1 {
                break;
            }
            loop {
                cursor -= 1;
                if self.seen[cursor] && matches!(self.events[cursor].change, Change::Order(_)) {
                    break;
                }
            }
            let start = self.events[cursor].start;
            let end = self
                .events
                .get(cursor + 1)
                .map_or(self.arena.len(), |x| x.start);
            debug_assert!(end > start);
            self.work.extend_from_slice(&self.arena[start..end]);
            count -= 1;
        }
        self.bump *= self.decay;
        if self.bump > 1e80 {
            for v in &mut self.activity {
                *v *= 1e-80
            }
            self.bump *= 1e-80;
        }
        self.learned.retain(|&id| id < cursor);
        self.learned
            .sort_unstable_by_key(|&id| std::cmp::Reverse(id));
        // Remove a lower-level literal when its reason follows from
        // earlier members of the cut (possibly through other inferences).
        let mut out = 1;
        for k in 1..self.learned.len() {
            let id = self.learned[k];
            self.work.clear();
            self.work.push(id);
            let mut left = 80;
            let mut remove = true;
            while let Some(a) = self.work.pop() {
                let start = self.events[a].start;
                let end = self.events.get(a + 1).map_or(self.arena.len(), |e| e.start);
                if start == end || left == 0 {
                    remove = false;
                    break;
                }
                left -= 1;
                for &v in &self.arena[start..end] {
                    if !self.seen[v] && self.events[v].level > 0 {
                        self.work.push(v)
                    }
                }
            }
            if !remove {
                self.learned[out] = self.learned[k];
                out += 1
            }
        }
        self.learned.truncate(out);
        let jump = self.learned.get(1).map_or(0, |&id| self.events[id].level);
        for k in 0..self.learned.len() {
            self.learned[k] = match self.events[self.learned[k]].change {
                Change::Order(l) => l,
                Change::Time(v, _, b) => self.threshold(v, b),
                _ => unreachable!(),
            };
        }
        debug_assert!(jump < level);
        if jump + 1 < self.levels.len() {
            self.jumps += 1
        }
        self.undo(jump);
        let first = self.learned[0];
        if self.learned.len() > 1 {
            let id = self.clauses.len();
            self.watch[first].push(id);
            self.watch[self.learned[1]].push(id);
            self.clauses.push(Clause {
                used: self.failures,
                lits: self.learned.clone(),
            });
            for &l in &self.learned[1..] {
                self.reason.push(self.fact(l))
            }
        }
        let ok = self.assign(first ^ 1);
        debug_assert!(ok);
        true
    }

    fn branch(&self) -> Option<Lit> {
        let mut best = None;
        let mut score = -1.;
        let t = &self.shop.tasks;
        for ids in &self.shop.by_machine {
            for (a, &i) in ids.iter().enumerate() {
                let ri = self.times[2 * i].value;
                let qi = self.times[2 * i + 1].value;
                for k in 0..a.div_ceil(64) {
                    let mut bits = self.pred.unknown(i, a, k);
                    while bits != 0 {
                        let b = 64 * k + bits.trailing_zeros() as usize;
                        bits &= bits - 1;
                        let j = ids[b];
                        let rj = self.times[2 * j].value;
                        let qj = self.times[2 * j + 1].value;
                        let slack = self.cap - t[i].duration - t[j].duration;
                        let rank = (slack - ri - qj + 1) as f64 * (slack - rj - qi + 1) as f64;
                        let var = self.lit(i, b) / 2;
                        let s = self.activity[var] + 1. / rank;
                        if s > score {
                            score = s;
                            best = Some(self.phase[var])
                        }
                    }
                }
            }
        }
        best
    }

    pub(super) fn guide(&mut self, plan: &Schedule, worker: usize) {
        self.strong = matches!(worker, 1 | 5 | 8);
        self.decay = match worker % 4 {
            0 => 1.01,
            1 => 1.015,
            2 => 1.025,
            _ => 1.006,
        };
        for (v, pair) in self.edges.as_chunks::<2>().0.iter().enumerate() {
            let (i, j) = pair[0];
            self.phase[v] = 2 * v + usize::from(plan.finish[i] > plan.finish[j]);
        }
    }
    pub(super) fn limit(&self) -> u32 {
        self.cap
    }
    pub(super) fn tighten(&mut self, cap: u32) {
        assert!(cap <= self.cap && (!self.temporal || cap == self.cap));
        self.undo(0);
        self.cap = cap;
        for m in 0..self.dirty.len() {
            self.mark(m)
        }
    }
    pub(super) fn freeze(&mut self, plan: &Schedule, free: &[bool]) {
        for i in 0..free.len() {
            if free[i] {
                continue;
            }
            let mut j = plan.after[i];
            while j != NIL && free[j] {
                j = plan.after[j]
            }
            if j != NIL {
                let ok = self.assign(self.lit(i, self.shop.tasks[j].job));
                debug_assert!(ok);
            }
        }
    }
    pub(super) fn intersect(&mut self, plan: &Schedule, peer: &[u32], free: &[bool]) {
        for v in 0..self.phase.len() {
            let l = self.phase[v];
            let (i, j) = self.edges[l];
            if !free[i] && !free[j] && peer[i] < peer[j] && plan.finish[i] < plan.finish[j] {
                assert!(self.assign(l));
            }
        }
    }
    fn collect(&mut self) {
        // Reasons were copied into the trail, so no clause is pinned.
        for list in &mut self.watch {
            list.clear()
        }
        self.clauses
            .retain(|c| c.lits.len() <= 3 || c.used + 5000 >= self.failures);
        for (i, c) in self.clauses.iter().enumerate() {
            self.watch[c.lits[0]].push(i);
            self.watch[c.lits[1]].push(i);
        }
    }
    pub(super) fn solve(&mut self, mut stop: impl FnMut() -> bool) -> Outcome {
        let mut interval = 100;
        let mut restart = interval;
        if self.shop.tasks.iter().enumerate().any(|(i, t)| {
            self.times[2 * i].value + t.duration + self.times[2 * i + 1].value > self.cap
        }) {
            return Outcome::Impossible;
        }
        loop {
            if stop() || self.bounds.len() > 500000 || self.clauses.len() >= 150000 {
                return Outcome::Interrupted;
            }
            let Some(ok) = self.propagate() else {
                return Outcome::Interrupted;
            };
            if !ok {
                if !self.analyze() {
                    return Outcome::Impossible;
                }
            } else if self.failures >= restart {
                self.undo(0);
                if self.clauses.len() > 16000 {
                    self.collect()
                }
                interval = (interval * 11 / 10).min(2000);
                restart = self.failures + interval;
            } else {
                let Some(l) = self.branch() else {
                    return Outcome::Witness;
                };
                self.levels.push(self.events.len());
                let ok = self.assign(l);
                debug_assert!(ok);
            }
        }
    }
    pub(super) fn witness(&self, plan: &mut Schedule) -> Option<u32> {
        let mut order = Vec::new();
        for ids in &self.shop.by_machine {
            order.clear();
            order.extend_from_slice(ids);
            order.sort_unstable_by_key(|&i| self.times[2 * i].value);
            let mut prev = NIL;
            for &i in order.iter() {
                plan.link(prev, i);
                prev = i
            }
            plan.link(prev, NIL);
        }
        plan.evaluate(&self.shop.tasks).map(|v| v.0)
    }
}

impl Engine<'_> {
    pub(super) fn describe(&self, l: Lit) -> [usize; 3] {
        let (i, j) = self.edges[l];
        let t = &self.shop.tasks;
        [t[i].machine, t[i].job, t[j].job]
    }
    pub(super) fn split(&self, depth: usize) -> Vec<Lit> {
        let mut vars: Vec<_> = (0..self.phase.len()).collect();
        vars.sort_unstable_by(|&a, &b| self.activity[b].total_cmp(&self.activity[a]));
        vars.into_iter()
            .take(depth)
            .map(|i| self.phase[i])
            .collect()
    }
    pub(super) fn start_region(&mut self, cuts: &[Lit], region: usize, scout: &Self) {
        self.activity.clone_from(&scout.activity);
        self.bump = scout.bump;
        for (k, &l) in cuts.iter().enumerate() {
            assert!(self.assign(l ^ ((region >> k) & 1)));
        }
    }
}

#[test]
fn transitive_and_undo_cross_words() {
    let shop = super::tests::generate(&mut Rng(281), 130, 1, false);
    let mut e = Engine::new(&shop, 5000, &Schedule::new(130));
    for (l, &(i, j)) in e.edges.iter().enumerate() {
        assert_eq!(e.lit(i, j), l);
        assert_eq!(e.lit(j, i), l ^ 1);
    }
    for chain in [[129, 64, 0], [0, 127, 128]] {
        e.levels.push(e.events.len());
        let [a, b, c] = chain;
        assert!(e.assign(e.lit(a, b)));
        assert!(e.assign(e.lit(b, c)));
        assert_eq!(e.propagate(), Some(true));
        assert!(e.pred.has(2 * c, a) && e.pred.has(2 * a + 1, c));
        e.undo(0);
        for i in 0..130 {
            for k in 0..3 {
                assert_eq!(e.pred.word(2 * i, k) | e.pred.word(2 * i + 1, k), 0);
            }
        }
    }
}
