//! A bounded primal search for small, dense general integer models.
//! The finite neighborhood admits cheap warm dual-simplex pivots even
//! when the original variables are one-sided. No local bound escapes.
use super::{
    BasisState, LinearProgram, LpStatus, MipResult, Status, eval_primal, solve_dual_simplex,
    solve_sparse_dual_simplex,
};
use std::{cmp::Ordering, collections::BinaryHeap, time::Instant};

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
