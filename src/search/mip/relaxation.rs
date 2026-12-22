//! One dispatch, one fixed LP and box. A basis and a certificate have
//! different lifetimes. Keep the strongest scalar across method switches.
//! Never use it for fixing with another y (see reduced_cost_fix).
use super::lp::{LpSolution, LpStatus};

#[derive(Default)]
pub(super) struct History {
    lower: Option<f64>,
    spent: usize,
}

impl History {
    pub(super) fn after(sol: &LpSolution) -> Self {
        Self {
            lower: sol
                .safe_dual_bound
                .is_finite()
                .then_some(sol.safe_dual_bound),
            spent: sol.iterations,
        }
    }

    pub(super) fn finished(&mut self, sol: &mut LpSolution) -> bool {
        self.apply(sol);
        if matches!(sol.status, LpStatus::Optimal | LpStatus::Infeasible) {
            return true;
        }
        *self = Self::after(sol);
        false
    }

    pub(super) fn fallback(self, mut sol: LpSolution) -> LpSolution {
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
            ..weak
        });
        assert_eq!((out.safe_dual_bound, out.iterations), (-3., 18));
        assert_eq!(out.status, LpStatus::IterationLimit);
        assert_eq!(out.y, [7.]);
        assert_eq!(out.x, [0.]);
        let vertex = History::after(&s).fallback(LpSolution {
            status: LpStatus::Optimal,
            safe_dual_bound: -1.,
            ..s
        });
        assert_eq!(vertex.safe_dual_bound, -1.);
    }
}
