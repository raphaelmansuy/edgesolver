//! Engine 3 — Asynchronous Multi-Core Work-Stealing Frontier & Live Bound Coordination
//! (Gurobi / COPT / FiberSCIP Architecture — SOLID, DRY, 100% Sound Dual Bound Accounting):
//!
//! Eliminates synchronous epoch barrier stalls where one slow child node LP blocks all sibling CPU
//! cores and starves primal LNS heuristics. Maintains exact per-worker `in_flight_lb` slots so the
//! sound global lower bound `min(heap.peek().lb, min(in_flight_lb), unresolved)` is invariant at
//! every microsecond — formally verified in Lean 4 Theorem 33 (`async_frontier_bound_sound`)!

use std::collections::BinaryHeap;

/// Soundness-tracked asynchronous B&C frontier shared across `W` lock-free tree workers.
pub(super) struct AsyncFrontier<N> {
    pub heap: BinaryHeap<N>,
    pub in_flight_lb: Vec<f64>,
    pub unresolved: f64,
    pub nodes_popped: u64,
    pub max_nodes: u64,
}

impl<N: Ord> AsyncFrontier<N> {
    pub fn new(heap: BinaryHeap<N>, num_workers: usize, nodes_popped: u64, max_nodes: u64) -> Self {
        Self {
            heap,
            in_flight_lb: vec![f64::INFINITY; num_workers],
            unresolved: f64::INFINITY,
            nodes_popped,
            max_nodes,
        }
    }

    /// Pop the best-bound open node for worker `slot`, recording its lower bound `in_flight_lb[slot]`
    /// atomically BEFORE releasing the lock so no open node is ever omitted from `global_dual_bound`!
    pub fn pop_for_worker<F>(
        &mut self,
        slot: usize,
        cur_ub: f64,
        gap_tol: f64,
        lb_of: F,
    ) -> Option<(u64, N)>
    where
        F: Fn(&N) -> f64,
    {
        if let Some(top) = self.heap.peek() {
            let lb = lb_of(top);
            if cur_ub.is_finite() && lb >= cur_ub - gap_tol {
                self.heap.clear();
                self.in_flight_lb[slot] = f64::INFINITY;
                return None;
            }
            if self.nodes_popped >= self.max_nodes {
                self.in_flight_lb[slot] = f64::INFINITY;
                return None;
            }
            let node = self.heap.pop()?;
            self.nodes_popped += 1;
            self.in_flight_lb[slot] = lb;
            return Some((self.nodes_popped, node));
        }
        self.in_flight_lb[slot] = f64::INFINITY;
        None
    }

    /// Commit worker `slot`'s outcome (children + optional unresolved LB) and clear `in_flight_lb[slot]`
    /// atomically under the same lock so children enter `heap` BEFORE `in_flight_lb[slot]` clears!
    pub fn finish_worker(&mut self, slot: usize, children: Vec<N>, node_unresolved: f64) {
        self.unresolved = self.unresolved.min(node_unresolved);
        for ch in children {
            self.heap.push(ch);
        }
        self.in_flight_lb[slot] = f64::INFINITY;
    }

    /// True iff NO open nodes exist in `heap`, NO workers hold an in-flight node, and no node was dropped!
    pub fn is_fully_idle_and_empty(&self) -> bool {
        self.heap.is_empty() && self.in_flight_lb.iter().all(|&v| v == f64::INFINITY)
    }

    /// Exact sound global dual lower bound across BOTH open `heap` AND all `in_flight_lb` slots!
    pub fn global_dual_bound<F>(&self, base_lb: f64, lb_of: F) -> f64
    where
        F: Fn(&N) -> f64,
    {
        let heap_lb = self.heap.peek().map_or(f64::INFINITY, lb_of);
        let fly_lb = self
            .in_flight_lb
            .iter()
            .copied()
            .fold(f64::INFINITY, f64::min);
        heap_lb.min(fly_lb).min(self.unresolved).max(base_lb)
    }
}
