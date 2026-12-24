//! A bounded primal search for small, dense general integer models.
//! The finite neighborhood admits cheap warm dual-simplex pivots even
//! when the original variables are one-sided. No local bound escapes.
use super::{
    BasisState, LinearProgram, LpStatus, MipResult, Status, eval_primal, solve_dual_simplex,
    solve_sparse_dual_simplex,
};
use crate::time::Instant;
use std::{cmp::Ordering, collections::BinaryHeap};

pub(super) const MAX_NODES: u64 = 12000;

pub(super) fn eligible(lp: &LinearProgram) -> bool {
    (2..=64).contains(&lp.num_vars)
        && (1..=64).contains(&lp.num_cons)
        && lp.is_int.iter().all(|v| *v)
        && lp.row_val.len() * 4 >= lp.num_vars * lp.num_cons
        && lp.ux.iter().zip(&lp.lx).any(|(u, l)| u - l > 1.)
}
struct Node {
    score: f64,
    lo: Vec<f64>,
    hi: Vec<f64>,
    basis: Option<BasisState>,
}
impl PartialEq for Node {
    fn eq(&self, b: &Self) -> bool {
        self.cmp(b) == Ordering::Equal
    }
}
impl Eq for Node {}
impl PartialOrd for Node {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}
impl Ord for Node {
    fn cmp(&self, b: &Self) -> Ordering {
        b.score.total_cmp(&self.score)
    }
}

pub(super) fn improve(
    lp: &LinearProgram,
    result: &mut MipResult,
    deadline: Option<Instant>,
    limit: u64,
) {
    if !matches!(result.status, Status::Feasible | Status::Unknown)
        || result.nodes >= limit
        || deadline.is_some_and(|d| Instant::now() >= d)
    {
        return;
    }
    let Some(root) = solve_sparse_dual_simplex(lp, None, None, None, 2000, false, deadline) else {
        return;
    };
    result.lp_iters += root.sol.iterations as u64;
    if root.sol.status != LpStatus::Optimal {
        return;
    }
    let mut lo = lp.lx.clone();
    let mut hi = lp.ux.clone();
    for (j, &v) in root.sol.x.iter().enumerate() {
        lo[j] = lo[j].max(v - 2.).ceil();
        hi[j] = hi[j].min(v + 2.).floor();
        if lo[j] > hi[j] || !lo[j].is_finite() || !hi[j].is_finite() {
            return;
        }
    }
    // When a few large costs dominate, always branching on the
    // highest cost can leave a long tail of tiny fractional decisions.
    // Use stable column order and a mean-cost penalty in that case.
    let max = lp.c.iter().map(|c| c.abs()).fold(0., f64::max);
    let mean = lp.c.iter().map(|c| c.abs()).sum::<f64>() / lp.num_vars as f64;
    let skewed = max > 2. * mean;
    let weight = if skewed { mean / 4. } else { max / 16. };
    let budget = if skewed { MAX_NODES } else { MAX_NODES / 2 };
    let mut heap = BinaryHeap::from([Node {
        lo,
        hi,
        score: 0.,
        basis: None,
    }]);
    let mut best = f64::INFINITY;
    for _ in 0..limit.saturating_sub(result.nodes).min(budget) {
        let Some(node) = heap.pop() else { break };
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        result.nodes += 1;
        let Some(sr) = solve_dual_simplex(
            lp,
            Some(&node.lo),
            Some(&node.hi),
            node.basis.as_ref(),
            200,
            false,
            deadline,
        ) else {
            continue;
        };
        let sol = sr.sol;
        result.lp_iters += sol.iterations as u64;
        if sol.status != LpStatus::Optimal || sol.safe_dual_bound >= best {
            continue;
        }
        let mut sum = 0.;
        let mut largest = f64::NEG_INFINITY;
        let mut chosen = None;
        for (k, &v) in sol.x.iter().enumerate() {
            let f = (v - v.round()).abs();
            sum += f;
            let impact = if skewed { 1. } else { f * lp.c[k].abs() };
            if f > 1e-7 && impact > largest {
                largest = impact;
                chosen = Some(k);
            }
        }
        let Some(j) = chosen else {
            let x: Vec<_> = sol.x.iter().map(|v| v.round()).collect();
            let (viol, obj) = eval_primal(lp, &x);
            if viol <= 1e-7 && obj.is_finite() && obj < best {
                best = obj;
                if result.status == Status::Unknown || obj < result.primal_obj {
                    result.x = x;
                    result.primal_obj = obj;
                    result.violation = viol;
                    result.status = Status::Feasible;
                }
            }
            continue;
        };
        let score = sol.primal_obj + weight * sum;
        let v = sol.x[j];
        let mut down = Node {
            lo: node.lo.clone(),
            hi: node.hi.clone(),
            score: score + weight * (v - v.floor()),
            basis: sr.basis.clone(),
        };
        down.hi[j] = v.floor();
        heap.push(down);
        let mut up = Node {
            lo: node.lo,
            hi: node.hi,
            score: score + weight * (v.ceil() - v),
            basis: sr.basis,
        };
        up.lo[j] = v.ceil();
        heap.push(up);
    }
}

/// Keep only the primal from a restricted search around the LP point.
pub(super) enum Repair {
    Packing,
    Differences,
}
impl Repair {
    const NODE_CAP: u64 = 300;
    pub(super) fn reserve(limit: u64) -> u64 {
        Self::NODE_CAP.min(limit / 3)
    }

    fn packing(lp: &LinearProgram, i: usize) -> bool {
        lp.uc[i] == 1.
            && (lp.row_ptr[i]..lp.row_ptr[i + 1])
                .all(|k| lp.row_val[k] == 1. && lp.is_int[lp.col_idx[k]])
    }
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        if !(128..=3000).contains(&lp.num_vars)
            || !(128..=2000).contains(&lp.num_cons)
            || !lp.is_int.contains(&false)
            || (0..lp.num_vars)
                .any(|j| lp.is_int[j] && (lp.lx[j] != 0. || !(1.0..=2.0).contains(&lp.ux[j])))
        {
            return None;
        }
        if (0..lp.num_cons).filter(|&i| Self::packing(lp, i)).count() * 2 > lp.num_cons {
            Some(Self::Packing)
        } else if (0..lp.num_cons).all(|i| {
            let mut a = vec![];
            let mut count = 0;
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                if lp.is_int[lp.col_idx[k]] {
                    count += 1;
                } else {
                    a.push(lp.row_val[k]);
                }
            }
            count == 1 && (a == [1., -1.] || a == [-1., 1.])
        }) {
            Some(Self::Differences)
        } else {
            None
        }
    }
    pub(super) fn improve(
        &self,
        lp: &LinearProgram,
        r: &mut MipResult,
        end: Option<Instant>,
        limit: u64,
    ) {
        let budget = limit.saturating_sub(r.nodes).min(Self::NODE_CAP);
        if r.status != Status::Feasible || budget == 0 {
            return;
        }
        let solver = match self {
            Self::Packing => super::solve_sparse_primal_simplex,
            Self::Differences => solve_sparse_dual_simplex,
        };
        let Some(sr) = solver(lp, None, None, None, 5000, false, end) else {
            return;
        };
        r.lp_iters += sr.sol.iterations as u64;
        if sr.sol.status != LpStatus::Optimal {
            return;
        }
        let mut sub = lp.clone();
        let root = &sr.sol.x;
        let mut free: Vec<_> = root.iter().map(|v| (v - v.round()).abs() > 1e-5).collect();
        if matches!(self, Self::Packing) {
            // Free fractional packs together, then allow exchanges in
            // cheap occupied packs to absorb the rounding residuals.
            let mut cheap = vec![];
            for i in 0..lp.num_cons {
                if !Self::packing(lp, i) {
                    continue;
                }
                let cols = &lp.col_idx[lp.row_ptr[i]..lp.row_ptr[i + 1]];
                if cols
                    .iter()
                    .any(|&j| (root[j] - root[j].round()).abs() > 1e-5)
                {
                    for &j in cols {
                        free[j] = true;
                    }
                } else if cols.iter().any(|&j| root[j] > 0.5) {
                    let cost = cols
                        .iter()
                        .map(|&j| lp.c[j].abs())
                        .fold(f64::INFINITY, f64::min);
                    cheap.push((cost, i));
                }
            }
            cheap.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut count = free
                .iter()
                .enumerate()
                .filter(|&(j, &open)| open && lp.is_int[j])
                .count();
            for (_, i) in cheap {
                if count >= lp.num_vars / 5 {
                    break;
                }
                for &j in &lp.col_idx[lp.row_ptr[i]..lp.row_ptr[i + 1]] {
                    if !free[j] {
                        count += 1;
                        free[j] = true;
                    }
                }
            }
        } else {
            for (j, open) in free.iter_mut().enumerate() {
                *open |= (r.x[j] - root[j]).abs() > 1e-5;
            }
        }
        for (j, open) in free.into_iter().enumerate() {
            if !open && lp.is_int[j] {
                sub.lx[j] = root[j].round().clamp(lp.lx[j], lp.ux[j]);
                sub.ux[j] = sub.lx[j];
            }
        }
        let candidate =
            super::solve_mip_with_ub(&sub, false, 0, end, budget, f64::INFINITY, 0, false);
        r.nodes += candidate.nodes;
        r.lp_iters += candidate.lp_iters;
        r.fj_moves += candidate.fj_moves;
        let (err, z) = eval_primal(lp, &candidate.x);
        if err <= 1e-7 && z < r.primal_obj && z >= r.dual_bound {
            r.x = candidate.x;
            r.primal_obj = z;
            r.violation = err;
        }
    }
}

// Sum upper rows with nonnegative weights -y. If every coefficient
// in the aggregate is positive, a finite box follows directly.
pub(super) fn envelope(lp: &LinearProgram, y: &[f64]) -> Option<LinearProgram> {
    if y.len() != lp.num_cons
        || lp.lx.iter().any(|&l| l < 0.)
        || lp.ux.iter().all(|u| u.is_finite())
    {
        return None;
    }
    let y: Vec<_> = y.iter().map(|v| v.min(0.)).collect();
    let mut rhs = 0.;
    for (i, &v) in y.iter().enumerate() {
        if v < 0. {
            rhs = (-v).mul_add(lp.uc[i], rhs).next_up();
        }
    }
    if !rhs.is_finite() || rhs <= 0. {
        return None;
    }
    let mut bounded = lp.clone();
    for (j, u) in bounded.ux.iter_mut().enumerate() {
        let a = (lp.reduced_interval(j, &y).0 - lp.c[j]).next_down();
        if a <= 0. || !a.is_finite() {
            return None;
        }
        *u = u.min((rhs / a).next_up().floor());
    }
    Some(bounded)
}

/// Search the variables that can still move within five basis points
/// of the priced relaxation. Reduced-cost fixing preserves every point
/// below the cutoff, so any bound from this tree must be capped there.
pub(super) fn kernel(
    lp: &LinearProgram,
    y: &[f64],
    integer_obj: bool,
    seed: u64,
    deadline: Option<Instant>,
    nodes: u64,
) -> Option<MipResult> {
    let base = lp.safe_dual_bound_raw(y, &lp.lx, &lp.ux);
    let cutoff = base + 0.0005 * base.abs();
    if !cutoff.is_finite() {
        return None;
    }
    let mut reduced = lp.clone();
    if !super::reduced_cost_fix(lp, y, cutoff, &mut reduced.lx, &mut reduced.ux)
        || (lp.lx == reduced.lx && lp.ux == reduced.ux)
    {
        return None;
    }
    let end = deadline.map(|d| {
        let now = Instant::now();
        now + (d.saturating_duration_since(now) * 2 / 3).min(std::time::Duration::from_millis(1250))
    });
    let mut k = super::solve_mip_with_ub(
        &reduced,
        integer_obj,
        seed,
        end,
        5000.min(nodes / 3),
        f64::INFINITY,
        0,
        false,
    );
    k.dual_bound = k.dual_bound.min(cutoff);
    Some(k)
}
