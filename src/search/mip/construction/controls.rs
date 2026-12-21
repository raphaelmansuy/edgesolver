//! Sample a small set of continuous controls that occur exclusively
//! in guarded inequalities. Once a control is fixed, propagate the
//! indicators and propose minimal positive/negative split variables.
//! All fixings here are local to a candidate, never to the search tree.
use super::super::{eval_primal, fbbt};
use super::{Instant, LinearProgram, Rng, row};

pub(super) fn build(lp: &LinearProgram, rng: &mut Rng, end: Instant) -> Option<Vec<f64>> {
    let mut controls = vec![];
    for j in 0..lp.num_vars {
        let rs = &lp.row_idx[lp.col_ptr[j]..lp.col_ptr[j + 1]];
        if !lp.is_int[j]
            && lp.c[j] == 0.
            && lp.lx[j] == 0.
            && lp.ux[j] == 1.
            && rs.len() >= 24
            && rs.iter().all(|&i| {
                lp.lc[i] != lp.uc[i]
                    && (lp.row_ptr[i + 1] == lp.row_ptr[i] + 1
                        || row(lp, i).any(|(k, _)| lp.is_int[k]))
            })
        {
            controls.push(j);
            if controls.len() > 12 {
                return None;
            }
        }
    }
    if controls.is_empty() {
        return None;
    }
    let mut split = vec![];
    for i in 0..lp.num_cons {
        let k = lp.row_ptr[i];
        if lp.lc[i] == lp.uc[i]
            && lp.row_ptr[i + 1] - k == 3
            && lp.row_val[k..k + 3] == [1., 1., -1.]
        {
            let a = lp.col_idx[k];
            let b = lp.col_idx[k + 1];
            let c = lp.col_idx[k + 2];
            if [a, b, c].iter().all(|&j| lp.is_int[j] && lp.lx[j] == 0.) && lp.ux[a] > 1. {
                split.push((a, b, c, lp.lc[i]));
            }
        }
    }
    let mut rewards: Vec<_> = (0..lp.num_vars)
        .filter(|&j| lp.is_int[j] && lp.c[j] < 0. && lp.ux[j] == 1.)
        .collect();
    rewards.sort_by(|&a, &b| lp.c[a].total_cmp(&lp.c[b]));
    let mut benefit = vec![];
    for i in 0..lp.num_cons {
        if lp.lc[i] == 0. && lp.uc[i] == 0. && row(lp, i).any(|(j, v)| lp.c[j] < 0. && v == 1.) {
            benefit.extend(
                row(lp, i)
                    .filter_map(|(j, v)| (lp.is_int[j] && lp.ux[j] == 1. && v < 0.).then_some(j)),
            );
        }
    }
    let mut best = None;
    let mut cost = f64::INFINITY;
    let mut center = vec![0.5; controls.len()];
    let mut previous = (lp.lx.clone(), lp.ux.clone());
    for round in 0..512 {
        if Instant::now() >= end {
            break;
        }
        let mut l = lp.lx.clone();
        let mut u = lp.ux.clone();
        for (k, &j) in controls.iter().enumerate() {
            let v = match round {
                0..=8 => ((round + 1) as f64 * std::f64::consts::SQRT_2).fract(),
                _ if round % 4 == 0 => rng.unit(),
                _ if rng.index(controls.len()) == 0 => {
                    (center[k] + (rng.unit() - 0.5) * 0.5).clamp(0., 1.)
                }
                _ => center[k],
            };
            l[j] = v;
            u[j] = v;
        }
        let mut ok = true;
        for _ in 0..2 * controls.len() + 3 {
            previous.0.copy_from_slice(&l);
            previous.1.copy_from_slice(&u);
            if !fbbt(lp, &mut l, &mut u) {
                ok = false;
                break;
            }

            for &(a, b, c, rhs) in &split {
                if l[a] == u[a] && (l[b] != u[b] || l[c] != u[c]) {
                    let d = l[a] - rhs;
                    l[b] = (-d).max(0.);
                    u[b] = l[b];
                    l[c] = d.max(0.);
                    u[c] = l[c];
                }
            }
            if l == previous.0 && u == previous.1 {
                break;
            }
        }
        if !ok {
            continue;
        }
        for trial in 0..=1 {
            if trial == 1 {
                if let Some(&j) = rewards.iter().find(|&&j| l[j] < 1. && u[j] >= 1.) {
                    l[j] = 1.;
                    if !fbbt(lp, &mut l, &mut u) {
                        break;
                    }
                } else if !benefit.is_empty() {
                    for &j in &benefit {
                        l[j] = u[j]
                    }
                    if !fbbt(lp, &mut l, &mut u) {
                        break;
                    }
                } else {
                    break;
                }
            }
            let (err, z) = eval_primal(lp, &l);
            if err <= 1e-7 && z < cost {
                cost = z;
                for (v, &j) in center.iter_mut().zip(&controls) {
                    *v = l[j]
                }
                best = Some(l.clone());
            }
        }
    }
    best
}

#[test]
fn control_trials_leave_global_bounds_intact() {
    let guards = (0..24)
        .map(|i| format!("g{i}: u + x <= 1\n"))
        .collect::<String>();
    let lp = crate::lp_fmt::parse(&format!(
        "Minimize\n - x\nSubject To\n{guards}Bounds\n 0 <= u <= 1\nBinary\n x\nEnd\n"
    ))
    .unwrap()
    .lp;
    let point = build(
        &lp,
        &mut Rng(7),
        Instant::now() + std::time::Duration::from_secs(2),
    )
    .unwrap();
    assert_eq!(eval_primal(&lp, &point), (0., 0.));
    assert_eq!(lp.lx, [0., 0.]);
    assert_eq!(lp.ux, [1., 1.]);
}
