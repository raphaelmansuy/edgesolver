//! One dispatch, one fixed LP and box. A basis and a certificate have
//! different lifetimes. Keep the strongest scalar across method switches.
//! Never use it for fixing with another y (see reduced_cost_fix).
use super::lp::{LpSolution, LpStatus};

#[derive(Default)]
pub(in crate::search) struct History {
    lower: Option<f64>,
    spent: usize,
}

impl History {
    pub(in crate::search) fn after(sol: &LpSolution) -> Self {
        let mut history = Self::default();
        history.include(sol);
        history
    }

    /// Keep the chosen point, preserve both certificates and charge both attempts.
    pub(in crate::search) fn merge(active: &mut LpSolution, mut attempt: LpSolution, accept: bool) {
        if accept {
            std::mem::swap(active, &mut attempt);
        }
        Self::after(&attempt).apply(active);
    }

    /// Record work from an optional attempt without replacing the active
    /// iterate. The caller must supply an unaccumulated solution.
    pub(in crate::search) fn include(&mut self, sol: &LpSolution) {
        let v = sol.safe_dual_bound;
        if v.is_finite() {
            self.lower = Some(self.lower.map_or(v, |old| old.max(v)));
        }
        self.spent += sol.iterations;
    }

    pub(super) fn finished(&mut self, sol: &mut LpSolution) -> bool {
        self.apply(sol);
        if matches!(sol.status, LpStatus::Optimal | LpStatus::Infeasible) {
            return true;
        }
        *self = Self::after(sol);
        false
    }

    pub(in crate::search) fn fallback(self, mut sol: LpSolution) -> LpSolution {
        self.apply(&mut sol);
        sol
    }

    fn apply(&self, sol: &mut LpSolution) {
        if let Some(v) = self.lower {
            sol.safe_dual_bound = sol.safe_dual_bound.max(v);
        }
        sol.iterations += self.spent;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interrupted_methods_contribute_only_bound_and_work() {
        let mut s = LpSolution {
            status: LpStatus::TimeLimit,
            x: vec![1.],
            y: vec![2.],
            primal_obj: 1.,
            dual_obj: 999.,
            safe_dual_bound: -3.,
            primal_res: 0.,
            dual_res: 1.,
            iterations: 3,
        };
        let mut h = History::default();
        assert!(!h.finished(&mut s));
        let mut weak = LpSolution {
            iterations: 10,
            y: vec![7.],
            x: vec![0.],
            safe_dual_bound: -9.,
            status: LpStatus::IterationLimit,
            ..s.clone()
        };
        assert!(!h.finished(&mut weak));
        let out = h.fallback(LpSolution {
            iterations: 5,
            safe_dual_bound: -4.,
            ..weak.clone()
        });
        assert_eq!((out.safe_dual_bound, out.iterations), (-3., 18));
        assert_eq!(out.status, LpStatus::IterationLimit);
        assert_eq!(out.y, [7.]);
        let mut optional = History::default();
        optional.include(&out);
        let mut rejected = out.clone();
        rejected.safe_dual_bound = f64::INFINITY;
        optional.include(&rejected);
        let mut retained = optional.fallback(weak);
        assert_eq!((retained.safe_dual_bound, retained.iterations), (-3., 49));
        History::merge(&mut retained, s.clone(), false);
        assert_eq!((retained.y[0], retained.iterations), (7., 52));
        History::merge(&mut retained, s.clone(), true);
        assert_eq!((retained.y[0], retained.iterations), (2., 55));
        assert_eq!(out.x, [0.]);
        let vertex = History::after(&s).fallback(LpSolution {
            status: LpStatus::Optimal,
            safe_dual_bound: -1.,
            ..s
        });
        assert_eq!(vertex.safe_dual_bound, -1.);
    }
}
