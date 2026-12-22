//! Exact-cover rows with the consecutive ones property. Recover an
//! ordering from two-row columns. Each component becomes a path problem
//! with local and shared activation charges and global capacity rows.
use super::{Instant, LinearProgram, Proposal, Rng, row, unique_columns, valid};
#[derive(Clone, Copy)]
struct Arc {
    col: usize,
    setup: usize,
    gate: usize,
    bin: usize,
    load: f64,
    cost: f64,
    to: usize,
}
struct Path {
    rows: Vec<usize>,
    arcs: Vec<Vec<Arc>>,
}
// Both the repair and the relaxation use the same backward shortest
// path. Differences of adjacent distances are prices for the cover rows.
#[derive(Default)]
struct Sweep {
    distance: Vec<f64>,
    next: Vec<usize>,
}
impl Sweep {
    fn run(&mut self, path: &Path, mut cost: impl FnMut(&Arc, f64) -> f64) {
        let n = path.arcs.len();
        self.distance.resize(n + 1, 0.);
        self.distance[n] = 0.;
        self.next.resize(n, 0);
        for (i, arcs) in path.arcs.iter().enumerate().rev() {
            let mut best = (f64::INFINITY, 0);
            for (k, a) in arcs.iter().enumerate() {
                let v = cost(a, self.distance[a.to]);
                if v < best.0 {
                    best = (v, k)
                }
            }
            (self.distance[i], self.next[i]) = best;
        }
    }
    fn plan<'a>(&'a self, path: &'a Path) -> impl Iterator<Item = Arc> + 'a {
        let mut i = 0;
        std::iter::from_fn(move || {
            let a = path.arcs.get(i)?[self.next[i]];
            i = a.to;
            Some(a)
        })
    }
}
struct Model {
    limits: Vec<usize>,
    activation: Vec<usize>,
    shared: Vec<usize>,
    gates: Vec<(usize, usize, Vec<usize>)>,
    paths: Vec<Path>,
    capacity: Vec<f64>,
    load: Vec<f64>,
}
impl Model {
    fn read(lp: &LinearProgram) -> Option<Self> {
        valid(
            lp.c0 == 0.
                && lp.num_vars <= 100_000
                && lp.c.iter().all(|&a| a >= 0.)
                && lp.lx.iter().all(|&a| a == 0.)
                && lp.ux.iter().all(|&a| a == 1.)
                && !lp.is_int.iter().all(|&a| a)
                && unique_columns(lp),
        )?;
        let n = lp.num_vars;
        let mut cover = vec![vec![]; n];
        let mut setup = vec![None; n];
        let mut gate = vec![None; n];
        let mut shared = vec![usize::MAX; n];
        let mut bin = vec![None; n];
        let mut load = vec![0.; n];
        let mut capacity = vec![];
        let mut count = 0;
        let mut limits = vec![];
        let mut rows = vec![];
        let mut activation = vec![usize::MAX; n];
        for i in 0..lp.num_cons {
            if lp.lc[i] == 1. && lp.uc[i] == 1. {
                for (j, a) in row(lp, i) {
                    valid(a == 1. && !lp.is_int[j])?;
                    cover[j].push(count);
                }
                rows.push(i);
                count += 1;
            } else if lp.uc[i] == 0. {
                let mut r = row(lp, i);
                let k = r.find(|&(_, a)| a == -1.)?.0;
                valid(lp.is_int[k])?;
                for (j, a) in row(lp, i).filter(|&(j, _)| j != k) {
                    valid(a == 1.)?;
                    if lp.is_int[j] {
                        shared[j] = i;
                        valid(gate[j].replace(k).is_none())?
                    } else {
                        activation[k] = i;
                        valid(setup[j].replace(k).is_none())?
                    }
                }
            } else {
                valid(lp.uc[i] > 0. && lp.uc[i].is_finite())?;
                for (j, a) in row(lp, i) {
                    valid(a > 0. && bin[j].replace(capacity.len()).is_none())?;
                    load[j] = a;
                }
                limits.push(i);
                capacity.push(lp.uc[i])
            }
        }
        valid(count > 0 && !capacity.is_empty())?;
        let mut adj = vec![vec![]; count];
        for v in &cover {
            if let &[a, b] = v.as_slice() {
                adj[a].push(b);
                adj[b].push(a)
            }
        }
        for a in &mut adj {
            a.sort_unstable();
            a.dedup();
            valid(a.len() <= 2)?
        }
        let mut paths = vec![];
        let mut id = vec![None; count];
        for start in 0..count {
            if id[start].is_some() || adj[start].len() > 1 {
                continue;
            }
            let mut arcs = vec![];
            let mut eq = vec![];
            let mut next = Some(start);
            while let Some(i) = next {
                id[i] = Some((paths.len(), arcs.len()));
                eq.push(rows[i]);
                arcs.push(vec![]);
                next = adj[i].iter().copied().find(|&v| id[v].is_none());
            }
            paths.push(Path { arcs, rows: eq });
        }
        for (j, v) in cover.iter().enumerate().filter(|(_, v)| !v.is_empty()) {
            let (p, mut left) = id[v[0]]?;
            let mut right = left;
            for &i in v {
                let (q, t) = id[i]?;
                valid(q == p)?;
                left = left.min(t);
                right = right.max(t);
            }
            valid(right - left + 1 == v.len())?;
            let y = setup[j]?;
            let z = gate[y]?;
            let b = bin[j]?;
            valid(bin[y] == Some(b) && bin[z] == Some(b))?;
            paths[p].arcs[left].push(Arc {
                col: j,
                setup: y,
                gate: z,
                bin: b,
                load: load[j] + load[y],
                cost: lp.c[j] + lp.c[y],
                to: right + 1,
            });
        }
        valid(paths.len() >= 2 && paths.iter().all(|p| p.arcs.iter().all(|v| !v.is_empty())))?;
        let mut units = vec![vec![]; n];
        for (y, z) in gate.into_iter().enumerate() {
            if let Some(z) = z {
                valid(bin[z].is_some() && bin[z] == bin[y] && activation[y] != usize::MAX)?;
                units[z].push(y);
            }
        }
        let gates = units
            .into_iter()
            .enumerate()
            .filter_map(|(z, u)| (!u.is_empty()).then(|| (z, bin[z].unwrap(), u)))
            .collect();
        Some(Self {
            paths,
            capacity,
            load,
            limits,
            activation,
            gates,
            shared,
        })
    }
}
struct State {
    used: Vec<usize>,
    remaining: Vec<f64>,
    plans: Vec<Vec<Arc>>,
    cost: f64,
}
impl State {
    fn apply(&mut self, m: &Model, lp: &LinearProgram, i: usize, add: bool) {
        let s = if add { 1. } else { -1. };
        for a in &self.plans[i] {
            if !add {
                self.used[a.gate] -= 1;
            }
            if self.used[a.gate] == 0 {
                self.remaining[a.bin] -= s * m.load[a.gate];
                self.cost += s * lp.c[a.gate]
            }
            self.remaining[a.bin] -= s * a.load;
            self.cost += s * a.cost;
            if add {
                self.used[a.gate] += 1;
            }
        }
    }
    fn solve(
        &mut self,
        m: &Model,
        lp: &LinearProgram,
        rng: &mut Rng,
        end: Instant,
    ) -> Option<Vec<f64>> {
        let mut best = f64::INFINITY;
        let mut answer = None;
        let mut order: Vec<_> = (0..m.paths.len()).collect();
        let scale = lp.c.iter().sum::<f64>() / m.load.iter().sum::<f64>();
        let mut price = vec![0.; m.capacity.len()];
        let mut sweep = Sweep::default();
        for epoch in 0..5000 {
            if Instant::now() >= end {
                break;
            }
            rng.shuffle(&mut order);
            let t = (epoch % 80) as f64 / 80.;
            let penalty = scale * (0.25 + 8. * t * t);
            let noise = scale * (1. - t) * 0.3;
            for &i in &order {
                self.apply(m, lp, i, false);
                let path = &m.paths[i];
                // Exact marginal charges when the path touches each bin
                // once. On other inputs this is a heuristic scoring rule.
                sweep.run(path, |a, tail| {
                    let z = a.gate;
                    let free = self.used[z] != 0;
                    let w = a.load + if free { 0. } else { m.load[z] };
                    let cost = a.cost + if free { 0. } else { lp.c[z] };
                    let excess = (w - self.remaining[a.bin].max(0.)).max(0.);
                    cost + tail + w * (price[a.bin] + noise * rng.unit()) + penalty * excess
                });
                self.plans[i].clear();
                self.plans[i].extend(sweep.plan(path));
                self.apply(m, lp, i, true);
                if self.cost < best && self.remaining.iter().all(|&v| v >= -1e-8) && epoch > 0 {
                    let mut x = vec![0.; lp.num_vars];
                    for a in self.plans.iter().flatten() {
                        x[a.col] = 1.;
                        x[a.setup] = 1.;
                        x[a.gate] = 1.
                    }
                    let (err, value) = super::super::eval_primal(lp, &x);
                    if err <= 1e-7 && value < best {
                        best = value;
                        answer = Some(x)
                    }
                }
            }
            for (b, r) in price.iter_mut().enumerate() {
                *r = (*r - scale * self.remaining[b] / m.capacity[b] * 0.6).max(0.);
            }
        }
        answer
    }
}
pub(super) fn build(lp: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<Proposal> {
    let m = Model::read(lp)?;
    let mut state = State {
        used: vec![0; lp.num_vars],
        remaining: m.capacity.clone(),
        plans: vec![vec![]; m.paths.len()],
        cost: 0.,
    };
    let now = Instant::now();
    let point = state.solve(
        &m,
        lp,
        rng,
        now + end.saturating_duration_since(now) * 3 / 5,
    );
    let y = m.prices(lp, end);
    let bound = lp.safe_dual_bound(&y, &lp.lx, &lp.ux);
    Some(Proposal {
        point,
        bound,
        iters: 0,
    })
}

impl Model {
    // Split each shared charge among its users. Project positive usage
    // updates onto the simplex with that budget. The projection threshold
    // estimates the common activation for the next capacity update.
    // Only safe_dual_bound on the original LP can certify this proposal.
    fn prices(&self, lp: &LinearProgram, end: Instant) -> Vec<f64> {
        let mut price = vec![0.; self.capacity.len()];
        let mut rent = vec![0.; lp.num_vars];
        let mut dual = vec![0.; lp.num_cons];
        let mut best = 0.;
        let mut cert = dual.clone();
        let mut grad = vec![0.; self.capacity.len()];
        let mut counts = vec![0.; lp.num_vars];
        let mut buf = vec![];
        let mut sweep = Sweep::default();
        let units = self.gates.iter().map(|g| g.2.len()).sum::<usize>();
        let initial = self.gates.iter().map(|g| lp.c[g.0]).sum::<f64>() / (4. * units as f64);
        let normalization = (self.capacity.iter().sum::<f64>() / (4. * self.capacity.len() as f64))
            .powi(2)
            .max(1.);

        for step in 0..6000 {
            if Instant::now() >= end {
                break;
            }
            let alpha = initial.max(f64::EPSILON) * (-0.0019 * step as f64).exp();
            let mut value = 0.;
            for (b, &i) in self.limits.iter().enumerate() {
                grad[b] = -self.capacity[b];
                dual[i] = -price[b];
                value -= price[b] * self.capacity[b];
            }
            for &(z, b, ref ys) in &self.gates {
                let budget = lp.c[z] + price[b] * self.load[z];
                if step == 0 {
                    for &y in ys {
                        rent[y] = budget / ys.len() as f64
                    }
                } else {
                    buf.clear();
                    for &y in ys {
                        rent[y] += alpha * counts[y];
                        buf.push(rent[y]);
                    }
                    buf.sort_unstable_by(|a, b| b.total_cmp(a));
                    let mut sum = -budget;
                    let mut threshold = 0.;
                    for (k, &v) in buf.iter().enumerate() {
                        if v <= threshold {
                            break;
                        }
                        sum += v;
                        threshold = (sum / (k + 1) as f64).max(0.);
                    }
                    grad[b] += self.load[z] * (threshold / alpha).min(1.);
                    for &y in ys {
                        rent[y] = (rent[y] - threshold).max(0.)
                    }
                }
                for &y in ys {
                    counts[y] = 0.;
                    dual[self.shared[y]] = -rent[y];
                    dual[self.activation[y]] = -(lp.c[y] + price[b] * self.load[y] + rent[y]);
                }
            }
            for p in &self.paths {
                sweep.run(p, |a, tail| {
                    a.cost + a.load * price[a.bin] + rent[a.setup] + tail
                });
                for (&i, d) in p.rows.iter().zip(sweep.distance.windows(2)) {
                    dual[i] = d[0] - d[1];
                }
                value += sweep.distance[0];
                for a in sweep.plan(p) {
                    grad[a.bin] += a.load;
                    counts[a.setup] += 1.;
                }
            }
            if value > best {
                best = value;
                cert.copy_from_slice(&dual);
            }
            for (p, &g) in price.iter_mut().zip(&grad) {
                *p = (*p + alpha * g / normalization).max(0.)
            }
        }
        cert
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_prices_telescope_and_cover_every_interval() {
        let arc = |to, cost| Arc {
            to,
            cost,
            load: 0.,
            gate: 0,
            setup: 0,
            bin: 0,
            col: 0,
        };
        let path = Path {
            rows: vec![0, 1, 2],
            arcs: vec![
                vec![arc(2, 4.), arc(3, 9.), arc(1, 3.)],
                vec![arc(2, 5.), arc(3, 4.)],
                vec![arc(3, 2.)],
            ],
        };
        let mut s = Sweep::default();
        s.run(&path, |a, t| a.cost + t);
        assert_eq!(s.plan(&path).map(|a| a.to).collect::<Vec<_>>(), [2, 3]);
        assert_eq!(s.distance[0], 6.);
        for (i, arcs) in path.arcs.iter().enumerate() {
            for a in arcs {
                assert!(s.distance[i] - s.distance[a.to] <= a.cost);
            }
        }
        s.run(&path, |a, t| a.cost + t + 5.);
        assert_eq!(s.plan(&path).count(), 1);
        assert_eq!(s.distance[0], 14.);
    }
}
