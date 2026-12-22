//! A complementary pair has disjoint support. Bound each variable on
//! its positive branch, where its mate is exactly zero. The union with
//! the zero branch gives an unconditional upper bound. This certificate
//! never changes the LP, its basis or the domains used by branching.
use super::{Instant, LinearProgram, trail::gate, work::Plan};

pub(super) fn bound(p: &LinearProgram, end: Option<Instant>) -> Option<f64> {
    if !p.is_int.contains(&false)
        || !p.is_int.contains(&true)
        || end.is_some_and(|d| Instant::now() >= d)
    {
        return None;
    }
    // Select a matching to avoid double counting any objective term.
    let mut mate = vec![usize::MAX; p.num_vars];
    let mut columns = vec![];
    for j in 0..p.num_vars {
        if p.is_int[j]
            && let Some((v, w)) = gate(p, j)
            && mate[v] == usize::MAX
            && mate[w] == usize::MAX
        {
            mate[v] = w;
            mate[w] = v;
            columns.extend([v, w]);
        }
    }
    if columns.is_empty() {
        return None;
    }
    let mut upper = p.ux.clone();
    let passes = propagate_upper(
        p,
        &mut upper,
        &columns,
        Some(&mate),
        Plan::new(p).gate_passes,
        end,
    );
    let mut z = p.c0;
    for (j, &h) in mate.iter().enumerate() {
        if h < j {
            continue;
        }
        let term = |k: usize| {
            let c = p.c[k];
            if c == 0. {
                0.
            } else {
                (c * if c > 0. { p.lx[k] } else { upper[k] }).next_down()
            }
        };
        let mut value = term(j);
        if h != usize::MAX {
            value = value.min(term(h));
        }
        z = (z + value).next_down();
    }
    if std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
        eprintln!(
            "mip dual pairs={} passes={passes} bound={z}",
            columns.len() / 2
        );
    }
    z.is_finite().then_some(z)
}

/// Bound columns on a restricted domain. A matched column has a
/// complementary mate known to be zero on its positive branch.
fn propagate_upper(
    p: &LinearProgram,
    upper: &mut [f64],
    columns: &[usize],
    mate: Option<&[usize]>,
    limit: usize,
    end: Option<Instant>,
) -> usize {
    let mut passes = 0;
    'passes: for _ in 0..limit {
        passes += 1;
        let mut changed = false;
        for (t, &j) in columns.iter().enumerate() {
            if t % 256 == 0 && end.is_some_and(|d| Instant::now() >= d) {
                break 'passes;
            }
            for k in p.col_ptr[j]..p.col_ptr[j + 1] {
                let i = p.row_idx[k];
                let row = p.row_ptr[i]..p.row_ptr[i + 1];
                if row.len() > 32 {
                    continue;
                }
                let a = p.col_val[k];
                let mut rhs = if a > 0. { p.uc[i] } else { -p.lc[i] };
                if a == 0. || !rhs.is_finite() {
                    continue;
                }
                // Residual of the oriented inequality, rounded up after
                // each fused operation. Other occurrences of j are zero
                // in the minimum for positive terms, otherwise use U.
                let mut skipped = false;
                for r in row {
                    let h = p.col_idx[r];
                    if mate.is_some_and(|m| h == m[j]) {
                        continue;
                    }
                    if !skipped && h == j && p.row_val[r] == a {
                        skipped = true;
                        continue;
                    }
                    let c = p.row_val[r] * a.signum();
                    let x = if c > 0. { p.lx[h] } else { upper[h] };
                    rhs = (-c).mul_add(x, rhs).next_up();
                }
                if skipped && rhs.is_finite() {
                    let u = (rhs / a.abs()).next_up().max(p.lx[j]);
                    if u < upper[j] {
                        upper[j] = u;
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            break;
        }
    }
    passes
}

/// A single priced variable often models a completion time or peak load.
/// Restrict to objective <= T. Outside this set the objective exceeds T,
/// so min(T, certified bound on the restricted set) is globally valid.
/// Only the scalar can escape. No conditional box or price is reused.
pub(super) fn sublevel(
    p: &LinearProgram,
    guide: f64,
    deadline: Option<Instant>,
    iters: &mut u64,
) -> Option<f64> {
    if !guide.is_finite()
        || p.row_val.len() > 200_000
        || p.num_vars < 128
        || p.lx.iter().any(|v| !v.is_finite())
    {
        return None;
    }
    let mut priced = p.c.iter().enumerate().filter(|&(_, c)| *c != 0.);
    let (j, &c) = priced.next()?;
    if c <= 0. || p.is_int[j] || priced.next().is_some() || p.ux[j].is_finite() {
        return None;
    }
    let base = c.mul_add(p.lx[j], p.c0);
    if guide <= base || !base.is_finite() {
        return None;
    }
    let now = Instant::now();
    let limit = std::time::Duration::from_millis(200);
    let end = now + deadline.map_or(limit, |d| (d.saturating_duration_since(now) / 6).min(limit));
    if now >= end {
        return None;
    }
    let columns: Vec<_> = (0..p.num_vars).rev().filter(|&h| !p.is_int[h]).collect();
    let mut upper = p.ux.clone();
    // The guide may be infeasible. It only seeds a search interval.
    // A failed trial supplies no upper bound on the optimum.
    let (mut low, mut high) = (base, guide);
    let mut best = f64::NEG_INFINITY;
    for _ in 0..4 {
        let cap = low.midpoint(high);
        if !cap.is_finite() || Instant::now() >= end {
            break;
        }
        upper.copy_from_slice(&p.ux);
        upper[j] = ((cap - p.c0).next_up() / c).next_up().max(p.lx[j]);
        propagate_upper(p, &mut upper, &columns, None, 128, Some(end));
        if Instant::now() >= end || upper.iter().any(|v| !v.is_finite()) {
            break;
        }
        let s = p.solve_rpdhg(None, Some(&upper), None, 1e-6, 320, Some(end));
        *iters += s.iterations as u64;
        let z = p.safe_dual_bound(&s.y, &p.lx, &upper);
        if std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
            eprintln!("mip sublevel guide={guide} cap={cap} conditional={z}");
        }
        if z.is_finite() {
            best = best.max(z.min(cap));
        }
        if z >= cap {
            low = cap;
        } else {
            high = cap;
            low = low.max(best);
        }
    }
    best.is_finite().then_some(best)
}
