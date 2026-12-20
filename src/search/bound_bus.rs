//! Lock-Free Concurrent Multi-Paradigm `BoundBus` (Primal + Dual Sidecar Coordination)!
//!
//! Eliminates the "Specialization Cliff": lets a fast Primal Local-Search worker (e.g., VRP/JSSP/LNS)
//! and an Exact Dual-Bound worker (e.g., Sparse MILP B&C, Exact BPC, or Global MINLP) run
//! simultaneously on the same model, exchanging:
//!   - Monotonically improving verified Primal Upper Bounds (`best_ub` + incumbent `best_x`)
//!   - Monotonically improving mathematically certified Dual Lower Bounds (`best_lb`)
//!   - Instant zero-lock termination signal whenever `best_lb >= best_ub - gap_tol`!
use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
};

/// Shared concurrent primal/dual/clause/bound blackboard (`BoundBus` 3.0, 100% safe Rust).
pub struct BoundBus {
    best_ub_bits: AtomicU64,
    best_lb_bits: AtomicU64,
    stopped: AtomicBool,
    gap_tol: f64,
    incumbent: Mutex<Option<(f64, Vec<f64>)>>,
    /// Global tightened integer/continuous variable bounds `(var_idx, is_lower, bound)` shared across workers!
    shared_bounds: Mutex<Vec<(usize, bool, i64)>>,
    /// Global learned binary nogood clauses `(lit0, lit1)` exchanged across CP-SAT/CP-LNS workers!
    shared_clauses: Mutex<Vec<(i32, i32)>>,
    updates: AtomicU64,
}

impl BoundBus {
    /// Create a new `BoundBus` with optimality closure tolerance `gap_tol` (default e.g. `1e-6`).
    pub fn new(gap_tol: f64) -> Self {
        Self {
            best_ub_bits: AtomicU64::new(f64::INFINITY.to_bits()),
            best_lb_bits: AtomicU64::new(f64::NEG_INFINITY.to_bits()),
            stopped: AtomicBool::new(false),
            gap_tol: gap_tol.max(0.0),
            incumbent: Mutex::new(None),
            shared_bounds: Mutex::new(Vec::new()),
            shared_clauses: Mutex::new(Vec::new()),
            updates: AtomicU64::new(0),
        }
    }

    /// Publish a globally valid integer bound tightening (`is_lower`: `x[var] >= val`, else `x[var] <= val`).
    pub fn publish_var_bound(&self, var: usize, is_lower: bool, val: i64) {
        let mut g = self.shared_bounds.lock().unwrap();
        if g.len() < 4_096 && !g.contains(&(var, is_lower, val)) {
            g.push((var, is_lower, val));
            self.updates.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Snapshot all shared global variable bounds published since `cursor`, returning `(new_bounds, next_cursor)`.
    pub fn read_var_bounds(&self, cursor: usize) -> (Vec<(usize, bool, i64)>, usize) {
        let g = self.shared_bounds.lock().unwrap();
        if cursor >= g.len() {
            (Vec::new(), g.len())
        } else {
            (g[cursor..].to_vec(), g.len())
        }
    }

    /// Publish a globally valid learned binary clause `(lit0, lit1)` in DIMACS signed-literal convention.
    pub fn publish_binary_clause(&self, l0: i32, l1: i32) {
        let mut g = self.shared_clauses.lock().unwrap();
        if g.len() < 8_192 {
            g.push((l0, l1));
        }
    }

    /// Snapshot shared learned binary clauses published since `cursor`.
    pub fn read_binary_clauses(&self, cursor: usize) -> (Vec<(i32, i32)>, usize) {
        let g = self.shared_clauses.lock().unwrap();
        if cursor >= g.len() {
            (Vec::new(), g.len())
        } else {
            (g[cursor..].to_vec(), g.len())
        }
    }

    #[inline]
    pub fn best_ub(&self) -> f64 {
        f64::from_bits(self.best_ub_bits.load(Ordering::Acquire))
    }

    #[inline]
    pub fn best_lb(&self) -> f64 {
        f64::from_bits(self.best_lb_bits.load(Ordering::Acquire))
    }

    #[inline]
    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }

    #[inline]
    pub fn is_closed(&self) -> bool {
        let ub = self.best_ub();
        let lb = self.best_lb();
        ub.is_finite() && lb.is_finite() && lb >= ub - self.gap_tol * (1.0 + ub.abs())
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    /// Publish a verified feasible primal solution `(obj, x)` from any worker!
    /// Returns `true` if it strictly improved the global incumbent.
    pub fn publish_primal(&self, obj: f64, x: Vec<f64>) -> bool {
        if !obj.is_finite() {
            return false;
        }
        // Fast lock-free reject if clearly worse than current global UB!
        if obj >= self.best_ub() - 1e-12 {
            return false;
        }
        let mut guard = self.incumbent.lock().unwrap();
        let cur = guard.as_ref().map_or(f64::INFINITY, |g| g.0);
        if obj < cur - 1e-12 {
            *guard = Some((obj, x));
            self.best_ub_bits.store(obj.to_bits(), Ordering::Release);
            self.updates.fetch_add(1, Ordering::Relaxed);
            if self.is_closed() {
                self.stopped.store(true, Ordering::Release);
            }
            true
        } else {
            false
        }
    }

    /// Publish a mathematically certified dual lower bound `lb` from any exact relaxation worker!
    /// Lock-free atomic CAS loop guaranteeing monotonic non-decreasing global `best_lb`.
    pub fn publish_dual(&self, lb: f64) -> bool {
        if !lb.is_finite() {
            return false;
        }
        let mut cur_bits = self.best_lb_bits.load(Ordering::Acquire);
        loop {
            let cur = f64::from_bits(cur_bits);
            if lb <= cur + 1e-12 {
                return false;
            }
            match self.best_lb_bits.compare_exchange_weak(
                cur_bits,
                lb.to_bits(),
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    self.updates.fetch_add(1, Ordering::Relaxed);
                    if self.is_closed() {
                        self.stopped.store(true, Ordering::Release);
                    }
                    return true;
                }
                Err(actual) => cur_bits = actual,
            }
        }
    }

    /// Retrieve final snapshot `(best_ub, best_lb, incumbent_x, updates_count)`.
    pub fn snapshot(&self) -> (f64, f64, Option<Vec<f64>>, u64) {
        let guard = self.incumbent.lock().unwrap();
        (
            self.best_ub(),
            self.best_lb(),
            guard.as_ref().map(|g| g.1.clone()),
            self.updates.load(Ordering::Relaxed),
        )
    }
}
