//! Feasibility of Cmax <= cap. Every stored time is a necessary lower bound
//! conditional on the branch orders and cap. Only exhausted trees certify.
use super::*;
mod congestion;

#[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
struct Window {
    r: u32, // release
    q: u32, // work after completion
}

pub(super) enum Outcome {
    Impossible,
    Witness,
    Interrupted,
}

pub(super) struct Tree<'a> {
    shop: &'a Shop,
    w: Vec<Window>,
    pending: Vec<usize>,
    dirty: Vec<bool>,
    // Reused DFS frames, one contiguous snapshot per open alternative.
    saved: Vec<Window>,
    stack: Vec<(usize, usize, usize)>,
    orders: Orders,
    arcs: Vec<(usize, usize)>,
    rows: Vec<(u32, u32, u32, usize)>,
    forced: Vec<usize>,
    cap: u32,
    trail: congestion::Trail,
    pub(super) reverse: bool,
}

impl<'a> Tree<'a> {
    pub(super) fn eligible(shop: &Shop) -> bool {
        // Keep sums of up to three time bounds representable, and limit
        // memory for exact search independently of heuristic eligibility.
        shop.tasks.len() <= 8192
            && shop
                .by_machine
                .iter()
                .map(|m| m.len() * m.len())
                .sum::<usize>()
                <= 1_000_000
            && shop.tasks.iter().map(|t| t.duration).sum::<u32>() <= u32::MAX / 4
    }
    pub(super) fn new(shop: &'a Shop) -> Option<Self> {
        if !Self::eligible(shop) {
            return None;
        }
        Some(Self::allocate(shop))
    }

    fn allocate(shop: &'a Shop) -> Self {
        let m = shop.by_machine.len();
        Self {
            shop,
            w: vec![Window::default(); shop.tasks.len()],
            pending: Vec::with_capacity(m),
            dirty: vec![false; m],
            saved: vec![],
            stack: vec![],
            orders: Orders::new(shop),
            arcs: Vec::new(),
            rows: Vec::new(),
            forced: Vec::new(),
            cap: 0,
            trail: congestion::Trail::default(),
            reverse: false,
        }
    }

    fn mark(&mut self, machine: usize) {
        if !self.dirty[machine] {
            self.dirty[machine] = true;
            self.pending.push(machine);
        }
    }

    fn record(&mut self, i: usize, j: usize) {
        let t = &self.shop.tasks;
        self.orders.set(2 * j, t[i].job, true);
        self.orders.set(2 * i + 1, t[j].job, true);
        self.arcs.push((i, j));
    }
    fn order(&mut self, i: usize, j: usize) {
        let t = &self.shop.tasks;
        if self.orders.has(2 * j, t[i].job) {
            return;
        }
        self.record(i, j);
        self.mark(t[i].machine);
    }

    // Reverse time by exchanging release and delivery. Push changes along
    // the fixed job chain immediately, waking only affected machines.
    fn raise<const REV: bool>(&mut self, mut i: usize, mut val: u32) -> bool {
        while i != NIL {
            let t = self.shop.tasks[i];
            let w = &mut self.w[i];
            let old = *w;
            let (r, q) = if REV {
                (&mut w.q, w.r)
            } else {
                (&mut w.r, w.q)
            };
            if val <= *r {
                break;
            }
            if val + t.duration + q > self.cap {
                return false;
            }
            if self.trail.active {
                self.trail.changes.push((i, old));
            }
            *r = val;
            self.mark(t.machine);
            val += t.duration;
            i = if REV { t.prev } else { t.next };
        }
        true
    }

    // Edge finding. For each common deadline D take all operations due
    // by D (omega). If adding j overloads D, j must follow all of omega.
    fn edges<const REV: bool>(&mut self, ids: &[usize]) -> bool {
        let mut rows = std::mem::take(&mut self.rows);
        rows.resize(ids.len(), (0, 0, 0, 0));
        let ok = self.filter::<REV>(ids, &mut rows);
        self.rows = rows;
        ok
    }
    fn filter<const REV: bool>(
        &mut self,
        ids: &[usize],
        rows: &mut [(u32, u32, u32, usize)],
    ) -> bool {
        let ts = &self.shop.tasks;
        for (row, &i) in rows.iter_mut().zip(ids) {
            let w = self.w[i];
            let (r, q) = if REV { (w.q, w.r) } else { (w.r, w.q) };
            *row = (r, q, ts[i].duration, i);
        }
        rows.sort_unstable_by_key(|row| row.0);
        // Detectable precedences. Order all forced predecessors by
        // release. Even a machine dedicated to them cannot finish earlier.
        for &(r, _, _, j) in rows.iter() {
            let v = 2 * j + usize::from(REV);
            let mut end = 0;
            for &(release, _, p, i) in rows.iter() {
                if self.orders.has(v, ts[i].job) {
                    end = end.max(release) + p
                }
            }
            if end > r && !self.raise::<REV>(j, end) {
                return false;
            }
        }
        let mut load = 0;
        let mut prev = u32::MAX;
        while let Some(q) = rows.iter().map(|row| row.1).filter(|&v| v < prev).max() {
            prev = q;
            for &(_, tail, p, _) in rows.iter() {
                if tail == q {
                    load += p;
                }
            }
            let deadline = self.cap - q;
            let mut remaining = load;
            let mut ect = 0;
            self.forced.clear();
            // At release r, remaining is the work released from here on.
            // Earlier cuts also gain p if we include this outside task.
            for &(r, tail, p, i) in rows.iter() {
                let cut = ect.max(r + remaining);
                if tail >= q {
                    ect = cut;
                    if ect > deadline {
                        return false;
                    }
                    remaining -= p;
                } else if cut + p > deadline {
                    self.forced.push(i);
                }
            }
            for k in 0..self.forced.len() {
                let j = self.forced[k];
                if !self.raise::<REV>(j, ect) {
                    return false;
                }
                for &(_, tail, _, i) in rows.iter() {
                    if tail >= q {
                        if REV {
                            self.order(j, i)
                        } else {
                            self.order(i, j)
                        }
                    }
                }
            }
        }
        true
    }

    fn propagate(&mut self) -> Option<bool> {
        // A cycle of short operations under a very large cap may keep
        // increasing labels. Limit work and report interruption in that case.
        self.propagate_limit(16 * self.shop.tasks.len())
    }
    fn propagate_limit(&mut self, mut fuel: usize) -> Option<bool> {
        let ts = &self.shop.tasks;
        while let Some(m) = self.pending.pop() {
            if fuel == 0 {
                return None;
            }
            fuel -= 1;
            self.dirty[m] = false;
            let ids = &self.shop.by_machine[m];
            for (a, &i) in ids.iter().enumerate() {
                for &j in &ids[..a] {
                    let (u, v) = (self.w[i], self.w[j]);
                    let sum = ts[i].duration + ts[j].duration;
                    let ij = self.orders.has(2 * i + 1, ts[j].job) || v.r + sum + u.q > self.cap;
                    let ji = self.orders.has(2 * i, ts[j].job) || u.r + sum + v.q > self.cap;
                    if ij && ji {
                        return Some(false);
                    }
                    if ij || ji {
                        let (x, y) = if ij { (i, j) } else { (j, i) };
                        if !self.orders.has(2 * y, ts[x].job) {
                            self.record(x, y)
                        }
                        if !self.raise::<false>(y, self.w[x].r + ts[x].duration)
                            || !self.raise::<true>(x, self.w[y].q + ts[y].duration)
                        {
                            return Some(false);
                        }
                    }
                }
            }
            if !self.edges::<false>(ids) || !self.edges::<true>(ids) {
                return Some(false);
            }
        }
        Some(true)
    }

    // Branch on a conflict of the earliest (or latest) schedule. Prefer
    // pairs with little slack in both directions. At a leaf those starts
    // themselves form a witness.
    fn conflict(&self) -> Option<(usize, usize)> {
        let t = &self.shop.tasks;
        let mut best = None;
        let mut key = u64::MAX;
        for ids in &self.shop.by_machine {
            for (a, &i) in ids.iter().enumerate() {
                let u = self.w[i];
                for &j in &ids[..a] {
                    let v = self.w[j];
                    if self.reverse {
                        if u.q + t[i].duration <= v.q || v.q + t[j].duration <= u.q {
                            continue;
                        }
                    } else if u.r + t[i].duration <= v.r || v.r + t[j].duration <= u.r {
                        continue;
                    }
                    let free = self.cap - t[i].duration - t[j].duration;
                    let ij = free - u.r - v.q;
                    let ji = free - v.r - u.q;
                    let rank = (ij as u64 + 1) * (ji as u64 + 1);
                    if rank < key {
                        key = rank;
                        best = Some(if ij >= ji { (i, j) } else { (j, i) });
                    }
                }
            }
        }
        best
    }

    // A wide root can admit an immediate completion even when thousands
    // of symmetric pair orders are still undecided. Validate a tentative
    // linearization, keeping no changes if it exceeds the cap.
    fn complete_root(&mut self) -> bool {
        let mut plan = Schedule::new(self.w.len());
        if self.witness(&mut plan).is_none_or(|cost| cost > self.cap) {
            return false;
        }
        for (i, w) in self.w.iter_mut().enumerate() {
            w.r = plan.finish[i] - self.shop.tasks[i].duration;
            w.q = self.cap - plan.finish[i];
        }
        true
    }

    pub(super) fn decide(&mut self, cap: u32, mut stop: impl FnMut() -> bool) -> Outcome {
        if stop() {
            return Outcome::Interrupted;
        }
        if !self.initialize(cap) {
            return Outcome::Impossible;
        }
        self.branch(stop)
    }

    fn initialize(&mut self, cap: u32) -> bool {
        self.cap = cap;
        self.saved.clear();
        self.orders.clear();
        self.arcs.clear();
        self.stack.clear();
        self.pending.clear();
        self.dirty.fill(false);
        self.w.fill(Window::default());
        // Initialize both directions explicitly. A zero-duration terminal
        // contributes zero to its predecessor but must not stop the walk.
        for (i, t) in self.shop.tasks.iter().enumerate() {
            if t.prev != NIL {
                continue;
            }
            let mut j = i;
            let mut sum = 0;
            while j != NIL {
                self.w[j].r = sum;
                sum += self.shop.tasks[j].duration;
                j = self.shop.tasks[j].next;
            }
            if sum > cap {
                return false;
            }
            j = i;
            while j != NIL {
                self.w[j].q = sum - self.w[j].r - self.shop.tasks[j].duration;
                j = self.shop.tasks[j].next;
            }
        }
        for m in 0..self.dirty.len() {
            self.mark(m)
        }
        true
    }

    fn square(shop: &Shop) -> bool {
        let m = shop.by_machine.len();
        (10..=128).contains(&m)
            && shop.by_machine.iter().all(|row| row.len() == m)
            && shop.tasks.iter().all(|t| t.duration > 0)
    }

    // Only take the maximum of completed contradictions. When testing
    // a smaller cap after a surviving root, its windows are still valid.
    pub(super) fn root_bound(shop: &'a Shop, lower: u32, stop: impl FnMut() -> bool) -> u32 {
        let n = shop.tasks.len();
        if Self::square(shop) && Self::eligible(shop) {
            return Self::allocate(shop).congestion_bound(lower, lower + lower / 4, stop);
        }
        if !(8193..=16384).contains(&n)
            || shop.by_machine.len() > 256
            || shop
                .by_machine
                .iter()
                .map(|ids| ids.len() * ids.len())
                .sum::<usize>()
                > 1_200_000
            || shop.tasks.iter().map(|t| t.duration).sum::<u32>() > u32::MAX / 4
        {
            return lower;
        }
        let mut tree = Self::allocate(shop);
        tree.congestion_bound(lower, lower + lower / 32, stop)
    }

    fn congestion_bound(
        &mut self,
        mut lower: u32,
        mut hi: u32,
        mut stop: impl FnMut() -> bool,
    ) -> u32 {
        let mut filter = congestion::Filter::default();
        let m = self.shop.by_machine.len();
        let large = self.shop.tasks.len() > 8192;
        let square = Self::square(self.shop);
        let attempts = if square { 14 } else { 8 };
        let mut warm = false;
        for attempt in 0..attempts {
            if hi <= lower || stop() {
                break;
            }
            let cap = if attempt == 0 {
                lower
            } else {
                lower + (hi - lower - 1) / 2
            };
            let valid = if warm {
                self.cap = cap;
                for i in 0..m {
                    self.mark(i)
                }
                self.w
                    .iter()
                    .zip(&self.shop.tasks)
                    .all(|(w, t)| w.r + t.duration + w.q <= cap)
            } else {
                self.initialize(cap)
            };
            let result = if !valid {
                Some(false)
            } else if !square {
                self.propagate_limit(4 * m)
            } else {
                self.screen(&mut filter, large, &mut stop)
            };
            if result == Some(false) {
                lower = cap + 1;
                warm = false;
            } else if attempt == 0 {
                break;
            } else {
                hi = cap;
                warm = result == Some(true) && square;
            }
        }
        lower
    }

    fn screen(
        &mut self,
        filter: &mut congestion::Filter,
        large: bool,
        stop: &mut impl FnMut() -> bool,
    ) -> Option<bool> {
        let m = self.shop.by_machine.len();
        if !self.sweep(24 * m, filter)? {
            return Some(false);
        }
        if !self.probe_cuts(if large { 8 } else { 32 }, filter, stop)? {
            return Some(false);
        }
        self.shave(filter, if large { 4 } else { 40 }, stop)
    }

    // Only install root facts in a fresh learner for exactly this cap.
    fn seed_engine(
        &mut self,
        engine: &mut learn::Engine<'_>,
        stop: &mut impl FnMut() -> bool,
    ) -> Option<bool> {
        if stop() {
            return None;
        }
        if !self.initialize(engine.limit()) {
            return Some(false);
        }
        let mut filter = congestion::Filter::default();
        if !self.screen(&mut filter, false, stop)? {
            return Some(false);
        }
        engine.install_windows(self.w.iter().map(|w| (w.r, w.q)));
        Some(true)
    }

    fn branch(&mut self, mut stop: impl FnMut() -> bool) -> Outcome {
        loop {
            let Some(consistent) = self.propagate() else {
                return Outcome::Interrupted;
            };
            if consistent {
                if self.stack.is_empty() && self.shop.prefer_sparse() && self.complete_root() {
                    return Outcome::Witness;
                }
                let Some((i, j)) = self.conflict() else {
                    return Outcome::Witness;
                };
                if self.saved.len() + self.w.len() > 1 << 20 {
                    return Outcome::Interrupted;
                }
                self.saved.extend_from_slice(&self.w);
                self.stack.push((j, i, self.arcs.len()));
                self.order(i, j);
            } else {
                let Some((i, j, mark)) = self.stack.pop() else {
                    return Outcome::Impossible;
                };
                for (x, y) in self.arcs.drain(mark..) {
                    self.orders.set(2 * x + 1, self.shop.tasks[y].job, false);
                    self.orders.set(2 * y, self.shop.tasks[x].job, false);
                }
                let at = self.saved.len() - self.w.len();
                self.w.copy_from_slice(&self.saved[at..]);
                self.saved.truncate(at);
                self.dirty.fill(false);
                self.pending.clear();
                self.order(i, j);
            }
            if stop() {
                return Outcome::Interrupted;
            }
        }
    }

    pub(super) fn witness(&self, plan: &mut Schedule) -> Option<u32> {
        let mut order = Vec::new();
        for ids in &self.shop.by_machine {
            order.clear();
            order.extend_from_slice(ids);
            order.sort_unstable_by_key(|&i| {
                let p = self.shop.tasks[i].duration;
                (
                    if self.reverse {
                        self.cap - self.w[i].q - p
                    } else {
                        self.w[i].r
                    },
                    p,
                )
            });
            let mut prev = NIL;
            for &i in order.iter() {
                plan.link(prev, i);
                prev = i;
            }
            plan.link(prev, NIL);
        }
        plan.evaluate(&self.shop.tasks).map(|pair| pair.0)
    }

    /// First probe root propagation alone. Then spend a bounded share of
    /// the worker's budget on complete decisions. Only infeasibility raises
    /// the lower bound. A failed or interrupted probe never lowers the upper.
    pub(super) fn improve(
        &mut self,
        run: &mut Run<'_>,
        exchange: &Exchange,
        worker: usize,
        parallel: bool,
        plan: &mut Schedule,
        x: &mut [f64],
    ) -> Result<bool> {
        let mut improved = false;
        self.reverse = worker == 4;
        let learning = learn::Engine::eligible(self.shop) && worker != 3;
        // Wide shops benefit most from primal work. Give one portfolio
        // worker a proof slice and keep the other workers on permutations.
        let wide = self.shop.prefer_sparse();
        if wide && parallel && worker != 0 {
            return Ok(false);
        }
        let fraction = if wide {
            0.18
        } else {
            match (parallel, worker) {
                (true, 0) => 0.98,
                (true, 1) => 0.88,
                (true, 2) => 0.92,
                (true, 4..=9) => 0.98,
                (true, _) => 0.0,
                _ => 0.36,
            }
        };
        let deadline = run.opt.time_limit.map(|d| d.mul_f64(fraction));
        let budget = run.opt.iterations.min(
            run.probes.saturating_add(
                (run.opt.iterations
                    / if wide {
                        100
                    } else if parallel {
                        2
                    } else {
                        20
                    })
                .max(1),
            ),
        );
        let square = Self::square(self.shop);
        if square && (worker == 2 || !parallel || wide) {
            let lb = exchange.lower.load(Relaxed);
            let ub = exchange.upper.load(Relaxed);
            let bound = self.congestion_bound(lb, ub, || {
                if run.probes >= budget
                    || deadline.is_some_and(|d| run.clock.elapsed() >= d)
                    || exchange.lower.load(Relaxed) >= exchange.upper.load(Relaxed)
                {
                    return true;
                }
                run.probes += 1;
                run.nodes += 1;
                false
            });
            exchange.lower.fetch_max(bound, Relaxed);
        }
        let mut root_only = worker != 1 && !(square && worker == 2);
        let mut learner: Option<learn::Engine<'_>> = None;
        let mut guide = Schedule::new(self.shop.tasks.len());
        let mut hi = exchange.upper.load(Relaxed);
        loop {
            let (lb, ub) = (exchange.lower.load(Relaxed), exchange.upper.load(Relaxed));
            if lb >= ub || run.done() || deadline.is_some_and(|d| run.clock.elapsed() >= d) {
                break;
            }
            hi = hi.min(ub);
            if lb >= hi {
                root_only = false
            }
            let cap = if root_only {
                lb + (hi - lb - 1) / 2
            } else {
                let span = ub - lb - 1;
                lb + match worker {
                    1 | 4 | 7 => span,
                    2 if square => span.min(if self.shop.by_machine.len() >= 20 {
                        5
                    } else {
                        2
                    }),
                    2 | 8 => 0,
                    5 => span * 2 / 3,
                    6 => span / 5,
                    _ => span / 2,
                }
            };
            let start_nodes = run.nodes;
            let mut stop = || {
                if root_only && run.nodes > start_nodes {
                    return true;
                }
                if cap >= exchange.upper.load(Relaxed) || cap < exchange.lower.load(Relaxed) {
                    return true;
                }
                if run.probes >= budget
                    || deadline.is_some_and(|d| run.clock.elapsed() >= d)
                    || exchange.lower.load(Relaxed) >= exchange.upper.load(Relaxed)
                {
                    return true;
                }
                run.probes += 1;
                run.nodes += 1;
                false
            };
            let mut using_learner = false;
            let result = if learning && !root_only {
                using_learner = true;
                if square && worker == 2 {
                    let mut new = learn::Engine::new(self.shop, cap, plan);
                    if self.seed_engine(&mut new, &mut stop) == Some(false) {
                        exchange.lower.fetch_max(cap + 1, Relaxed);
                        continue;
                    }
                    learner = Some(new);
                }
                let engine =
                    learner.get_or_insert_with(|| learn::Engine::new(self.shop, cap, plan));
                if cap > engine.limit() || (engine.temporal && cap != engine.limit()) {
                    *engine = learn::Engine::new(self.shop, cap, plan);
                }
                engine.temporal = matches!(worker, 0 | 4 | 6 | 8);
                engine.tighten(cap);
                exchange
                    .elite
                    .lock()
                    .map_err(|_| "failed to read job-shop order")?
                    .restore(&mut guide);
                guide
                    .evaluate(&self.shop.tasks)
                    .ok_or("invalid shared order")?;
                engine.guide(&guide, worker);
                let old = engine.failures;
                let outcome = engine.solve(&mut stop);
                run.failures += engine.failures - old;
                outcome
            } else {
                self.decide(cap, &mut stop)
            };
            match result {
                Outcome::Impossible => {
                    exchange.lower.fetch_max(cap + 1, Relaxed);
                }
                Outcome::Witness => {
                    let cost = if using_learner {
                        learner.as_ref().unwrap().witness(plan)
                    } else {
                        self.witness(plan)
                    }
                    .ok_or("cyclic job-shop witness")?;
                    if cost > cap {
                        return Err("invalid job-shop witness".into());
                    }
                    improved = true;
                    run.probes -= 1; // the leaf already consumed one probe
                    publish(run, plan, self.shop, cost, x, exchange)?;
                }
                Outcome::Interrupted => {
                    if run.nodes == start_nodes {
                        if !run.done()
                            && run.probes < budget
                            && deadline.is_none_or(|d| run.clock.elapsed() < d)
                            && (cap >= exchange.upper.load(Relaxed)
                                || cap < exchange.lower.load(Relaxed))
                        {
                            continue;
                        }
                        break;
                    }
                    if root_only {
                        hi = cap
                    } else if cap < exchange.upper.load(Relaxed)
                        && cap >= exchange.lower.load(Relaxed)
                    {
                        break;
                    }
                }
            }
        }
        Ok(improved)
    }
}
