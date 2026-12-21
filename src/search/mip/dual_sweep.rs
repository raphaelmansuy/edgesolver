//! Coordinate ascent on the box Lagrangian. Holding all other prices
//! fixed makes the dual piecewise linear and concave. Slopes decrease at
//! each reduced-cost sign change. Only outward-rounded re-pricing yields
//! a usable lower bound. Never pair a polished bound with the old prices
//! for reduced-cost fixing.
use super::{Instant, LinearProgram};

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
    for sweep in 0..5 {
        for t in 0..lp.num_cons {
            if t % 256 == 0 && end.is_some_and(|d| Instant::now() >= d) {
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
            events.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut price = y[i];
            for &(v, drop) in &events {
                slope -= drop;
                if slope <= 0. {
                    price = v;
                    break;
                }
            }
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
    }
    best
}
