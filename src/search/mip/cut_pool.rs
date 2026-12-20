//! Price cuts in an independent finite-box LP. Only a safe lower bound
//! crosses back into the search. Branch priorities and bases stay local.
use super::{
    LinearProgram, LinearRow, LpStatus, MipResult, Status, filter_cuts, solve_dual_simplex,
};
use std::time::Instant;

pub(super) fn optimize(
    (rounds, batch): (usize, usize),
    mut active: LinearProgram,
    result: &mut MipResult,
    end: Option<Instant>,
    separate: impl Fn(&[f64]) -> Vec<LinearRow>,
) {
    if !matches!(result.status, Status::Unknown | Status::Feasible) {
        return;
    }
    let mut warm = None;
    let mut x = vec![0.; active.num_vars];
    for round in 0..rounds {
        if end.is_some_and(|d| Instant::now() >= d) || active.num_cons >= 650 {
            break;
        }
        let cuts = if active.num_cons > 0 && round == 0 {
            vec![]
        } else {
            let rows = filter_cuts(separate(&x), &x, batch.min(650 - active.num_cons));
            if rows.is_empty() {
                break;
            }
            rows
        };
        let old = active.num_cons;
        if !cuts.is_empty() {
            active = active.with_extra_rows(&cuts);
        }
        let basis = warm
            .take()
            .map(|b: super::BasisState| b.with_basic_slacks(active.num_vars, old..active.num_cons));
        let Some(sr) = solve_dual_simplex(&active, None, None, basis.as_ref(), 3000, false, end)
        else {
            break;
        };
        result.lp_iters += sr.sol.iterations as u64;
        if sr.sol.status != LpStatus::Optimal {
            break;
        }
        result.retain_bound(sr.sol.safe_dual_bound);
        if std::env::var("EDGESOLVER_TRACE_MIP").is_ok_and(|v| v == "1") {
            eprintln!(
                "cut pool m={} lb={} pivots={}",
                active.num_cons, sr.sol.safe_dual_bound, sr.sol.iterations
            );
        }
        x = sr.sol.x;
        warm = sr.basis;
    }
}
