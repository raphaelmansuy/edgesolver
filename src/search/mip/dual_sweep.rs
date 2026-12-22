//! Coordinate ascent on the box Lagrangian. Holding all other prices
//! fixed makes the dual piecewise linear and concave. Slopes decrease at
//! each reduced-cost sign change. Only outward-rounded re-pricing yields
//! a usable lower bound. Never pair a polished bound with the old prices
//! for reduced-cost fixing.
use super::{Instant, LinearProgram};

// Only the weighted order statistic matters. Avoid sorting the
// thousands of breakpoints on wide rows. Proposals are re-certified.
fn breakpoint(mut events: &mut [(f64, f64)], mut slope: f64) -> Option<f64> {
    while events.len() > 64 {
        let mid = events.len() / 2;
        let (left, pivot, right) = events.select_nth_unstable_by(mid, |a, b| a.0.total_cmp(&b.0));
        let loss = left.iter().map(|e| e.1).sum::<f64>();
        if slope <= loss {
            events = left;
        } else if slope <= loss + pivot.1 {
            return Some(pivot.0);
        } else {
            slope -= loss + pivot.1;
            events = right;
        }
    }
    events.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    events.iter().find_map(|&(v, drop)| {
        slope -= drop;
        (slope <= 0.).then_some(v)
    })
}

pub(super) fn bound(
    lp: &LinearProgram,
    lo: &[f64],
    hi: &[f64],
    prices: &[f64],
    end: Option<Instant>,
) -> f64 {
    if prices.len() != lp.num_cons
        || lo.iter().chain(hi).any(|v| !v.is_finite())
        || prices.iter().any(|v| !v.is_finite())
    {
        return f64::NEG_INFINITY;
    }
    let mut y = prices.to_vec();
    let mut reduced = lp.c.clone();
    for (i, &v) in y.iter().enumerate() {
        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
            reduced[lp.col_idx[k]] -= v * lp.row_val[k];
        }
    }
    let mut events = vec![];
    let mut best = f64::NEG_INFINITY;
    for sweep in 0..super::work::Plan::new(lp).sweeps {
        for t in 0..lp.num_cons {
            if (t % 256 == 0 || lp.num_vars >= 16 * lp.num_cons)
                && end.is_some_and(|d| Instant::now() >= d)
            {
                return best;
            }
            let i = if sweep % 2 == 0 {
                t
            } else {
                lp.num_cons - 1 - t
            };
            events.clear();
            let l = lp.lc[i];
            let u = lp.uc[i];
            let mut slope = if u.is_finite() { u } else { l };
            if !slope.is_finite() {
                continue;
            }
            if u.is_finite() && l.is_finite() && l < u {
                events.push((0., u - l))
            }
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                let j = lp.col_idx[k];
                let a = lp.row_val[k];
                slope -= a * if a > 0. { lo[j] } else { hi[j] };
                events.push((y[i] + reduced[j] / a, a.abs() * (hi[j] - lo[j])));
            }
            let Some(mut price) = breakpoint(&mut events, slope) else {
                continue;
            };
            if !l.is_finite() {
                price = price.min(0.)
            }
            if !u.is_finite() {
                price = price.max(0.)
            }
            if !price.is_finite() || price == y[i] {
                continue;
            }
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                reduced[lp.col_idx[k]] -= (price - y[i]) * lp.row_val[k];
            }
            y[i] = price;
        }
        let value = lp.safe_dual_bound_raw(&y, lo, hi);
        if !value.is_finite() || value <= best {
            break;
        }
        best = value;
        if std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
            eprintln!("mip dual sweep={} bound={best}", sweep + 1);
        }
    }
    best
}

/// On nonnegative-cost models with open upper bounds a single negative
/// reduced cost can invalidate every positive scaling of an LP multiplier.
/// Construct prices from the opposite direction. Each column can spend its
/// cost plus the credit of its negative terms on its positive terms.
/// A single positive term gives the usual shortest-path relaxation.
/// With several, proportional sharing is heuristic. Only full outward
/// repricing may publish a bound, including on cycles or early termination.
pub(super) fn cone_bound(lp: &LinearProgram, end: Option<Instant>) -> Option<f64> {
    if !lp.ux.contains(&f64::INFINITY)
        || lp.lx.iter().any(|v| !v.is_finite())
        || lp.c.iter().any(|&v| v < 0.)
    {
        return None;
    }
    let start = Instant::now();
    let stop = start
        + end.map_or(std::time::Duration::from_millis(20), |d| {
            (d.saturating_duration_since(start) / 32).min(std::time::Duration::from_millis(20))
        });
    let cap = lp.c.iter().copied().fold(1., f64::max);
    let mut best = f64::NEG_INFINITY;
    // Try both orientations of balance equations. Anchor rows that
    // would charge a negative contribution at zero.
    for sign in [-1., 1.] {
        let mut y: Vec<_> = lp
            .lc
            .iter()
            .zip(&lp.uc)
            .map(|(&l, &u)| {
                if l == u {
                    if sign * l >= 0. { sign * cap } else { 0. }
                } else if l >= 0. {
                    cap
                } else if u <= 0. {
                    -cap
                } else {
                    0.
                }
            })
            .collect();
        for _ in 0..24 {
            let mut changed = false;
            for j in 0..lp.num_vars {
                if j % 512 == 0 && Instant::now() >= stop {
                    return best.is_finite().then_some(best);
                }
                let column = lp.col_ptr[j]..lp.col_ptr[j + 1];
                let mut credit = lp.c[j];
                let mut debit = 0.;
                for k in column.clone() {
                    let term = lp.col_val[k] * y[lp.row_idx[k]];
                    credit -= term.min(0.);
                    debit += term.max(0.);
                }
                if debit > credit * (1. - 1e-10) {
                    let scale = (1. - 1e-9) * credit / debit;
                    for k in column {
                        let v = &mut y[lp.row_idx[k]];
                        if *v * lp.col_val[k] > 0. {
                            *v *= scale;
                            changed = true;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        best = best.max(lp.safe_dual_bound_raw(&y, &lp.lx, &lp.ux));
        if lp.lc.iter().zip(&lp.uc).all(|(l, u)| l != u) {
            break;
        }
    }
    best.is_finite().then_some(best)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn weighted_selection_agrees_with_sorted_slope_changes() {
        for n in [0, 1, 63, 64, 65, 127, 128, 3201] {
            let mut events: Vec<_> = (0..n)
                .map(|j| (((j * 7919) % 23) as f64 - 10., ((j * 13) % 7) as f64))
                .collect();
            let mut sorted = events.clone();
            sorted.sort_by(|a, b| a.0.total_cmp(&b.0));
            let total: f64 = events.iter().map(|x| x.1).sum();
            for target in [0., 0.25, total * 0.5, total - 1., total, total + 1.] {
                let mut slope = target;
                let expected = sorted.iter().find_map(|&(v, d)| {
                    slope -= d;
                    (slope <= 0.).then_some(v)
                });
                assert_eq!(breakpoint(&mut events, target), expected);
            }
        }
    }
}
