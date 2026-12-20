//! Local improvement of verified incumbents. If a profitable change violates
//! a row, every feasible completion must change some other column of that
//! row in the opposite direction. Explore short chains of those repairs.
//! This is a primal heuristic. Failure never changes a dual or a domain.
use super::{LinearProgram, eval_primal};
use std::time::Instant;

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
impl Exchange<'_> {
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

pub(super) fn polish(
    lp: &LinearProgram,
    start: &[f64],
    obj: f64,
    deadline: Option<Instant>,
) -> Option<(Vec<f64>, f64)> {
    if lp.num_vars > 30_000 || start.len() != lp.num_vars || !obj.is_finite() {
        return None;
    }
    let mut active: Vec<_> = (0..lp.num_vars)
        .filter(|&j| lp.c[j] != 0. && lp.is_int[j] && lp.lx[j] < lp.ux[j])
        .collect();
    if active.is_empty() {
        return None;
    }
    active.sort_by(|&a, &b| lp.c[b].abs().total_cmp(&lp.c[a].abs()));
    let mut state = Exchange {
        lp,
        x: start.to_vec(),
        activity: vec![0.; lp.num_cons],
        trail: Vec::new(),
        chosen: Vec::new(),
        best: Vec::new(),
        gain: 0.,
        fuel: 120_000,
        deadline,
    };
    lp.mul_a(start, &mut state.activity);
    let mut changed = false;
    for _ in 0..12 {
        if state.expired() {
            break;
        }
        let mut progress = false;
        for depth in 1..=4 {
            state.best.clear();
            state.gain = 0.;
            for &j in &active {
                if state.expired() {
                    break;
                }
                let dx = -lp.c[j].signum();
                let target = state.x[j] + dx;
                if target < lp.lx[j] - 1e-8 || target > lp.ux[j] + 1e-8 {
                    continue;
                }
                state.visit(j, dx, 0., depth);
            }
            if !state.best.is_empty() {
                for k in 0..state.best.len() {
                    let (j, dx) = state.best[k];
                    state.write(j, dx);
                    state.x[j] += dx;
                }
                state.trail.clear();
                changed = true;
                progress = true;
                break;
            }
        }
        if !progress {
            break;
        }
    }
    if !changed {
        return None;
    }
    let (v, z) = eval_primal(lp, &state.x);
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
