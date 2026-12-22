//! Reversible root repair. Restrictions, conflicts and LP bounds here
//! are private to a dive. Only a checked primal point can escape.
use super::{Instant, LinearProgram, eval_primal, propagate_row, solve_relaxation_lp_4tier};
use crate::{
    Rng,
    presolve::{PresolveOutcome, presolve},
};
use std::time::Duration;

struct Trail<'a> {
    p: &'a LinearProgram,
    l: Vec<f64>,
    u: Vec<f64>,
    log: Vec<(usize, f64, f64)>,
    dirty: Vec<usize>,
    pending: Vec<bool>,
    end: Instant,
    work: usize,
}

impl<'a> Trail<'a> {
    fn new(p: &'a LinearProgram, l: &[f64], u: &[f64], end: Instant) -> Self {
        Self {
            p,
            l: l.to_vec(),
            u: u.to_vec(),
            log: vec![],
            dirty: vec![],
            pending: vec![false; p.num_cons],
            end,
            work: 0,
        }
    }

    fn fixed(p: &'a LinearProgram, x: &[f64], end: Instant) -> Option<Self> {
        if x.len() != p.num_vars {
            return None;
        }
        let mut tr = Trail::new(p, &p.lx, &p.ux, end);
        for (j, &v) in x.iter().enumerate() {
            if p.is_int[j] {
                let fixed = v.round();
                if fixed < p.lx[j] || fixed > p.ux[j] {
                    return None;
                }
                tr.l[j] = fixed;
                tr.u[j] = fixed;
            }
        }
        Some(tr)
    }
    fn undo(&mut self, mark: usize) {
        for (j, l, u) in self.log.drain(mark..).rev() {
            self.l[j] = l;
            self.u[j] = u;
        }
        for i in self.dirty.drain(..) {
            self.pending[i] = false;
        }
    }

    // Some(false) is a contradiction. None means the budget ran out.
    fn apply(&mut self, j: usize, l: f64, u: f64) -> Option<bool> {
        let p = self.p;
        let dirty = &mut self.dirty;
        let pending = &mut self.pending;
        let log = &mut self.log;
        let record = |j: usize,
                      l: f64,
                      u: f64,
                      queue: &mut Vec<usize>,
                      queued: &mut [bool],
                      changes: &mut Vec<_>| {
            changes.push((j, l, u));
            for &i in &p.row_idx[p.col_ptr[j]..p.col_ptr[j + 1]] {
                // Repricing a dense objective row after every decision is
                // quadratic. Defer wide rows to the full completion check.
                if !queued[i] && p.row_ptr[i + 1] - p.row_ptr[i] <= 512 {
                    queued[i] = true;
                    queue.push(i);
                }
            }
        };
        record(j, self.l[j], self.u[j], dirty, pending, log);
        self.l[j] = l;
        self.u[j] = u;
        while let Some(i) = dirty.pop() {
            pending[i] = false;
            self.work += p.row_ptr[i + 1] - p.row_ptr[i];
            if self.work >= 16384 {
                self.work = 0;
                if Instant::now() >= self.end || log.len() > 500_000 {
                    return None;
                }
            }
            if !propagate_row(p, i, &mut self.l, &mut self.u, |k, a, b| {
                record(k, a, b, dirty, pending, log)
            }) {
                return Some(false);
            }
        }
        Some(true)
    }

    fn finish(&self, guide: &[f64], iters: &mut u64) -> Option<Vec<f64>> {
        let p = self.p;
        let x: Vec<_> = (0..p.num_vars)
            .map(|j| guide[j].max(self.l[j]).min(self.u[j]))
            .collect();
        if eval_primal(p, &x).0 <= 1e-7 {
            return Some(x);
        }
        self.recourse(iters)
    }

    fn recourse(&self, iters: &mut u64) -> Option<Vec<f64>> {
        let p = self.p;
        if p.is_int.iter().all(|&b| b) || Instant::now() >= self.end {
            return None;
        }
        // There are no discrete choices left. Eliminate fixed columns
        // before solving the continuous recourse problem once.
        let mut reduced = p.clone();
        reduced.lx.copy_from_slice(&self.l);
        reduced.ux.copy_from_slice(&self.u);
        reduced.is_int.fill(false);
        let PresolveOutcome::Reduced(pre) = presolve(&reduced) else {
            return None;
        };
        let x = if pre.lp.num_vars == 0 {
            pre.unreduce_x(&[])
        } else {
            if Instant::now() >= self.end {
                return None;
            }
            let sol = solve_relaxation_lp_4tier(&pre.lp, None, None, 3000, Some(self.end));
            *iters += sol.iterations as u64;
            pre.unreduce_x(&sol.x)
        };
        (eval_primal(p, &x).0 <= 1e-7).then_some(x)
    }

    fn dive(&mut self, guide: &[f64], order: &[(usize, f64)], iters: &mut u64) -> Option<Vec<f64>> {
        let mut alternatives = Vec::new();
        let mut pos = 0;
        let mut failed = 0;
        loop {
            if Instant::now() >= self.end {
                return None;
            }
            while pos < order.len() && self.l[order[pos].0] >= self.u[order[pos].0] {
                pos += 1;
            }
            if pos == order.len() {
                return self.finish(guide, iters);
            }
            let (j, preferred) = order[pos];
            let (l, u) = (self.l[j], self.u[j]);
            let target = preferred.clamp(l, u);
            if !target.is_finite() || target.abs() >= (1u64 << 52) as f64 {
                return None;
            }
            // The two residual intervals are disjoint and exclude the
            // trial value even for a general integer with a wide domain.
            let mark = self.log.len();
            if target > l {
                alternatives.push((mark, pos, l, target - 1.));
            }
            if target < u {
                alternatives.push((mark, pos, target + 1., u));
            }
            if self.apply(j, target, target)? {
                pos += 1;
                continue;
            }
            loop {
                failed += 1;
                if failed >= 128 {
                    return None;
                }
                let (mark, k, a, b) = alternatives.pop()?;
                self.undo(mark);
                pos = k;
                if self.apply(order[pos].0, a, b)? {
                    break;
                }
            }
        }
    }
}

// A short positive equality gives few alternatives for meeting demand.
// Decide those variables before the many auxiliaries they determine.
fn demands(p: &LinearProgram) -> Vec<usize> {
    let mut width = vec![usize::MAX; p.num_vars];
    for i in 0..p.num_cons {
        let row = p.row_ptr[i]..p.row_ptr[i + 1];
        if p.lc[i] != p.uc[i] || p.lc[i] == 0. || row.len() > 64 {
            continue;
        }
        if p.row_val[row.clone()]
            .iter()
            .all(|&a| a.signum() == p.lc[i].signum())
        {
            for &j in &p.col_idx[row.clone()] {
                width[j] = width[j].min(row.len());
            }
        }
    }
    width
}

// If the ordinary box bound already matches the global lower bound,
// reaching it requires every priced column at its cheaper endpoint.
// Search only the remaining face, then let the caller verify the gap.
pub(super) fn face(
    p: &LinearProgram,
    l: &[f64],
    u: &[f64],
    guide: &[f64],
    lower: f64,
    deadline: Option<Instant>,
) -> Option<Vec<f64>> {
    let now = Instant::now();
    let budget = deadline
        .map_or(Duration::from_millis(60), |d| {
            d.saturating_duration_since(now) / 16
        })
        .min(Duration::from_millis(60));
    if budget < Duration::from_millis(2)
        || !lower.is_finite()
        || p.is_int.contains(&false)
        || p.num_vars > 200_000
        || p.row_val.len() > 1_000_000
    {
        return None;
    }
    let floor = p.safe_dual_bound(&vec![0.; p.num_cons], l, u);
    if !floor.is_finite() || (floor - lower).abs() > 1e-7 {
        return None;
    }
    let mut tr = Trail::new(p, l, u, now + budget);
    for (j, &c) in p.c.iter().enumerate() {
        if c == 0. {
            continue;
        }
        let v = if c < 0. { u[j] } else { l[j] };
        if !v.is_finite() || v < tr.l[j] || v > tr.u[j] {
            return None;
        }
        if tr.l[j] != tr.u[j] && !tr.apply(j, v, v)? {
            return None;
        }
    }
    let widths = demands(p);
    let mut order: Vec<_> = (0..p.num_vars)
        .filter(|&j| tr.l[j] < tr.u[j])
        .map(|j| {
            (
                j,
                if widths[j] == usize::MAX {
                    guide[j].round()
                } else {
                    (guide[j] - 1e-6).ceil().max(1.)
                },
            )
        })
        .collect();
    order.sort_unstable_by_key(|&(j, _)| (widths[j], j));
    tr.dive(guide, &order, &mut 0)
}

pub(super) fn search(
    p: &LinearProgram,
    l: &[f64],
    u: &[f64],
    guide: &[f64],
    seed: u64,
    deadline: Option<Instant>,
    iters: &mut u64,
) -> Option<(Vec<f64>, f64)> {
    let now = Instant::now();
    let budget = deadline
        .map_or(Duration::from_millis(300), |d| {
            d.saturating_duration_since(now) / 4
        })
        .min(Duration::from_millis(300));
    if budget < Duration::from_millis(2)
        || p.num_vars > 200_000
        || p.row_val.len() > 1_000_000
        || guide.iter().any(|v| !v.is_finite())
    {
        return None;
    }
    let mut indices: Vec<_> = (0..p.num_vars)
        .filter(|&j| p.is_int[j] && l[j] < u[j])
        .collect();
    if indices.len() < 32 {
        return None;
    }
    let end = now + budget;
    let mut tr = Trail::new(p, l, u, end);
    let mixed = p.is_int.contains(&false);
    let widths = demands(p);
    let mut rng = Rng(seed ^ 0x71a1);
    let mut best = None;
    let mut rank = guide.to_vec();
    for pass in 0..6 {
        if Instant::now() >= end {
            break;
        }
        tr.undo(0);
        rank.copy_from_slice(guide);
        if pass == 0 {
            // Preserve some spare capacity for the continuous subproblem.
            indices.sort_unstable_by(|&j, &k| p.c[j].total_cmp(&p.c[k]).then(j.cmp(&k)));
        } else {
            let jitter = match pass {
                1 => 0.,
                2 => 0.05,
                _ => 0.2,
            };
            for &j in &indices {
                rank[j] += jitter * rng.unit();
            }
            indices.sort_unstable_by(|&j, &k| {
                widths[j]
                    .cmp(&widths[k])
                    .then_with(|| rank[k].total_cmp(&rank[j]))
                    .then(j.cmp(&k))
            });
        }
        let order: Vec<_> = indices
            .iter()
            .map(|&j| {
                let v = guide[j].clamp(l[j], u[j]);
                let goal = if pass == 0 && mixed {
                    (v - 0.25).ceil()
                } else if pass > 0 && (widths[j] != usize::MAX || pass >= 3) {
                    (v - 1e-6).ceil()
                } else {
                    v.round()
                };
                (j, goal)
            })
            .collect();
        if let Some(x) = tr.dive(guide, &order, iters) {
            let (_, cost) = eval_primal(p, &x);
            if best.as_ref().is_none_or(|&(_, v)| cost < v) {
                best = Some((x, cost));
            }
            // On a mixed model a tiny change of the guide near a threshold
            // can switch expensive capacity on or off. Rescore alternate
            // thresholds using the same propagation and recourse checks.
            if pass == 0 && mixed && p.row_val.len() > 100_000 {
                for threshold in [0.5, 0.125, 0.75, 0.375] {
                    if Instant::now() >= end {
                        break;
                    }
                    tr.undo(0);
                    let order: Vec<_> = indices
                        .iter()
                        .map(|&j| (j, (guide[j].clamp(l[j], u[j]) - threshold).ceil()))
                        .collect();
                    if let Some(x) = tr.dive(guide, &order, iters) {
                        let (_, cost) = eval_primal(p, &x);
                        if best.as_ref().is_none_or(|&(_, v)| cost < v) {
                            best = Some((x, cost));
                        }
                    }
                }
            }
            if !mixed || p.row_val.len() > 100_000 {
                break;
            }
        }
    }
    best
}

pub(super) fn gate(p: &LinearProgram, j: usize) -> Option<(usize, usize)> {
    if p.lx[j] != 0. || p.ux[j] != 1. || p.col_ptr[j + 1] - p.col_ptr[j] != 2 {
        return None;
    }
    let mut sides = [None; 2];
    for k in p.col_ptr[j]..p.col_ptr[j + 1] {
        let i = p.row_idx[k];
        if p.row_ptr[i + 1] - p.row_ptr[i] != 2 {
            continue;
        }
        let a = p.col_val[k];
        if p.uc[i] != a.max(0.) {
            continue;
        }
        let t = p.row_ptr[i] + usize::from(p.col_idx[p.row_ptr[i]] == j);
        let v = p.col_idx[t];
        if p.row_val[t] > 0. && p.lx[v] == 0. && !p.is_int[v] {
            sides[usize::from(a > 0.)] = Some(v);
        }
    }
    match sides {
        [Some(v), Some(w)] if v != w => Some((v, w)),
        _ => None,
    }
}

/// When every discrete choice is a zero-cost switch, an accurate
/// relaxation may supply the entire discrete assignment in one pass.
pub(super) fn all_gates(p: &LinearProgram) -> bool {
    p.is_int.contains(&true)
        && p.is_int
            .iter()
            .enumerate()
            .all(|(j, &integer)| !integer || (p.c[j] == 0. && gate(p, j).is_some()))
}

/// Complementary gates v <= M b, w <= N (1-b) admit a common-mode
/// cancellation when v and w have opposite columns in the other rows.
/// The difference determines the active gate. Other rows can break this
/// symmetry, so this is strictly a proposal, verified on the entire LP.
pub(super) fn cancel(p: &LinearProgram, guide: &[f64]) -> Option<Vec<f64>> {
    if !p.is_int.contains(&false) {
        return None;
    }
    let mut x = guide.to_vec();
    let mut pairs = 0;
    for j in 0..p.num_vars {
        if !p.is_int[j] {
            continue;
        }
        x[j] = guide[j].round();
        if let Some((v, w)) = gate(p, j) {
            let net = x[v] - x[w];
            x[v] = net.max(0.);
            x[w] = (-net).max(0.);
            x[j] = f64::from(net > 0.);
            pairs += 1;
        }
    }
    if pairs == 0 {
        return None;
    }
    let (viol, cost) = eval_primal(p, &x);
    if std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
        eprintln!("mip cancellation pairs={pairs} viol={viol} cost={cost}");
    }
    (viol <= 1e-7).then_some(x)
}

/// Fix a feasible discrete pattern. Cancellation preserves differences,
/// but the remaining continuous variables can have a better arrangement.
pub(super) fn refit(
    p: &LinearProgram,
    x: &[f64],
    deadline: Option<Instant>,
    iters: &mut u64,
) -> Option<Vec<f64>> {
    let now = Instant::now();
    let limit = Duration::from_millis(65);
    let budget = deadline.map_or(limit, |d| {
        (d.saturating_duration_since(now) / 16).min(limit)
    });
    if budget.is_zero() {
        return None;
    }
    Trail::fixed(p, x, now + budget)?.recourse(iters)
}

/// An accepted integer residual can become a large row residual after
/// literal rounding. Fix the discrete point and solve its continuous
/// recourse with the same reconstruction and checks as a dive.
pub(super) fn snap(p: &LinearProgram, r: &mut super::MipResult, deadline: Option<Instant>) {
    if !matches!(r.status, super::Status::Feasible | super::Status::Optimal)
        || !p.is_int.contains(&false)
        || !p
            .is_int
            .iter()
            .zip(&r.x)
            .any(|(&int, &v)| int && v.fract() != 0.)
    {
        return;
    }
    let now = Instant::now();
    let end = now + Duration::from_millis(30);
    let end = deadline.map_or(end, |d| d.min(end));
    if now >= end {
        return;
    }
    let Some(tr) = Trail::fixed(p, &r.x, end) else {
        return;
    };
    if let Some(x) = tr.finish(&r.x, &mut r.lp_iters) {
        let (violation, cost) = eval_primal(p, &x);
        if violation <= 1e-7
            && cost.is_finite()
            && cost >= r.dual_bound - 1e-7
            && cost <= r.primal_obj + 1e-7 * r.primal_obj.abs().max(1.)
            && p.is_int
                .iter()
                .zip(&x)
                .all(|(&int, &v)| !int || v.fract() == 0.)
        {
            r.x = x;
            r.primal_obj = cost;
            r.violation = violation;
            // The caller tests closure again using the unchanged bound.
            r.status = super::Status::Feasible;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trail(p: &LinearProgram) -> Trail<'_> {
        Trail::new(p, &p.lx, &p.ux, Instant::now() + Duration::from_secs(2))
    }

    #[test]
    fn objective_face_honors_all_endpoints_and_rolls_back_on_failure() {
        let mut p = LinearProgram::from_triplets(
            3,
            1,
            4.,
            vec![-2., 1., 0.],
            vec![0.; 3],
            vec![1.; 3],
            vec![1.],
            vec![1.],
            vec![true; 3],
            vec![],
            vec![(0, 0, 1.), (0, 1, 1.), (0, 2, 1.)],
        );
        assert_eq!(
            face(&p, &p.lx, &p.ux, &[0.3; 3], 2., None),
            Some(vec![1., 0., 0.])
        );
        assert!(face(&p, &p.lx, &p.ux, &[0.3; 3], 3., None).is_none());
        p.c[1] = -1.;
        assert!(face(&p, &p.lx, &p.ux, &[0.3; 3], 1., None).is_none());
        assert_eq!(p.ux, [1.; 3]);
    }

    #[test]
    fn contradiction_unwinds_the_whole_chain() {
        // x=y=z, x+z<=1. Every individual box is initially [0,1].
        let p = LinearProgram::from_triplets(
            3,
            3,
            0.,
            vec![1.; 3],
            vec![0.; 3],
            vec![1.; 3],
            vec![0., 0., f64::NEG_INFINITY],
            vec![0., 0., 1.],
            vec![true; 3],
            vec![],
            vec![
                (0, 0, 1.),
                (0, 1, -1.),
                (1, 1, 1.),
                (1, 2, -1.),
                (2, 0, 1.),
                (2, 2, 1.),
            ],
        );
        let mut tr = trail(&p);
        assert_eq!(tr.apply(0, 1., 1.), Some(false));
        assert!(tr.log.len() > 1);
        tr.undo(0);
        assert_eq!((&tr.l, &tr.u), (&p.lx, &p.ux));
        assert!(tr.dirty.is_empty() && !tr.pending.contains(&true));
        let x = tr
            .dive(&[1.; 3], &[(0, 1.), (1, 1.), (2, 1.)], &mut 0)
            .unwrap();
        assert_eq!(x, [0.; 3]);
    }

    #[test]
    fn general_integer_alternatives_and_continuous_completion() {
        // 2x=y with y integral, fixed odd y is impossible.
        let p = LinearProgram::from_triplets(
            3,
            2,
            0.,
            vec![0., 0., 1.],
            vec![0.; 3],
            vec![2., 4., 10.],
            vec![0., 7.],
            vec![0., 7.],
            vec![true, true, false],
            vec![],
            vec![(0, 0, 2.), (0, 1, -1.), (1, 1, 1.), (1, 2, 1.)],
        );
        let x = trail(&p)
            .dive(&[0.5, 1., 6.], &[(1, 1.), (0, 0.)], &mut 0)
            .unwrap();
        assert_eq!(eval_primal(&p, &x).0, 0.);
        assert_ne!(x[1], 1.);
    }

    #[test]
    fn deferred_rows_still_reject_invalid_completions() {
        let n = 513;
        let p = LinearProgram::from_triplets(
            n,
            1,
            0.,
            vec![0.; n],
            vec![0.; n],
            vec![1.; n],
            vec![1.],
            vec![1.],
            vec![true; n],
            vec![],
            (0..n).map(|j| (0, j, 1.)).collect(),
        );
        let mut tr = trail(&p);
        let mut order: Vec<_> = (0..n).map(|j| (j, 0.)).collect();
        assert!(tr.dive(&p.lx, &order, &mut 0).is_none());
        tr.undo(0);
        order[0].1 = 1.;
        assert!(tr.dive(&p.lx, &order, &mut 0).is_some());
        assert!(search(&p, &p.lx, &p.ux, &p.lx, 0, Some(Instant::now()), &mut 0).is_none());
    }

    #[test]
    fn signed_rows_preserve_all_enumerated_completions() {
        let mut rng = Rng(82);
        for _ in 0..128 {
            let mut entries = vec![];
            let mut l = vec![];
            let mut u = vec![];
            for i in 0..6 {
                for _ in 0..4 {
                    entries.push((i, rng.index(7), rng.index(7) as f64 - 3.));
                }
                l.push(-(rng.index(3) as f64));
                u.push(rng.index(3) as f64);
            }
            let p = LinearProgram::from_triplets(
                7,
                6,
                0.,
                vec![0.; 7],
                vec![0.; 7],
                vec![1.; 7],
                l,
                u,
                vec![true; 7],
                vec![],
                entries,
            );
            let mut tr = trail(&p);
            let feasible: Vec<_> = (0..128u32)
                .map(|bits| std::array::from_fn::<_, 7, _>(|j| ((bits >> j) & 1) as f64))
                .filter(|x| eval_primal(&p, x).0 == 0.)
                .collect();
            for j in 0..7 {
                for v in [0., 1.] {
                    let ok = tr.apply(j, v, v).unwrap();
                    for x in feasible.iter().filter(|x| x[j] == v) {
                        assert!(ok && (0..7).all(|k| tr.l[k] <= x[k] && x[k] <= tr.u[k]));
                    }
                    tr.undo(0);
                    assert_eq!((&tr.l, &tr.u), (&p.lx, &p.ux));
                }
            }
        }
    }
}
