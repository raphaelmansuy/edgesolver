//! Separate rank-one MIR cuts in the space of weight classes. Aggregating
//! integer quantities before scanning divisors keeps long rows cheap.
use super::{LinearProgram, LinearRow};

pub(super) fn separate(lp: &LinearProgram, x: &[f64], cuts: &mut Vec<LinearRow>) {
    const SCALE: f64 = 65536.;
    let mut budget = 16;
    for i in 0..lp.num_cons {
        let range = lp.row_ptr[i]..lp.row_ptr[i + 1];
        if !(24..=2048).contains(&range.len())
            || !(1.0..=1e8).contains(&lp.uc[i])
            || lp.lc[i].is_finite()
        {
            continue;
        }
        let mut weights = Vec::<i64>::new();
        let mut mass = Vec::<f64>::new();
        let mut classes = Vec::new();
        for k in range.clone() {
            let j = lp.col_idx[k];
            let a = lp.row_val[k];
            if !lp.is_int[j] || lp.lx[j] < 0. || !(0.0..=1e8).contains(&a) {
                break;
            }
            // Exact binary rescaling. Round down on nonnegative columns
            // and up on the RHS to obtain an integer relaxation.
            let w = (a * SCALE).floor() as i64;
            let pos = weights.iter().position(|&v| v == w).unwrap_or_else(|| {
                weights.push(w);
                mass.push(0.);
                weights.len() - 1
            });
            if weights.len() > 24 {
                break;
            }
            mass[pos] += x[j];
            classes.push(pos);
        }
        if classes.len() != range.len()
            || weights.len() < 2
            || !mass.iter().any(|v| (v - v.round()).abs() > 1e-6)
        {
            continue;
        }
        let b = (lp.uc[i] * SCALE).ceil() as i64;
        let mut best = 1e-7;
        let mut selected = None;
        for &w in &weights {
            for q in 1..=64 {
                let d = w / q;
                if d <= 1 || d > b {
                    break;
                }
                let r = b % d;
                if r == 0 {
                    continue;
                }
                // For Q = sum floor(a/d)x <= floor(b/d), excess
                // sum max(a%d-r,0)x <= (d-r)(floor(b/d)-Q).
                // Write T=floor(b/d)-Q. At most T contributing units
                // give the claim directly. Otherwise at least (T+1)r
                // is removed from a remainder sum bounded by dT+r.
                let coefficient = |a: i64| (a / d) * (d - r) + (a % d - r).max(0);
                let rhs = (b / d) * (d - r);
                let act = weights
                    .iter()
                    .zip(&mass)
                    .map(|(&a, &t)| coefficient(a) as f64 * t)
                    .sum::<f64>();
                let violation = act / rhs as f64 - 1.;
                if violation > best {
                    best = violation;
                    selected = Some((
                        weights
                            .iter()
                            .map(|&a| coefficient(a) as f64 / SCALE)
                            .collect::<Vec<_>>(),
                        rhs as f64 / SCALE,
                    ));
                }
            }
        }
        if let Some((coefficients, rhs)) = selected {
            let terms = range
                .zip(classes)
                .map(|(k, p)| (lp.col_idx[k], coefficients[p]))
                .filter(|&(_, v)| v > 0.)
                .collect();
            cuts.push((terms, f64::NEG_INFINITY, rhs));
        }
        budget -= 1;
        if budget == 0 {
            break;
        }
    }
}
