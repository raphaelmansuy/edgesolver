//! Eliminate continuous excess variables in binary covering problems.
//! A column -s with s >= 0 and cost p turns Ax - s <= b into the
//! hinge p max(Ax-b,0). Equality also requires Ax >= b. The dual
//! projection has lower endpoint -p in both cases. All dual prices
//! are evaluated on the original matrix, including ignored rows.
use super::super::eval_primal;
use super::super::work::Plan;
use super::{Instant, LinearProgram, Proposal, Rng, row, valid};

struct Limit {
    slack: usize,
    rhs: f64,
    cover: bool,
    norm: f64,
    unit: f64,
}

struct Cover {
    limits: Vec<Option<Limit>>,
    rows: Vec<usize>,
    cols: Vec<usize>,
    matrix: Vec<Vec<(usize, f64)>>,
    scale: f64,
}

// A deletion creates a local covering problem. Only the positive
// coefficients in the hard rows permit pruning by unresolved demands.
struct Repair<'a> {
    model: &'a Cover,
    lp: &'a LinearProgram,
    end: Instant,
    mask: Vec<u64>,
    missing: Vec<usize>,
    chosen: Vec<usize>,
    best: Vec<usize>,
    price: f64,
}

impl<'a> Repair<'a> {
    fn bit(i: usize) -> u64 {
        1u64 << (i % 64)
    }
    fn new(model: &'a Cover, lp: &'a LinearProgram, end: Instant) -> Self {
        // A collision can only cause extra work. Verify all activities.
        let mask = model
            .matrix
            .iter()
            .map(|col| col.iter().fold(0, |m, &(i, _)| m | Self::bit(i)))
            .collect();
        Self {
            model,
            lp,
            end,
            mask,
            missing: vec![],
            chosen: vec![],
            best: vec![],
            price: 0.,
        }
    }

    fn fill(&mut self, x: &[f64], act: &mut [f64], remaining: usize, cost: f64) {
        let mut pivot = None;
        let mut needed = 0;
        for &i in &self.missing {
            if act[i] < self.model.limits[i].as_ref().unwrap().rhs - 1e-8 {
                pivot.get_or_insert(i);
                needed |= Self::bit(i);
            }
        }
        let Some(i) = pivot else {
            if cost < self.price - 1e-7 {
                self.price = cost;
                self.best.clone_from(&self.chosen);
            }
            return;
        };
        if remaining == 0 {
            return;
        }
        for (j, _) in row(self.lp, i) {
            if remaining == 1 && self.mask[j] & needed != needed {
                continue;
            }
            if !self.lp.is_int[j] || x[j] != 0. || self.chosen.contains(&j) {
                continue;
            }
            if remaining > 1 && Instant::now() >= self.end {
                break;
            }
            self.chosen.push(j);
            let price = self.model.toggle(self.lp, act, j, 1.);
            self.fill(x, act, remaining - 1, cost + price);
            self.model.toggle(self.lp, act, j, -1.);
            self.chosen.pop();
        }
    }

    fn replace(&mut self, x: &mut [f64], act: &mut [f64], out: &[usize]) -> bool {
        self.missing.clear();
        self.price = 0.;
        self.best.clear();
        for &j in out {
            self.price -= self.model.toggle(self.lp, act, j, -1.);
            for &(i, _) in &self.model.matrix[j] {
                let r = self.model.limits[i].as_ref().unwrap();
                if r.cover && act[i] < r.rhs - 1e-8 {
                    self.missing.push(i)
                }
            }
        }
        self.missing
            .sort_unstable_by_key(|&i| (self.lp.row_ptr[i + 1] - self.lp.row_ptr[i], i));
        self.missing.dedup();
        let before = self.price;
        self.fill(x, act, out.len(), 0.);
        let improved = self.price < before;
        if improved {
            for &j in out {
                x[j] = 0.
            }
        }
        for &j in if improved { self.best.as_slice() } else { out } {
            x[j] = 1.;
            self.model.toggle(self.lp, act, j, 1.);
        }
        improved
    }

    fn improve(&mut self, x: &mut [f64], act: &mut [f64], depth: usize) {
        let mut selected: Vec<_> = self
            .model
            .cols
            .iter()
            .copied()
            .filter(|&j| x[j] > 0.)
            .collect();
        if selected.len() > 512 && depth > 1 {
            return;
        }
        for _ in 0..6 {
            let mut changed = false;
            selected.sort_by_cached_key(|&j| {
                let damage = self.model.matrix[j]
                    .iter()
                    .map(|&(i, a)| {
                        let r = self.model.limits[i].as_ref().unwrap();
                        self.lp.c[r.slack] * (act[i] - r.rhs).max(0.).min(a.max(0.))
                    })
                    .sum::<f64>();
                std::cmp::Reverse(damage as i64)
            });
            for (k, &a) in selected.iter().enumerate() {
                if x[a] == 0. {
                    continue;
                }
                if Instant::now() >= self.end {
                    return;
                }
                if depth == 1 {
                    changed |= self.replace(x, act, &[a]);
                    continue;
                }
                for &b in &selected[k + 1..] {
                    if x[b] != 0. && self.replace(x, act, &[a, b]) {
                        changed = true;
                        break;
                    }
                    if Instant::now() >= self.end {
                        return;
                    }
                }
            }
            if !changed {
                break;
            }
            selected.clear();
            selected.extend(self.model.cols.iter().copied().filter(|&j| x[j] > 0.));
        }
    }
}

impl Cover {
    fn read(lp: &LinearProgram) -> Option<Self> {
        valid(
            lp.num_vars <= 100_000
                && lp.num_cons <= 50_000
                && lp.row_val.len() <= 1_000_000
                && lp.lx.iter().all(|&x| x == 0.)
                && lp.c.iter().all(|&v| v > 0. && v.is_finite()),
        )?;
        let cols: Vec<_> = (0..lp.num_vars).filter(|&j| lp.is_int[j]).collect();
        valid(
            !cols.is_empty() && cols.len() < lp.num_vars && cols.iter().all(|&j| lp.ux[j] == 1.),
        )?;
        let mut limits: Vec<Option<Limit>> = (0..lp.num_cons).map(|_| None).collect();
        let mut matrix = vec![vec![]; lp.num_vars];
        let mut used = vec![false; lp.num_vars];
        let mut rows = vec![];
        for (i, slot) in limits.iter_mut().enumerate() {
            if !lp.uc[i].is_finite() {
                continue;
            }
            let mut aux = row(lp, i).filter(|&(j, _)| !lp.is_int[j]);
            let Some((s, -1.)) = aux.next() else { continue };
            if aux.next().is_some() {
                continue;
            }
            valid(!std::mem::replace(&mut used[s], true))?;
            let cover = lp.lc[i] == lp.uc[i];
            let mut norm = 0.;
            let mut unit = 0f64;
            for (j, v) in row(lp, i).filter(|&(j, _)| j != s) {
                valid(!cover || v > 0.)?;
                matrix[j].push((i, v));
                norm += v.abs();
                unit = unit.max(v.abs());
            }
            valid(norm > 0.)?;
            *slot = Some(Limit {
                slack: s,
                rhs: lp.uc[i],
                cover,
                norm,
                unit,
            });
            rows.push(i);
        }
        valid(
            rows.len() >= lp.num_cons / 2
                && rows.iter().any(|&i| limits[i].as_ref().unwrap().cover),
        )?;
        let scale = cols.iter().map(|&j| lp.c[j]).sum::<f64>() / cols.len() as f64;
        Some(Self {
            limits,
            rows,
            cols,
            matrix,
            scale,
        })
    }

    // On a fixed-cardinality face, minimizing sum x(1-x) amounts to
    // maximizing squared norm. Linearize the concave penalty at a slow
    // average, so only persistent selections acquire a growing bias.
    // Tightening soft rows to equalities is ONLY a starting heuristic.
    fn project(&self, lp: &LinearProgram, end: Instant) -> Option<Vec<f64>> {
        let card = self.rows.iter().copied().find(|&i| {
            let r = self.limits[i].as_ref().unwrap();
            !r.cover
                && r.rhs > 0.
                && r.rhs.fract() == 0.
                && r.rhs < self.cols.len() as f64
                && r.norm == self.cols.len() as f64
                && row(lp, i).all(|(j, a)| j == r.slack || a == 1.)
        })?;
        let mut weights = vec![0.; lp.num_cons];
        let mut sigma = weights.clone();
        for &i in &self.rows {
            let r = self.limits[i].as_ref()?;
            weights[i] = if i == card {
                16.
            } else if r.cover {
                1.
            } else {
                4.
            };
            sigma[i] = weights[i] / (r.norm * r.unit);
        }
        let mut step = vec![0.; lp.num_vars];
        for &j in &self.cols {
            let norm = self.matrix[j]
                .iter()
                .map(|&(i, a)| weights[i] * a.abs() / self.limits[i].as_ref().unwrap().unit)
                .sum::<f64>();
            step[j] = 0.99 / norm.max(1.);
        }
        let mut x = vec![0.; lp.num_vars];
        let mut avg = x.clone();
        let mut y = vec![0.; lp.num_cons];
        let mut act = y.clone();
        let mut best = f64::INFINITY;
        let mut seed = None;
        for t in 0usize..6400 {
            if t % 16 == 0 && Instant::now() >= end {
                break;
            }
            let beta = t.saturating_sub(400) as f64 * 0.00008;
            act.fill(0.);
            for &j in &self.cols {
                let c = lp.c[j] * (0.25 / self.scale) - beta * avg[j];
                let next = self.advance(j, c, step[j], &y, &mut x, &mut act);
                avg[j] = 0.98 * avg[j] + 0.02 * next;
            }
            for &i in &self.rows {
                let r = self.limits[i].as_ref()?;
                y[i] += sigma[i] * (r.rhs - act[i]);
                if !r.cover && i != card {
                    y[i] = y[i].min(0.);
                }
            }
            if t % 100 == 99 {
                act.fill(0.);
                let mut score = 0.;
                for &j in &self.cols {
                    if x[j] > 0.5 {
                        score += self.toggle(lp, &mut act, j, 1.);
                    }
                }
                for &i in &self.rows {
                    let r = self.limits[i].as_ref()?;
                    if r.cover {
                        score += self.scale * (r.rhs - act[i]).max(0.);
                    }
                }
                if score < best {
                    best = score;
                    seed = Some(x.clone());
                }
            }
        }
        seed
    }

    fn reduced(&self, j: usize, c: f64, y: &[f64]) -> f64 {
        self.matrix[j].iter().fold(c, |v, &(i, a)| v - a * y[i])
    }

    fn advance(
        &self,
        j: usize,
        c: f64,
        step: f64,
        y: &[f64],
        x: &mut [f64],
        act: &mut [f64],
    ) -> f64 {
        let r = self.reduced(j, c, y);
        let next = (x[j] - step * r).clamp(0., 1.);
        let pred = 2. * next - x[j];
        x[j] = next;
        if pred != 0. {
            for &(i, a) in &self.matrix[j] {
                act[i] += a * pred
            }
        }
        next
    }

    fn price(&self, lp: &LinearProgram, end: Instant) -> (f64, Vec<f64>, u64) {
        // Revisit the full matrix each epoch. An inactive column must
        // be at zero. It still contributes to every certified bound.
        const EPOCH: u64 = 256;
        let mut y = vec![0.; lp.num_cons];
        let mut prices = y.clone();
        let mut x = vec![0.; lp.num_vars];
        let mut avg = x.clone();
        let mut act = vec![0.; lp.num_cons];
        let mut step = vec![0.; lp.num_vars];
        let mut factor = vec![0.; lp.num_cons];
        let mut active = self.cols.clone();
        // Start with larger primal moves. Restore balanced steps after
        // four epochs to reduce the long tail of dual infeasibility.
        let mut scale = self.scale / 4.;
        for &j in &self.cols {
            let norm = self.matrix[j]
                .iter()
                .map(|t| t.1.abs() / self.limits[t.0].as_ref().unwrap().unit)
                .sum::<f64>();
            step[j] = 0.95 / (scale * norm.max(1.));
        }
        for &i in &self.rows {
            let r = self.limits[i].as_ref().unwrap();
            factor[i] = scale / (r.norm * r.unit);
        }
        let mut bound = f64::NEG_INFINITY;
        let mut iters = 0;
        let epochs = Plan::new(lp).price_epochs as u64;
        // Freeze guidance at a fixed prefix. Further pricing only strengthens
        // the certificate and cannot reshuffle the primal trajectory.
        let mut guide = None;
        for t in 1..=EPOCH * epochs {
            if t % 16 == 1 && Instant::now() >= end {
                break;
            }
            act.fill(0.);
            let alpha = 1. / (((t - 1) % EPOCH + 1) as f64);
            for &j in &active {
                let next = self.advance(j, lp.c[j], step[j], &y, &mut x, &mut act);
                avg[j] += (next - avg[j]) * (2. / (t as f64 + 1.));
            }
            for &i in &self.rows {
                let r = self.limits[i].as_ref().unwrap();
                let lo = -lp.c[r.slack] * (1. - 1e-12);
                let hi = if r.cover { f64::INFINITY } else { 0. };
                y[i] = (y[i] + factor[i] * (r.rhs - act[i])).clamp(lo, hi);
                prices[i] += (y[i] - prices[i]) * alpha;
            }
            iters = t;
            if t % (EPOCH / 2) == 0 {
                bound = bound.max(lp.safe_dual_bound_raw(&y, &lp.lx, &lp.ux));
            }
            if t % EPOCH != 0 {
                continue;
            }
            bound = bound.max(lp.safe_dual_bound_raw(&prices, &lp.lx, &lp.ux));
            if t == EPOCH * epochs.min(16) {
                guide = Some(avg.clone());
            }
            if t == 4 * EPOCH {
                for v in &mut step {
                    *v *= scale / self.scale;
                }
                scale = self.scale;
            }
            // Averaged prices and a shrinking margin prevent repeatedly
            // dropping columns that oscillate around zero reduced cost.
            let margin = self.scale * (10. / t as f64).clamp(1e-4, 0.1);
            act.fill(0.);
            active.clear();
            for &j in &self.cols {
                if t < 2 * EPOCH || x[j] > 0. || self.reduced(j, lp.c[j], &prices) <= margin {
                    active.push(j);
                    for &(i, a) in &self.matrix[j] {
                        act[i] += a.abs();
                    }
                }
            }
            for &i in &self.rows {
                let r = self.limits[i].as_ref().unwrap();
                factor[i] = scale / (act[i].max(r.unit) * r.unit);
            }
        }
        (bound, guide.unwrap_or(avg), iters)
    }

    fn toggle(&self, lp: &LinearProgram, act: &mut [f64], j: usize, d: f64) -> f64 {
        let mut price = d * lp.c[j];
        for &(i, w) in &self.matrix[j] {
            let r = self.limits[i].as_ref().unwrap();
            let old = (act[i] - r.rhs).max(0.);
            act[i] += d * w;
            price += lp.c[r.slack] * ((act[i] - r.rhs).max(0.) - old);
        }
        price
    }
    fn plan(
        &self,
        lp: &LinearProgram,
        end: Instant,
        guide: &[f64],
        rng: &mut Rng,
    ) -> Option<Vec<f64>> {
        let mut repair = Repair::new(self, lp, end);
        let mut best = f64::INFINITY;
        let mut point: Option<Vec<f64>> = None;
        let mut x = vec![0.; lp.num_vars];
        let mut act = vec![0.; lp.num_cons];
        let mut cover: Vec<_> = self
            .rows
            .iter()
            .copied()
            .filter(|&i| self.limits[i].as_ref().unwrap().cover)
            .collect();

        let now = Instant::now();
        let seed = self.project(lp, now + end.saturating_duration_since(now) * 3 / 4);
        let trace = std::env::var_os("EDGESOLVER_TRACE_MIP").is_some();
        for attempt in 0..Plan::new(lp).repairs {
            if Instant::now() >= end {
                break;
            }
            x.fill(0.);
            act.fill(0.);
            // A common random threshold preserves the order of the averaged
            // relaxation. Use it for periodic restarts, then repair uncovered
            // rows. Keep the projected start when one is available.
            let start = if attempt == 0
                && let Some(v) = seed.as_ref()
            {
                Some((v.as_slice(), 0.5))
            } else if attempt % 8 == 0 && guide.iter().any(|&v| v > 0.) {
                Some((guide, 0.25 + 0.5 * rng.unit()))
            } else {
                None
            };
            if let Some((start, cutoff)) = start {
                for &j in &self.cols {
                    if start[j] <= cutoff {
                        continue;
                    }
                    x[j] = 1.;
                    self.toggle(lp, &mut act, j, 1.);
                }
            } else if attempt % 8 != 0
                && let Some(ref old) = point
            {
                let keep = 0.8 + 0.19 * rng.unit();
                for &j in &self.cols {
                    if old[j] > 0. && rng.unit() < keep {
                        x[j] = 1.;
                        self.toggle(lp, &mut act, j, 1.);
                    }
                }
            }
            rng.shuffle(&mut cover);
            let bias = 0.2 + 2. * rng.unit();
            for &i in &cover {
                let r = self.limits[i].as_ref()?;
                while act[i] < r.rhs - 1e-8 {
                    if Instant::now() >= end {
                        return point;
                    }
                    let mut pick = None;
                    let mut low = f64::INFINITY;
                    for (j, _) in row(lp, i).filter(|&(j, _)| lp.is_int[j] && x[j] == 0.) {
                        let mut gain = 0.;
                        let mut price = lp.c[j];
                        for &(k, a) in &self.matrix[j] {
                            let limit = self.limits[k].as_ref()?;
                            let excess = act[k] - limit.rhs;
                            if limit.cover {
                                gain += (-excess).clamp(0., a)
                            }
                            let cost = lp.c[limit.slack] * ((excess + a).max(0.) - excess.max(0.));
                            price += cost.clamp(-self.scale * 0.1, self.scale * 3.);
                        }
                        let score =
                            price * (1. + rng.unit() * 0.15) / (gain * (1. + bias * guide[j]));
                        if score < low {
                            pick = Some(j);
                            low = score
                        }
                    }
                    let j = pick?;
                    x[j] = 1.;
                    self.toggle(lp, &mut act, j, 1.);
                }
            }
            repair.improve(&mut x, &mut act, 1);
            if attempt % 64 == 0 {
                repair.improve(&mut x, &mut act, 2)
            }
            for &i in &self.rows {
                let r = self.limits[i].as_ref()?;
                x[r.slack] = (act[i] - r.rhs).max(0.);
            }
            let (v, obj) = eval_primal(lp, &x);
            if v <= 1e-7 && obj < best {
                if trace {
                    eprintln!("mip cover attempt={} obj={obj}", attempt + 1);
                }
                best = obj;
                point = Some(x.clone())
            }
        }
        point
    }
}

pub(super) fn build(lp: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<Proposal> {
    let model = Cover::read(lp)?;
    let now = Instant::now();
    let span = end.saturating_duration_since(now);
    let pricing = (span * 2 / 5).max(span.saturating_sub(std::time::Duration::from_secs(3)));
    let (bound, guide, iters) = model.price(lp, now + pricing);
    if std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
        eprintln!(
            "mip cover price iters={iters} bound={bound} plan={:?}",
            Plan::new(lp)
        );
    }
    let point = model.plan(lp, end, &guide, rng);
    Some(Proposal {
        point,
        bound,
        iters,
    })
}

#[test]
fn prices_and_pair_repair_agree_with_enumeration() {
    // a,b cover disjoint pairs. Neither can be changed alone. c,d
    // repartition the same demands without the extra capacity charge.
    for p in [1, 3, 7, 37, 500] {
        let text = format!(
            "Min 4 a + 4 b + 5 c + 5 d + 2 s + 2 t + 2 u + 2 v + {p} h\nSubject To\n a + b <= 2\n a + c - s = 1\n a + d - t = 1\n b + c - u = 1\n b + d - v = 1\n a + b - h <= 1\nBinary a b c d\nEnd"
        );
        let lp = crate::lp_fmt::parse(&text).unwrap().lp;
        let mut exact = f64::INFINITY;
        for mask in 0u32..16 {
            let [a, b, c, d] = [0, 1, 2, 3].map(|j| ((mask >> j) & 1) as f64);
            let loads = [a + c, a + d, b + c, b + d];
            if loads.iter().any(|&w| w < 1.) {
                continue;
            }
            let cost = 4. * (a + b)
                + 5. * (c + d)
                + 2. * (loads.iter().sum::<f64>() - 4.)
                + (p as f64) * (a + b - 1.).max(0.);
            exact = exact.min(cost);
        }
        let end = Instant::now() + std::time::Duration::from_millis(100);
        let model = Cover::read(&lp).unwrap();
        let (bound, guide, _) = model.price(&lp, end);
        assert!(bound.is_finite() && bound <= exact);
        let end = Instant::now() + std::time::Duration::from_millis(100);
        let x = model.plan(&lp, end, &guide, &mut Rng(0)).unwrap();
        assert_eq!(eval_primal(&lp, &x), (0., exact));
        let mut changed = lp.clone();
        let slack = changed.var_names.iter().position(|s| s == "h").unwrap();
        changed.lx[slack] = 1.;
        assert!(Cover::read(&changed).is_none());
    }
}

#[test]
fn projection_ignores_redundant_supports() {
    let seed = |redundant: &str| {
        let text = format!(
            "Min a + b + 2 c + s + t + 10 u\nSubject To\n{redundant} a + c - s = 1\n b + c - t = 1\n a + b + c - u <= 1\nBinary a b c\nEnd"
        );
        let lp = crate::lp_fmt::parse(&text).unwrap().lp;
        let model = Cover::read(&lp).unwrap();
        let end = Instant::now() + std::time::Duration::from_secs(1);
        let x = model.project(&lp, end).unwrap();
        assert!(x[2] > 0.5);
        x
    };
    assert_eq!(seed(""), seed(" a + b >= 0\n"));
}
