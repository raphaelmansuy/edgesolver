//! Price cuts in an independent finite-box LP. Only a safe lower bound
//! crosses back into the search. Branch priorities and bases stay local.
use super::{
    LinearProgram, LinearRow, LpStatus, MipResult, Status, filter_cuts, solve_dual_simplex,
};
use crate::time::Instant;

pub(super) fn optimize(
    (rounds, batch): (usize, usize),
    active: LinearProgram,
    result: &mut MipResult,
    end: Option<Instant>,
    separate: impl Fn(&[f64]) -> Vec<LinearRow>,
) -> Vec<f64> {
    run((rounds, batch), active, result, end, separate, false)
}

pub(super) fn optimize_compact(
    budget: (usize, usize),
    active: LinearProgram,
    result: &mut MipResult,
    end: Option<Instant>,
    separate: impl Fn(&[f64]) -> Vec<LinearRow>,
) {
    run(budget, active, result, end, separate, true);
}

fn run(
    (rounds, batch): (usize, usize),
    mut active: LinearProgram,
    result: &mut MipResult,
    end: Option<Instant>,
    separate: impl Fn(&[f64]) -> Vec<LinearRow>,
    compact: bool,
) -> Vec<f64> {
    let mut prices = vec![];
    let base = compact.then(|| active.clone());
    if !matches!(result.status, Status::Unknown | Status::Feasible) {
        return prices;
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
        if round == 0 {
            prices = sr.sol.y;
        }
        x = sr.sol.x;
        warm = sr.basis;
        if active.num_cons > 310
            && round + 1 < rounds
            && let (Some(base), Some(basis)) = (&base, &mut warm)
        {
            let retained = basis.drop_basic_slacks(active.num_vars, base.num_cons);
            let rows: Vec<_> = retained
                .into_iter()
                .map(|i| {
                    let terms = (active.row_ptr[i]..active.row_ptr[i + 1])
                        .map(|k| (active.col_idx[k], active.row_val[k]))
                        .collect();
                    (terms, active.lc[i], active.uc[i])
                })
                .collect();
            active = base.with_extra_rows(&rows);
        }
    }
    prices
}
