//! Local improvement of verified incumbents. If a profitable change violates
//! a row, every feasible completion must change some other column of that
//! row in the opposite direction. Explore short chains of those repairs.
//! This is a primal heuristic. Failure never changes a dual or a domain.
use super::{LinearProgram, eval_primal};
use crate::time::Instant;

struct Exchange<'a> {
    lp: &'a LinearProgram,
    x: Vec<f64>,
    activity: Vec<f64>,
    // Restore the previous floating-point activities exactly on backtracking.
    trail: Vec<(usize, f64)>,
    chosen: Vec<(usize, f64)>,
    best: Vec<(usize, f64)>,
    gain: f64,
    fuel: usize,
    deadline: Option<Instant>,
}
impl<'a> Exchange<'a> {
    fn new(lp: &'a LinearProgram, start: &[f64], deadline: Option<Instant>) -> Self {
        let mut state = Self {
            lp,
            x: start.to_vec(),
            activity: vec![0.; lp.num_cons],
            trail: Vec::new(),
            chosen: Vec::new(),
            best: Vec::new(),
            gain: 0.,
            fuel: super::work::Plan::new(lp).exchange,
            deadline,
        };
        lp.mul_a(start, &mut state.activity);
        state
    }
    fn commit(&mut self) {
        for k in 0..self.best.len() {
            let (j, dx) = self.best[k];
            self.write(j, dx);
            self.x[j] += dx;
        }
        self.trail.clear();
        self.best.clear();
        self.gain = 0.;
    }

    fn expired(&self) -> bool {
        self.fuel == 0 || self.deadline.is_some_and(|d| Instant::now() >= d)
    }
    fn write(&mut self, j: usize, dx: f64) {
        let lp = self.lp;
        for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
            let r = lp.row_idx[k];
            self.trail.push((r, self.activity[r]));
            self.activity[r] = dx.mul_add(lp.col_val[k], self.activity[r]);
        }
    }
    // A short row offers fewer repair choices. Only touched rows can break.
    fn blocker(&self) -> Option<(usize, f64)> {
        let mut best = None;
        let mut width = usize::MAX;
        for &(i, _) in &self.trail {
            let a = self.activity[i];
            let delta = a.clamp(self.lp.lc[i], self.lp.uc[i]) - a;
            if delta.abs() > 1e-7 {
                let count = self.lp.row_ptr[i + 1] - self.lp.row_ptr[i];
                if count < width {
                    width = count;
                    best = Some((i, delta));
                }
            }
        }
        best
    }
    fn visit(&mut self, j: usize, dx: f64, gain: f64, depth: usize) {
        let lp = self.lp;
        if !dx.is_finite() || dx.abs() < 1e-10 || self.fuel == 0 {
            return;
        }
        self.fuel -= 1;
        let gain = gain - dx * lp.c[j];
        if depth == 1 && gain <= self.gain + 1e-8 {
            return;
        }
        let saved = self.trail.len();
        self.write(j, dx);
        self.chosen.push((j, dx));
        if let Some((i, delta)) = self.blocker() {
            if depth > 1 {
                for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                    if self.fuel == 0 || self.fuel.is_multiple_of(128) && self.expired() {
                        break;
                    }
                    let v = lp.col_idx[k];
                    if self.chosen.iter().any(|&(c, _)| c == v) {
                        continue;
                    }
                    let mut step = delta / lp.row_val[k];
                    if lp.is_int[v] {
                        step = step.signum() * (step.abs() - 1e-9).ceil().max(1.);
                    }
                    let target = (self.x[v] + step).clamp(lp.lx[v], lp.ux[v]);
                    self.visit(v, target - self.x[v], gain, depth - 1);
                }
            }
        } else if gain > self.gain + 1e-8 {
            self.gain = gain;
            self.best.clone_from(&self.chosen);
        }
        self.chosen.pop();
        while self.trail.len() > saved {
            let (r, old) = self.trail.pop().unwrap();
            self.activity[r] = old;
        }
    }
}

pub(super) type Move = (Vec<f64>, f64);

/// Preserve the best-improvement trajectory used by branching. The eager
/// alternative is a private primal candidate until the tree returns.
/// Both share one deadline and start at exactly the same point.
pub(super) fn portfolio(
    lp: &LinearProgram,
    start: &[f64],
    obj: f64,
    deadline: Option<Instant>,
) -> (Option<Move>, Option<Move>) {
    if lp.num_vars > 30_000
        || start.len() != lp.num_vars
        || !obj.is_finite()
        || deadline.is_some_and(|d| Instant::now() >= d)
    {
        return (None, None);
    }
    let mut active: Vec<_> = (0..lp.num_vars)
        .filter(|&j| lp.c[j] != 0. && lp.is_int[j] && lp.lx[j] < lp.ux[j])
        .collect();
    if active.is_empty() {
        return (None, None);
    }
    active.sort_by(|&a, &b| lp.c[b].abs().total_cmp(&lp.c[a].abs()));
    let primary = search(lp, start, obj, deadline, false, &active);
    let mut alternative = search(lp, start, obj, deadline, true, &active)
        .filter(|(_, z)| *z < primary.as_ref().map_or(obj, |v| v.1) - 1e-8);
    // A divergent pair of trajectories can expose different free moves.
    // Use only the remaining allowance to complete the better one.
    if let Some((x, z)) = &alternative
        && primary.is_some()
        && let Some(next) = search(lp, x, *z, deadline, true, &active)
    {
        alternative = Some(next);
    }
    (primary, alternative)
}

#[cfg(test)]
pub(super) fn polish(
    lp: &LinearProgram,
    start: &[f64],
    obj: f64,
    deadline: Option<Instant>,
) -> Option<Move> {
    let (first, second) = portfolio(lp, start, obj, deadline);
    second.or(first)
}

fn search(
    lp: &LinearProgram,
    start: &[f64],
    obj: f64,
    deadline: Option<Instant>,
    eager: bool,
    active: &[usize],
) -> Option<Move> {
    if deadline.is_some_and(|d| Instant::now() >= d) {
        return None;
    }
    let mut state = Exchange::new(lp, start, deadline);
    let mut changed = false;
    for pass in 0..12 {
        if state.expired() {
            break;
        }
        let mut progress = false;
        for depth in 1..=4 {
            state.best.clear();
            state.gain = 0.;
            for &j in active {
                if state.expired() {
                    break;
                }
                let dx = -lp.c[j].signum();
                let target = state.x[j] + dx;
                if target < lp.lx[j] - 1e-8 || target > lp.ux[j] + 1e-8 {
                    continue;
                }
                state.visit(j, dx, 0., depth);
                // A global best-move scan can exhaust the allowance after
                // one exchange. Batch independent short repairs on the
                // first pass. Each trial sees all earlier slack updates.
                if eager && pass == 0 && depth <= 2 && !state.best.is_empty() {
                    state.commit();
                    changed = true;
                    progress = true;
                }
            }
            if progress && depth == 2 {
                break;
            }
            if !state.best.is_empty() {
                state.commit();
                changed = true;
                progress = true;
                break;
            }
        }
        if !progress {
            break;
        }
    }
    if std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
        eprintln!(
            "mip exchange eager={eager} visits={}",
            super::work::Plan::new(lp).exchange - state.fuel
        );
    }
    if !changed {
        return None;
    }
    let (v, z) = eval_primal(lp, &state.x);
    if std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
        eprintln!("mip exchange before={obj} after={z} violation={v}");
    }
    (v <= 1e-7 && z < obj - 1e-8).then_some((state.x, z))
}

/// After reversing presolve, the original bounds can be tighter than the
/// rounded solution suggests. Intersect each objective-improving ray with
/// all incident rows, then check the entire original model before publishing.
pub(super) fn sweep(lp: &LinearProgram, result: &mut super::MipResult) {
    if !matches!(
        result.status,
        super::Status::Optimal | super::Status::Feasible
    ) || !lp.is_int.contains(&true)
        || result.x.len() != lp.num_vars
    {
        return;
    }
    let mut x = result.x.clone();
    let mut ax = vec![0.; lp.num_cons];
    lp.mul_a(&x, &mut ax);
    for (j, value) in x.iter_mut().enumerate() {
        if lp.c[j] == 0. {
            continue;
        }
        let direction = -lp.c[j].signum();
        let mut room = if direction > 0. {
            lp.ux[j] - *value
        } else {
            *value - lp.lx[j]
        };
        let column = lp.col_ptr[j]..lp.col_ptr[j + 1];
        for k in column.clone() {
            let i = lp.row_idx[k];
            let a = lp.col_val[k] * direction;
            let limit = if a > 0. { lp.uc[i] } else { lp.lc[i] };
            room = room.min((limit - ax[i]) / a);
        }
        if !room.is_finite() || room <= 1e-12 {
            continue;
        }
        if lp.is_int[j] {
            room = (room + 1e-10).floor();
        }
        if room <= 0. {
            continue;
        }
        let old = *value;
        *value = direction.mul_add(room, old).clamp(lp.lx[j], lp.ux[j]);
        for k in column {
            let i = lp.row_idx[k];
            ax[i] = lp.col_val[k].mul_add(*value - old, ax[i]);
        }
    }
    let (err, z) = eval_primal(lp, &x);
    if err <= 1e-7 && z < result.primal_obj - 1e-9 {
        result.primal_obj = z;
        result.violation = err;
        result.x = x;
        if result.dual_bound > z + 1e-7 {
            result.dual_bound = f64::NEG_INFINITY;
            result.status = super::Status::Feasible;
        }
    }
}

// Maintain the change in total integer violation for each binary flip.
// Only crossing the boundary of a unit-coefficient row changes the
// marginal costs of the other flips on that row.
pub(super) fn walk(p: &LinearProgram, deadline: Option<Instant>) -> Option<Vec<f64>> {
    if p.num_vars == 0
        || p.num_vars > 2000
        || p.row_val.len() > 500000
        || !p.is_int.iter().all(|&i| i)
        || p.lx.iter().any(|&v| v != 0.)
        || p.ux.iter().any(|&v| v != 1.)
        || p.c.iter().any(|&c| c >= 0. || c != p.c[0])
        || p.lc.iter().any(|&l| l != f64::NEG_INFINITY)
        || p.uc.iter().any(|&u| u < 0. || u.fract() != 0.)
        || p.row_val.iter().any(|&a| a.abs() != 1.)
    {
        return None;
    }
    let now = Instant::now();
    let limit = std::time::Duration::from_millis(100);
    let end = now
        + deadline.map_or(limit, |d| {
            (d.saturating_duration_since(now) / 20).min(limit)
        });
    if now >= end {
        return None;
    }
    let n = p.num_vars;
    let mut x = vec![0.0_f64; n];
    let mut r = vec![0.; p.num_cons];
    p.mul_a(&x, &mut r);
    let mut delta = vec![0i32; n];
    let mut total = 0.;
    for (i, v) in r.iter_mut().enumerate() {
        *v -= p.uc[i];
        total += v.max(0.);
        for k in p.row_ptr[i]..p.row_ptr[i + 1] {
            let j = p.col_idx[k];
            let dx = p.row_val[k] * (1. - 2. * x[j]);
            delta[j] += ((*v + dx).max(0.) - v.max(0.)) as i32;
        }
    }
    let mut best = None;
    let mut age = vec![0; n];
    let mut improving = true;
    for step in 1..=30000 {
        if step % 16 == 1 && Instant::now() >= end {
            break;
        }
        if improving && total == 0. && step > 1 {
            best = Some(x.clone());
        }
        let old = if improving { 0. } else { 1. };
        let Some(j) = (0..n)
            .filter(|&j| x[j] == old)
            .min_by_key(|&j| (age[j] != 0 && age[j] + 7 >= step, delta[j], age[j]))
        else {
            break;
        };
        total += delta[j] as f64;
        age[j] = step;
        let d = 1. - 2. * x[j];
        x[j] = 1. - x[j];
        delta[j] = -delta[j];
        for k in p.col_ptr[j]..p.col_ptr[j + 1] {
            let i = p.row_idx[k];
            let before = r[i];
            let after = before + d * p.col_val[k];
            r[i] = after;
            if before != 0. && after != 0. {
                continue;
            }
            for q in p.row_ptr[i]..p.row_ptr[i + 1] {
                let v = p.col_idx[q];
                if v == j {
                    continue;
                }
                let a = p.row_val[q] * (1. - 2. * x[v]);
                delta[v] += ((after + a).max(0.) - after.max(0.) - (before + a).max(0.)
                    + before.max(0.)) as i32;
            }
        }
        improving = !improving || total == 0.;
    }
    best.filter(|x| eval_primal(p, x).0 <= 1e-7)
}

/// Interleaved production and capacity models can pay for continuous
/// shortage even when the integer pattern cannot move on its own.
pub(super) fn has_recourse(lp: &LinearProgram) -> bool {
    lp.num_vars <= 30_000
        && lp.is_int.contains(&true)
        && (0..lp.num_vars)
            .any(|j| !lp.is_int[j] && lp.c[j] > 0. && lp.lx[j].is_finite() && !lp.ux[j].is_finite())
}

/// Try decreasing expensive continuous quantities. Geometric steps allow
/// partial transfers when a full move saturates a downstream row.
pub(super) fn continuous(
    lp: &LinearProgram,
    start: &[f64],
    obj: f64,
    end: Option<Instant>,
) -> Option<Move> {
    if end.is_some_and(|d| Instant::now() >= d) || start.len() != lp.num_vars {
        return None;
    }
    let mut active: Vec<_> = (0..lp.num_vars)
        .filter(|&j| {
            !lp.is_int[j] && lp.c[j] > 0. && lp.lx[j].is_finite() && start[j] > lp.lx[j] + 1e-7
        })
        .collect();
    if active.is_empty() {
        return None;
    }
    let weight = |j: usize| lp.c[j] * (start[j] - lp.lx[j]);
    active.sort_by(|&a, &b| weight(b).total_cmp(&weight(a)));
    let mut state = Exchange::new(lp, start, end);
    for depth in [4, 5, 6] {
        for &j in &active {
            for fraction in [1., 0.5, 0.25, 0.125, 0.0625] {
                if state.expired() {
                    break;
                }
                let amount = (state.x[j] - lp.lx[j]) * fraction;
                state.visit(j, -amount, 0., depth);
                if !state.best.is_empty() {
                    state.commit();
                }
            }
            if state.expired() {
                break;
            }
        }
    }
    let (v, z) = eval_primal(lp, &state.x);
    (v <= 1e-7 && z < obj - 1e-8).then_some((state.x, z))
}
