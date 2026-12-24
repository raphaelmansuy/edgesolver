//! Exact presolve of equality models with a small binary nullspace.
//! Modulo two removes even multiples of integer slacks. Enumerate the
//! surviving binary choices, reconstruct singleton slacks over the integers,
//! then check every original row. The modular equations alone are necessary,
//! never sufficient, for primal feasibility.
use super::{LinearProgram, MipResult, checked_optimum, eval_primal};
use crate::time::Instant;

pub(super) fn solve(
    lp: &LinearProgram,
    deadline: Option<Instant>,
    max_nodes: u64,
) -> Option<MipResult> {
    if lp.num_vars > 512 || lp.num_cons > 512 || lp.is_int.contains(&false) || lp.lc != lp.uc {
        return None;
    }
    let small = |a: f64| a.abs() <= 1e6 && a.fract() == 0.;
    if !small(lp.c0)
        || !lp
            .c
            .iter()
            .chain(&lp.row_val)
            .chain(&lp.lc)
            .all(|&a| small(a))
    {
        return None;
    }
    let mut bits = Vec::new();
    let mut index = vec![None; lp.num_vars];
    let mut slack = vec![None; lp.num_cons];
    for (j, slot) in index.iter_mut().enumerate() {
        if lp.lx[j] == 0. && lp.ux[j] == 1. {
            *slot = Some(bits.len());
            bits.push(j);
        } else {
            let k = lp.col_ptr[j];
            if lp.col_ptr[j + 1] != k + 1
                || lp.col_val[k] % 2. != 0.
                || lp.col_val[k] == 0.
                || lp.c[j] != 0.
                || slack[lp.row_idx[k]].replace((j, lp.col_val[k])).is_some()
            {
                return None;
            }
        }
    }
    if bits.is_empty() || bits.len() > 128 || slack.iter().all(Option::is_none) {
        return None;
    }
    let mut pivot = vec![None; bits.len()];
    for i in 0..lp.num_cons {
        let mut mask = 0u128;
        let mut rhs = (lp.lc[i] as i64 & 1) != 0;
        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
            if lp.row_val[k] % 2. != 0. {
                mask |= 1u128 << index[lp.col_idx[k]]?;
            }
        }
        while mask != 0 {
            let col = mask.trailing_zeros() as usize;
            if let Some((p, b)) = pivot[col] {
                mask ^= p;
                rhs ^= b;
            } else {
                pivot[col] = Some((mask, rhs));
                break;
            }
        }
        if mask == 0 && rhs {
            return None;
        }
    }
    let free: Vec<_> = (0..bits.len()).filter(|&j| pivot[j].is_none()).collect();
    if free.len() > 16 || 1u64 << free.len() > max_nodes {
        return None;
    }
    let mut x = vec![0.; lp.num_vars];
    let mut best = None;
    let mut upper = f64::INFINITY;
    for code in 0..1u64 << free.len() {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            return None;
        }
        let mut value = 0u128;
        for (k, &j) in free.iter().enumerate() {
            value |= u128::from((code >> k) & 1) << j;
        }
        for (j, &row) in pivot.iter().enumerate().rev() {
            if let Some((mask, rhs)) = row
                && ((value & mask).count_ones() & 1 != 0) != rhs
            {
                value |= 1u128 << j;
            }
        }
        for (k, &j) in bits.iter().enumerate() {
            x[j] = ((value >> k) & 1) as f64;
        }
        for (i, &term) in slack.iter().enumerate() {
            if let Some((j, a)) = term {
                x[j] = 0.;
                let sum = (lp.row_ptr[i]..lp.row_ptr[i + 1])
                    .map(|k| lp.row_val[k] * x[lp.col_idx[k]])
                    .sum::<f64>();
                x[j] = ((lp.lc[i] - sum) / a).round();
            }
        }
        let (violation, z) = eval_primal(lp, &x);
        if violation == 0. && z < upper {
            upper = z;
            best = Some(x.clone());
        }
    }
    let mut result = checked_optimum(lp, best?, upper)?;
    result.nodes = 1 << free.len();
    Some(result)
}
