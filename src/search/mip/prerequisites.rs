//! Pack profitable binary choices together with their transitive prerequisites.
//! Only a full original-space check can admit the resulting point.
use super::{Instant, LinearProgram, work::Plan};

pub(super) fn construct(p: &LinearProgram, end: Option<Instant>) -> Option<Vec<f64>> {
    if p.is_int.contains(&false)
        || !p.c.iter().any(|&c| c < 0.)
        || p.lx.iter().any(|&l| l != 0.)
        || p.ux.iter().any(|&u| u != 1.)
        || end.is_some_and(|d| Instant::now() >= d)
    {
        return None;
    }
    let mut requires = vec![None; p.num_cons];
    let mut room = Vec::with_capacity(p.num_cons);
    for (i, link) in requires.iter_mut().enumerate() {
        let (start, stop) = (p.row_ptr[i], p.row_ptr[i + 1]);
        let sign = if p.uc[i].is_finite() { 1. } else { -1. };
        let rhs = if sign > 0. { p.uc[i] } else { -p.lc[i] };
        if rhs < 0. || p.lc[i] > 0. || p.uc[i] < 0. {
            return None;
        }
        let terms = &p.row_val[start..stop];
        if terms.iter().any(|&v| sign * v < 0.) {
            // a*x - b*y <= 0 forces y when x is one. A stronger
            // coefficient on x would also forbid x, skip that case.
            if rhs != 0. || terms.len() != 2 {
                return None;
            }
            let neg = usize::from(terms[0] * sign >= 0.);
            let a = terms[1 - neg] * sign;
            if a <= 0. || a > -terms[neg] * sign {
                return None;
            }
            *link = Some(p.col_idx[start + neg]);
        }
        room.push(rhs);
    }
    if requires.iter().all(Option::is_none) {
        return None;
    }
    let mut order: Vec<_> = (0..p.num_vars).filter(|&j| p.c[j] < 0.).collect();
    order.sort_by(|&a, &b| p.c[a].total_cmp(&p.c[b]));
    let mut x = vec![0.; p.num_vars];
    let mut bundle = Vec::new();
    let mut undo = Vec::new();
    let limit = Plan::new(p).closure_edges;
    let mut visits = 0;
    for (t, j) in order.into_iter().enumerate() {
        if visits >= limit || (t % 256 == 0 && end.is_some_and(|d| Instant::now() >= d)) {
            break;
        }
        if x[j] != 0. {
            continue;
        }
        undo.clear();
        bundle.clear();
        x[j] = 1.;
        bundle.push(j);
        let mut gain = 0.;
        let mut cursor = 0;
        'expand: while cursor < bundle.len() {
            let col = bundle[cursor];
            cursor += 1;
            gain -= p.c[col];
            for k in p.col_ptr[col]..p.col_ptr[col + 1] {
                if visits == limit {
                    gain = 0.;
                    break 'expand;
                }
                visits += 1;
                let i = p.row_idx[k];
                if let Some(other) = requires[i] {
                    if x[other] == 0. {
                        x[other] = 1.;
                        bundle.push(other);
                    }
                } else {
                    let a = p.col_val[k].abs();
                    if room[i] < a {
                        gain = 0.;
                        break 'expand;
                    }
                    undo.push((i, room[i]));
                    room[i] -= a;
                }
            }
        }
        if gain <= 0. {
            for &(i, old) in undo.iter().rev() {
                room[i] = old;
            }
            for &k in &bundle {
                x[k] = 0.;
            }
        }
    }
    if std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
        eprintln!(
            "mip primal closure edges={visits}/{limit} candidate={:?}",
            super::eval_primal(p, &x)
        );
    }
    Some(x)
}
