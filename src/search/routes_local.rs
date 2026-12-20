//! Symmetric CVRP. Customer ids are zero based, depot = n. Each route has
//! depot sentinels at both ends, so every candidate needs a fixed edge stencil.
use super::routing::{Metric, materialize};
use super::*;

struct Data {
    n: usize,
    cost: Vec<i32>,
    demand: Vec<i32>,
    cap: i32,
    fleet_first: bool,
    near: Vec<u16>,
}

impl Data {
    fn new(metric: &Metric<'_>, fleet_first: bool) -> Option<Self> {
        let n = metric.demands.len();
        let integral = |&v: &f64| v.fract() == 0. && (0.0..=100_000_000.).contains(&v);
        if !(3..=2000).contains(&n)
            || !integral(&metric.cap)
            || !metric
                .demands
                .iter()
                .chain(metric.depot)
                .chain(metric.arcs)
                .all(integral)
        {
            return None;
        }
        let mut cost = vec![0; (n + 1) * (n + 1)];
        let mut near = Vec::with_capacity(n * n.min(64));
        let mut ids: Vec<_> = (0..n).collect();
        for i in 0..n {
            for j in 0..n {
                if metric.arcs[i * n + j] != metric.arcs[j * n + i] {
                    return None;
                }
                cost[i * (n + 1) + j] = metric.arcs[i * n + j] as i32;
            }
            cost[i * (n + 1) + n] = metric.depot[i] as i32;
            cost[n * (n + 1) + i] = metric.depot[i] as i32;
            let key = |&j: &usize| (cost[i * (n + 1) + j], j);
            if n > 64 {
                ids.select_nth_unstable_by_key(64, key);
            }
            ids[..n.min(64)].sort_unstable_by_key(key);
            near.extend(ids[..n.min(64)].iter().map(|&x| x as u16));
        }
        Some(Self {
            n,
            cost,
            demand: metric.demands.iter().map(|&d| d as i32).collect(),
            cap: metric.cap as i32,
            fleet_first,
            near,
        })
    }
    #[inline]
    fn edge(&self, i: usize, j: usize) -> i32 {
        self.cost[i * (self.n + 1) + j]
    }
    #[inline]
    fn add(&self, a: usize, v: usize, b: usize) -> i32 {
        self.edge(a, v) + self.edge(v, b) - self.edge(a, b)
    }
    fn key(&self, fleet: usize, cost: i64) -> (usize, i64) {
        (if self.fleet_first { fleet } else { 0 }, cost)
    }
}

struct Route {
    path: Vec<usize>,
    load: i32,
}
// Each ordered pair scan depends only on its two route paths. Compare
// complete paths (not hashes) so a collision cannot suppress a move.
#[derive(Default)]
struct Scans {
    paths: Vec<Vec<usize>>,
    scanned: Vec<usize>,
    changed: Vec<usize>,
    epoch: usize,
}
impl Scans {
    fn refresh(&mut self, routes: &[Route]) {
        self.epoch += 1;
        self.paths.resize_with(routes.len(), Vec::new);
        self.scanned.resize(routes.len(), 0);
        self.changed.resize(routes.len(), 0);
        for (i, r) in routes.iter().enumerate() {
            if self.paths[i] != r.path {
                self.paths[i].clone_from(&r.path);
                self.changed[i] = self.epoch;
            }
        }
    }
    fn current(&self, i: usize, k: usize) -> bool {
        self.scanned[i] >= self.changed[i].max(self.changed[k])
    }
}

type Insertion = [(i32, usize); 3];

#[derive(Default)]
struct Plan {
    scans: Scans,
    insertions: [Vec<Insertion>; 2],
    routes: Vec<Route>,
    cost: i64,
    scratch: Vec<usize>,
    spare: Vec<Vec<usize>>,
}
impl Plan {
    fn recycle(&mut self, idx: usize) {
        let mut route = self.routes.remove(idx);
        route.path.clear();
        self.spare.push(route.path);
    }
    fn push(&mut self) {
        let mut path = self.spare.pop().unwrap_or_else(|| Vec::with_capacity(12));
        path.clear();
        self.routes.push(Route { path, load: 0 });
    }
    fn copy_from(&mut self, other: &Self) {
        self.cost = other.cost;
        while self.routes.len() > other.routes.len() {
            self.recycle(self.routes.len() - 1)
        }
        while self.routes.len() < other.routes.len() {
            self.push()
        }
        for (r, s) in self.routes.iter_mut().zip(&other.routes) {
            r.path.clone_from(&s.path);
            r.load = s.load;
        }
    }
    fn prune(&mut self) {
        for i in (0..self.routes.len()).rev() {
            if self.routes[i].path.len() == 2 {
                self.recycle(i)
            }
        }
    }

    fn key(&self, d: &Data) -> (usize, i64) {
        d.key(self.routes.len(), self.cost)
    }
    fn remove(&mut self, d: &Data, mark: &[bool], pool: &mut Vec<usize>) {
        self.cost = 0;
        for r in &mut self.routes {
            r.path.retain(|&v| {
                if v != d.n && mark[v] {
                    pool.push(v);
                    r.load -= d.demand[v];
                    false
                } else {
                    true
                }
            });
            self.cost += r
                .path
                .windows(2)
                .map(|w| d.edge(w[0], w[1]) as i64)
                .sum::<i64>();
        }
        self.prune();
    }
    // Regret-2 insertion. Track the two best distinct routes for each
    // unplaced customer so scarce capacity goes where it matters most.
    fn repair(&mut self, d: &Data, pool: &mut Vec<usize>, rng: &mut Rng) {
        while !pool.is_empty() {
            let mut choice = (0, 0, 0, 0);
            let mut priority = i64::MIN;
            for (k, &v) in pool.iter().enumerate() {
                let open = 2 * d.edge(d.n, v);
                let penalty = if d.fleet_first { 400_000_000 } else { 0 };
                let mut first = (open + penalty, self.routes.len(), 1);
                let mut second = 1_000_000_000;
                for (i, r) in self.routes.iter().enumerate() {
                    if r.load + d.demand[v] > d.cap {
                        continue;
                    }
                    let mut best = (i32::MAX, 0);
                    for (j, w) in r.path.windows(2).enumerate() {
                        best = best.min((d.add(w[0], v, w[1]), j + 1));
                    }
                    if best.0 < first.0 {
                        second = first.0;
                        first = (best.0, i, best.1)
                    } else {
                        second = second.min(best.0)
                    }
                }
                let regret = (second - first.0) as i64;
                let rank =
                    regret * 8 + 2 * d.edge(d.n, v) as i64 - first.0 as i64 + rng.index(5) as i64;
                if rank > priority {
                    priority = rank;
                    choice = (
                        k,
                        first.1,
                        first.2,
                        if first.1 == self.routes.len() {
                            open
                        } else {
                            first.0
                        },
                    );
                }
            }
            let (k, i, pos, cost) = choice;
            let v = pool.swap_remove(k);
            if i == self.routes.len() {
                self.push();
                self.routes[i].path.extend([d.n, d.n]);
            }
            let r = &mut self.routes[i];
            r.load += d.demand[v];
            r.path.insert(pos, v);
            self.cost += cost as i64;
        }
    }

    // First improvement. Intra-route reversals, relocation, exchange and
    // inter-route 2-opt*. Rejected moves change no state and allocate nothing.
    fn improve(&mut self, d: &Data) -> bool {
        self.scans.refresh(&self.routes);
        for i in 0..self.routes.len() {
            let a = &self.routes[i].path;
            for j in 1..a.len() - 1 {
                for k in j + 1..a.len() - 1 {
                    let delta = d.edge(a[j - 1], a[k]) + d.edge(a[j], a[k + 1])
                        - d.edge(a[j - 1], a[j])
                        - d.edge(a[k], a[k + 1]);
                    if delta < 0 {
                        self.routes[i].path[j..=k].reverse();
                        self.cost += delta as i64;
                        return true;
                    }
                }
            }
            for k in 0..self.routes.len() {
                if i == k || self.scans.current(i, k) {
                    continue;
                }
                let b = &self.routes[k].path;
                let (la, lb) = (self.routes[i].load, self.routes[k].load);
                let mut pa = 0;
                for j in 1..a.len() {
                    let (u, x) = (a[j - 1], a[j]);
                    let mut pb = 0;
                    for l in 1..b.len() {
                        let (v, y) = (b[l - 1], b[l]);
                        if i < k && pa + lb - pb <= d.cap && pb + la - pa <= d.cap {
                            let delta = d.edge(u, y) + d.edge(v, x) - d.edge(u, x) - d.edge(v, y);
                            let merge = (j == 1 && y == d.n) || (l == 1 && x == d.n);
                            if delta < 0 || (merge && d.fleet_first) {
                                let (left, right) = self.routes.split_at_mut(k);
                                let (r, s) = (&mut left[i], &mut right[0]);
                                self.scratch.clear();
                                self.scratch.extend_from_slice(&s.path[l..]);
                                s.path.truncate(l);
                                s.path.extend_from_slice(&r.path[j..]);
                                r.path.truncate(j);
                                r.path.append(&mut self.scratch);
                                r.load = pa + lb - pb;
                                s.load = pb + la - pa;
                                self.prune();
                                self.cost += delta as i64;
                                return true;
                            }
                        }
                        if x != d.n {
                            let saved = d.add(u, x, a[j + 1]);
                            if lb + d.demand[x] <= d.cap {
                                let delta = d.add(v, x, y) - saved;
                                if delta < 0 || (a.len() == 3 && d.fleet_first) {
                                    self.routes[i].path.remove(j);
                                    self.routes[i].load -= d.demand[x];
                                    self.routes[k].path.insert(l, x);
                                    self.routes[k].load += d.demand[x];
                                    if self.routes[i].path.len() == 2 {
                                        self.spare.push(self.routes.swap_remove(i).path);
                                    }
                                    self.cost += delta as i64;
                                    return true;
                                }
                            }
                            if i < k && y != d.n {
                                let gain = d.demand[y] - d.demand[x];
                                if la + gain <= d.cap && lb - gain <= d.cap {
                                    let delta = d.add(u, y, a[j + 1]) - saved
                                        + d.add(v, x, b[l + 1])
                                        - d.add(v, y, b[l + 1]);
                                    if delta < 0 {
                                        self.routes[i].path[j] = y;
                                        self.routes[i].load += gain;
                                        self.routes[k].path[l] = x;
                                        self.routes[k].load -= gain;
                                        self.cost += delta as i64;
                                        return true;
                                    }
                                }
                            }
                        }
                        if y != d.n {
                            pb += d.demand[y]
                        }
                    }
                    if x != d.n {
                        pa += d.demand[x]
                    }
                }
            }
            self.scans.scanned[i] = self.scans.epoch;
        }
        // Vidal (2022) L1-cache integer SWAP* across route pairs once local 1-moves settle!
        let rlen = self.routes.len();
        if (2..=64).contains(&rlen) {
            for i in 0..rlen {
                for k in i + 1..rlen {
                    if self.swap_star(i, k, d) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Exact O(1)-cached Vidal (2022) SWAP* between two routes `i` and `k` in i32 arithmetic.
    fn swap_star(&mut self, i: usize, k: usize, d: &Data) -> bool {
        let a = &self.routes[i].path;
        let b = &self.routes[k].path;
        let la_n = a.len();
        let lb_n = b.len();
        if la_n <= 2 || lb_n <= 2 {
            return false;
        }
        let (la, lb) = (self.routes[i].load, self.routes[k].load);

        // Top-3 insertion costs (add_cost, ins_idx in 1..dst.len()) of src nodes into dst.
        let top3 = |src: &[usize], dst: &[usize], out: &mut Vec<Insertion>| {
            out.clear();
            for &v in &src[1..src.len() - 1] {
                let mut best = [(i32::MAX / 4, 0usize); 3];
                for pos in 1..dst.len() {
                    let c = d.add(dst[pos - 1], v, dst[pos]);
                    if c < best[0].0 {
                        best[2] = best[1];
                        best[1] = best[0];
                        best[0] = (c, pos);
                    } else if c < best[1].0 {
                        best[2] = best[1];
                        best[1] = (c, pos);
                    } else if c < best[2].0 {
                        best[2] = (c, pos);
                    }
                }
                out.push(best);
            }
        };
        let [top_a_in_b, top_b_in_a] = &mut self.insertions;
        top3(a, b, top_a_in_b);
        top3(b, a, top_b_in_a);

        let mut best_mv: Option<(usize, usize, usize, usize, i32)> = None; // (ja, lb_idx, ins_a, ins_b, delta)
        for j in 1..la_n - 1 {
            let x = a[j];
            let rem_x = -d.add(a[j - 1], x, a[j + 1]);
            for l in 1..lb_n - 1 {
                let y = b[l];
                let gain = d.demand[y] - d.demand[x];
                if la + gain > d.cap || lb - gain > d.cap {
                    continue;
                }
                let rem_y = -d.add(b[l - 1], y, b[l + 1]);
                // Best insertion of y into route i \ {x}: either in-place at j or top cached edge not touching j.
                let mut best_y_in_a = (d.add(a[j - 1], y, a[j + 1]), j);
                for &(c, pos) in &top_b_in_a[l - 1] {
                    if pos != j && pos != j + 1 && c < best_y_in_a.0 {
                        best_y_in_a = (c, pos);
                        break;
                    }
                }
                // Best insertion of x into route k \ {y}: either in-place at l or top cached edge not touching l.
                let mut best_x_in_b = (d.add(b[l - 1], x, b[l + 1]), l);
                for &(c, pos) in &top_a_in_b[j - 1] {
                    if pos != l && pos != l + 1 && c < best_x_in_b.0 {
                        best_x_in_b = (c, pos);
                        break;
                    }
                }
                let delta = rem_x + best_y_in_a.0 + rem_y + best_x_in_b.0;
                if delta < 0 && best_mv.is_none_or(|m| delta < m.4) {
                    best_mv = Some((j, l, best_y_in_a.1, best_x_in_b.1, delta));
                }
            }
        }

        if let Some((j, l, ins_a, ins_b, delta)) = best_mv {
            let x = self.routes[i].path[j];
            let y = self.routes[k].path[l];
            let gain = d.demand[y] - d.demand[x];
            self.routes[i].path.remove(j);
            let adj_a = if ins_a > j { ins_a - 1 } else { ins_a };
            self.routes[i].path.insert(adj_a, y);
            self.routes[i].load += gain;

            self.routes[k].path.remove(l);
            let adj_b = if ins_b > l { ins_b - 1 } else { ins_b };
            self.routes[k].path.insert(adj_b, x);
            self.routes[k].load -= gain;

            self.cost += delta as i64;
            return true;
        }
        false
    }
    fn export(&self, m: &Model) -> Vec<f64> {
        let mut order = Vec::with_capacity(m.routes[0].len());
        let mut cuts = Vec::with_capacity(self.routes.len());
        for r in &self.routes {
            order.extend_from_slice(&r.path[1..r.path.len() - 1]);
            cuts.push(order.len());
        }
        materialize(m, &order, &cuts)
    }
}

pub(super) fn search(run: &mut Run<'_>, metric: &Metric<'_>) -> Result<bool> {
    let m = run.m;
    if m.routes[0].len() != metric.demands.len()
        || m.constraints.len() != m.routes[0].len() + 1
        || m.objectives.iter().any(|&(id, _)| {
            kernels::call(m, id, "sum").is_none_or(|terms| terms.len() != m.routes[0].len())
        })
        || !matches!(
            m.objectives.as_slice(),
            [(_, false)] | [(_, false), (_, false)]
        )
    {
        return Ok(false);
    }
    let Some(d) = Data::new(metric, m.objectives.len() == 2) else {
        return Ok(false);
    };
    let mut rng = Rng(run.opt.seed);
    let mut pool: Vec<_> = (0..d.n).collect();
    let mut mark = vec![false; d.n];
    let mut best = Plan::default();
    let mut trial = Plan::default();
    let mut current = Plan::default();
    let mut best_key = (usize::MAX, i64::MAX);
    let rounds = (run.opt.iterations / run.opt.starts as u64).clamp(1, 25000);
    for start in 0..run.opt.starts {
        if run.done() {
            break;
        }
        run.starts += 1;
        if start == 0 {
            // Bound the cubic first repair on larger instances.
            if d.n > 192 {
                rng.shuffle(&mut pool);
                let mut tail = pool.split_off(96);
                while !tail.is_empty() {
                    current.repair(&d, &mut pool, &mut rng);
                    pool.extend(tail.drain(tail.len().saturating_sub(48)..));
                }
            }
            current.repair(&d, &mut pool, &mut rng);
        } else {
            current.copy_from(&best)
        }
        for step in 0..rounds {
            if run.done() {
                break;
            }
            trial.copy_from(&current);
            if step > 0 || start > 0 {
                mark.fill(false);
                let seed = rng.index(d.n);
                let count = (3 + rng.index(3 + d.n / 6)).min(d.n).min(64);
                if rng.index(4) == 0 {
                    for _ in 0..count {
                        mark[rng.index(d.n)] = true
                    }
                } else {
                    let begin = seed * d.n.min(64);
                    for &v in &d.near[begin..begin + count] {
                        mark[v as usize] = true;
                    }
                }
                trial.remove(&d, &mark, &mut pool);
                trial.repair(&d, &mut pool, &mut rng);
            }
            // One probe is one repaired solution or one successful descent step.
            while run.probes < run.opt.iterations - 1 && !run.done() && trial.improve(&d) {
                run.probes += 1;
            }
            let key = trial.key(&d);
            if key < best_key {
                let x = trial.export(m);
                let score = m.score(&m.full(&x)?)?;
                if score[0] != 0.
                    || score.last() != Some(&(trial.cost as f64))
                    || (d.fleet_first && score[1] != trial.routes.len() as f64)
                {
                    // A similar-looking model with different semantics uses
                    // the general path. Never trust a proxy as the objective.
                    if run.best.is_empty() {
                        run.probes = 0;
                        run.starts = 0;
                        return Ok(false);
                    }
                    return Ok(true);
                }
                run.observe(&score, &x);
                best_key = key;
                best.copy_from(&trial);
            } else {
                run.probes += 1
            }
            let diff = trial.cost - current.cost;
            let t = (best.cost as f64 / d.n as f64) * 0.12 * (1. - (step % 128) as f64 / 128.);
            let curr = current.key(&d);
            if key <= curr || (key.0 == curr.0 && t > 0. && rng.unit() < (-(diff as f64) / t).exp())
            {
                std::mem::swap(&mut current, &mut trial);
            }
        }
    }
    if !d.fleet_first && run.best.first() == Some(&0.0) {
        let cost_f64: Vec<f64> = d.cost.iter().map(|&v| v as f64).collect();
        let dem_f64: Vec<f64> = d.demand.iter().map(|&v| v as f64).collect();
        let hk_lb = super::vrp::held_karp_cvrp_bound(d.n, &cost_f64, &dem_f64, d.cap as f64, true);
        let mut lb = if hk_lb.is_finite() && hk_lb >= 0.0 {
            hk_lb as u32
        } else {
            0
        };
        // Exact Dantzig-Wolfe Column Generation + ng-route + RCC + Branch-Price-and-Cut lower bound!
        // Charge optional pricing to the same deadline as primal search.
        let remaining = run
            .opt
            .time_limit
            .map_or(Duration::MAX, |t| t.saturating_sub(run.clock.elapsed()));
        if d.n <= 140 && run.opt.seed % 4 <= 1 && remaining >= Duration::from_millis(5) {
            let seed_routes: Vec<Vec<usize>> = best
                .routes
                .iter()
                .map(|r| r.path[1..r.path.len() - 1].to_vec())
                .collect();
            let ub_u32 = run.best[1].round().max(0.0) as u32;
            if d.n <= 65
                && run
                    .opt
                    .time_limit
                    .is_some_and(|t| t >= Duration::from_secs(2))
            {
                if let Some((bpc_lb, _, bpc_nodes)) = super::vrp_cg::cvrp_bpc_exact_bound(
                    d.n,
                    &d.cost,
                    &d.demand,
                    d.cap,
                    ub_u32,
                    &seed_routes,
                    remaining.min(Duration::from_millis(900)),
                ) {
                    lb = lb.max(bpc_lb);
                    run.nodes += bpc_nodes;
                }
            } else if let Some(cg_lb) = super::vrp_cg::cvrp_column_gen_bound(
                d.n,
                &d.cost,
                &d.demand,
                d.cap,
                &seed_routes,
                remaining.min(Duration::from_millis(450)),
            ) {
                lb = lb.max(cg_lb);
            }
        }
        if lb as f64 <= run.best[1] {
            run.bound = Some(lb);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn verify(p: &Plan, d: &Data) {
        let mut ids = vec![];
        let mut total = 0_i64;
        for r in &p.routes {
            assert!(r.path.len() > 2 && r.path[0] == d.n && r.path.last() == Some(&d.n));
            let interior = &r.path[1..r.path.len() - 1];
            ids.extend_from_slice(interior);
            assert_eq!(r.load, interior.iter().map(|&i| d.demand[i]).sum::<i32>());
            assert!(r.load <= d.cap);
            total += r
                .path
                .windows(2)
                .map(|a| d.edge(a[0], a[1]) as i64)
                .sum::<i64>();
        }
        ids.sort_unstable();
        assert!(ids.into_iter().eq(0..d.n));
        assert_eq!(total, p.cost);
    }
    #[test]
    fn move_deltas_and_recycled_storage_preserve_partition() {
        let mut rng = Rng(1234);
        for n in [4, 9, 17, 34] {
            let mut matrix = vec![0.; n * n];
            for i in 0..n {
                for j in 0..i {
                    matrix[i * n + j] = rng.index(200) as f64;
                    matrix[j * n + i] = matrix[i * n + j];
                }
            }
            let demands: Vec<_> = (0..n).map(|_| rng.index(6) as f64).collect();
            let depot: Vec<_> = (0..n).map(|_| rng.index(120) as f64).collect();
            let metric = Metric {
                demands: &demands,
                depot: &depot,
                arcs: &matrix,
                cap: 10.,
            };
            for fleet in [false, true] {
                let d = Data::new(&metric, fleet).unwrap();
                let mut plan = Plan::default();
                let mut pool: Vec<_> = (0..n).collect();
                let mut backup = Plan::default();
                for _ in 0..50 {
                    plan.repair(&d, &mut pool, &mut rng);
                    verify(&plan, &d);
                    loop {
                        let old = plan.key(&d);
                        if !plan.improve(&d) {
                            break;
                        }
                        verify(&plan, &d);
                        assert!(plan.key(&d) < old);
                    }
                    backup.copy_from(&plan);
                    verify(&backup, &d);
                    let mark: Vec<_> = (0..n).map(|_| rng.index(3) == 0).collect();
                    plan.remove(&d, &mark, &mut pool);
                }
            }
        }
    }
}
