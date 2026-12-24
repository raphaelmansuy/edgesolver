//! Derivative-Free Black-Box & Simulation Optimization: CMA-ES (Hansen 2016).
//!
//! Full Covariance Matrix Adaptation Evolution Strategy (rank-1 + rank-mu update,
//! Cumulative Step-Size Adaptation CSA, exact cyclic Jacobi eigendecomposition) for
//! arbitrary Rust closures / external simulators / ML models, and automatically used
//! on non-differentiable continuous HXM models (`floor`, `ceil`, `round`, `Step`, etc.).
use super::*;
use crate::model::Op;

#[derive(Clone, Debug)]
pub struct BlackBoxSolution {
    pub x: Vec<f64>,
    pub objective: f64,
    pub evals: usize,
}

/// Box-Muller standard normal N(0, 1) pair from Kortral's SplitMix64 RNG.
#[inline]
fn next_normal(rng: &mut Rng) -> (f64, f64) {
    let u1 = rng.unit().max(1e-15);
    let u2 = rng.unit();
    let r = (-2.0 * u1.ln()).sqrt();
    let theta = std::f64::consts::TAU * u2;
    (r * theta.cos(), r * theta.sin())
}

/// Exact cyclic Jacobi eigendecomposition of an `n x n` symmetric matrix `c_mat` (row-major).
/// Returns `(eigenvalues_sqrt, B_cols_row_major)` where `C = B * diag(d^2) * B^T`.
fn jacobi_eigen(c_mat: &[f64], n: usize) -> (Vec<f64>, Vec<f64>) {
    let mut a = c_mat.to_vec();
    let mut v = vec![0.0f64; n * n];
    for i in 0..n {
        v[i * n + i] = 1.0;
    }
    for _sweep in 0..40 {
        let mut max_off = 0.0f64;
        for p in 0..n {
            for q in p + 1..n {
                let apq = a[p * n + q];
                if apq.abs() > max_off {
                    max_off = apq.abs();
                }
                if apq.abs() < 1e-13 {
                    continue;
                }
                let app = a[p * n + p];
                let aqq = a[q * n + q];
                let tau = (aqq - app) / (2.0 * apq);
                let t = if tau >= 0.0 {
                    1.0 / (tau + (1.0 + tau * tau).sqrt())
                } else {
                    -1.0 / (-tau + (1.0 + tau * tau).sqrt())
                };
                let c = 1.0 / (1.0 + t * t).sqrt();
                let s = t * c;
                a[p * n + p] = app - t * apq;
                a[q * n + q] = aqq + t * apq;
                a[p * n + q] = 0.0;
                a[q * n + p] = 0.0;
                for r in 0..n {
                    if r != p && r != q {
                        let arp = a[r * n + p];
                        let arq = a[r * n + q];
                        let nrp = c * arp - s * arq;
                        let nrq = s * arp + c * arq;
                        a[r * n + p] = nrp;
                        a[p * n + r] = nrp;
                        a[r * n + q] = nrq;
                        a[q * n + r] = nrq;
                    }
                    let vrp = v[r * n + p];
                    let vrq = v[r * n + q];
                    v[r * n + p] = c * vrp - s * vrq;
                    v[r * n + q] = s * vrp + c * vrq;
                }
            }
        }
        if max_off < 1e-12 {
            break;
        }
    }
    let d: Vec<f64> = (0..n).map(|i| a[i * n + i].max(1e-24).sqrt()).collect();
    (d, v)
}

/// Minimize an arbitrary black-box function `f(x)` over box `[lo, hi]` using full CMA-ES
/// (Hansen 2016) in normalized `[0, 1]^n` coordinates.
pub fn minimize_blackbox<F: Fn(&[f64]) -> f64>(
    f: F,
    lo: &[f64],
    hi: &[f64],
    seed: u64,
    max_evals: usize,
) -> BlackBoxSolution {
    let n = lo.len();
    assert_eq!(n, hi.len());
    if n == 0 || max_evals == 0 {
        return BlackBoxSolution {
            x: vec![],
            objective: f64::INFINITY,
            evals: 0,
        };
    }

    let nf = n as f64;
    let base_lambda = (4.0 + (3.0 * nf.ln()).floor()).max(6.0) as usize;
    let full_cov = n <= 48;
    let mut rng = Rng(seed ^ 0x9e3779b97f4a7c15);

    let mut best_x = (0..n).map(|j| 0.5 * (lo[j] + hi[j])).collect::<Vec<_>>();
    let mut best_f = f(&best_x);
    let mut evals = 1usize;

    // IPOP-CMA-ES (Auger & Hansen 2005): double population size lambda on each restart
    // to escape heavily multimodal landscapes (e.g. Rastrigin).
    let mut lambda = base_lambda;
    let mut restart = 0usize;

    while evals < max_evals {
        let mu = (lambda / 2).max(2);
        let raw_w: Vec<f64> = (0..mu)
            .map(|i| ((mu as f64 + 0.5).ln() - ((i + 1) as f64).ln()).max(0.0))
            .collect();
        let sum_w: f64 = raw_w.iter().sum();
        let weights: Vec<f64> = raw_w.iter().map(|&w| w / sum_w).collect();
        let mu_eff = 1.0 / weights.iter().map(|&w| w * w).sum::<f64>();

        let cc = (4.0 + mu_eff / nf) / (nf + 4.0 + 2.0 * mu_eff / nf);
        let cs = (mu_eff + 2.0) / (nf + mu_eff + 5.0);
        let c1 = 2.0 / ((nf + 1.3).powi(2) + mu_eff);
        let cmu =
            (1.0 - c1).min(2.0 * (mu_eff - 2.0 + 1.0 / mu_eff) / ((nf + 2.0).powi(2) + mu_eff));
        let damps = 1.0 + 2.0 * (((mu_eff - 1.0) / (nf + 1.0)).sqrt() - 1.0).max(0.0) + cs;
        let chi_n = nf.sqrt() * (1.0 - 1.0 / (4.0 * nf) + 1.0 / (21.0 * nf * nf));

        let mut mean: Vec<f64> = if restart == 0 {
            vec![0.5f64; n]
        } else {
            (0..n).map(|_| 0.1 + 0.8 * rng.unit()).collect()
        };
        let mut sigma = 0.28f64;
        let mut pc = vec![0.0f64; n];
        let mut ps = vec![0.0f64; n];
        let mut c_mat = vec![0.0f64; if full_cov { n * n } else { n }];
        let mut b_mat = vec![0.0f64; if full_cov { n * n } else { 0 }];
        let mut d_vec = vec![1.0f64; n];
        if full_cov {
            for i in 0..n {
                c_mat[i * n + i] = 1.0;
                b_mat[i * n + i] = 1.0;
            }
        } else {
            c_mat.fill(1.0);
        }

        let mut pop_z: Vec<Vec<f64>> = vec![vec![0.0; n]; lambda];
        let mut pop_u: Vec<Vec<f64>> = vec![vec![0.0; n]; lambda];
        let mut pop_f: Vec<(f64, usize)> = Vec::with_capacity(lambda);
        let mut x_buf = vec![0.0; n];
        let mut old_mean = vec![0.0; n];
        let mut inv_sqrt_c_step = vec![0.0; n];

        let mut gen_count = 0usize;
        let mut stall_gens = 0usize;
        let mut run_best = f64::INFINITY;
        let eigen_interval = (1.0 / (c1 + cmu) / nf / 5.0).max(1.0) as usize;

        while evals < max_evals {
            pop_f.clear();
            for k in 0..lambda {
                if evals >= max_evals {
                    break;
                }
                let mut j = 0;
                while j < n {
                    let (n1, n2) = next_normal(&mut rng);
                    pop_z[k][j] = n1;
                    if j + 1 < n {
                        pop_z[k][j + 1] = n2;
                    }
                    j += 2;
                }
                for i in 0..n {
                    let step = if full_cov {
                        let mut acc = 0.0;
                        for col in 0..n {
                            acc += b_mat[i * n + col] * d_vec[col] * pop_z[k][col];
                        }
                        acc
                    } else {
                        d_vec[i] * pop_z[k][i]
                    };
                    let u_clamped = (mean[i] + sigma * step).clamp(0.0, 1.0);
                    pop_u[k][i] = u_clamped;
                    x_buf[i] = lo[i] + u_clamped * (hi[i] - lo[i]);
                }
                let val = f(&x_buf);
                evals += 1;
                if val < best_f {
                    best_f = val;
                    best_x.copy_from_slice(&x_buf);
                }
                let fit = if val.is_finite() { val } else { 1e300 };
                pop_f.push((fit, k));
            }
            if pop_f.len() < mu {
                break;
            }
            pop_f.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            if pop_f[0].0 < run_best - 1e-12 {
                run_best = pop_f[0].0;
                stall_gens = 0;
            } else {
                stall_gens += 1;
            }

            old_mean.copy_from_slice(&mean);
            mean.fill(0.0);
            for (rank, &(_, idx)) in pop_f.iter().take(mu).enumerate() {
                let w = weights[rank];
                for j in 0..n {
                    mean[j] += w * pop_u[idx][j];
                }
            }

            if full_cov {
                for j in 0..n {
                    let mut acc = 0.0;
                    for i in 0..n {
                        acc += b_mat[i * n + j] * (mean[i] - old_mean[i]) / sigma.max(1e-18);
                    }
                    inv_sqrt_c_step[j] = acc / d_vec[j].max(1e-15);
                }
                let mut c_inv_d = vec![0.0; n];
                for i in 0..n {
                    let mut acc = 0.0;
                    for j in 0..n {
                        acc += b_mat[i * n + j] * inv_sqrt_c_step[j];
                    }
                    c_inv_d[i] = acc;
                }
                let ps_factor = (cs * (2.0 - cs) * mu_eff).sqrt();
                for i in 0..n {
                    ps[i] = (1.0 - cs) * ps[i] + ps_factor * c_inv_d[i];
                }
            } else {
                let ps_factor = (cs * (2.0 - cs) * mu_eff).sqrt();
                for i in 0..n {
                    let d_step = (mean[i] - old_mean[i]) / (sigma.max(1e-18) * d_vec[i].max(1e-15));
                    ps[i] = (1.0 - cs) * ps[i] + ps_factor * d_step;
                }
            }

            let ps_norm = ps.iter().map(|v| v * v).sum::<f64>().sqrt();
            let h_sig = if ps_norm / (1.0 - (1.0 - cs).powi(2 * (gen_count as i32 + 1))).sqrt()
                < (1.4 + 2.0 / (nf + 1.0)) * chi_n
            {
                1.0
            } else {
                0.0
            };
            let pc_factor = h_sig * (cc * (2.0 - cc) * mu_eff).sqrt();
            for i in 0..n {
                pc[i] = (1.0 - cc) * pc[i] + pc_factor * (mean[i] - old_mean[i]) / sigma.max(1e-18);
            }

            let decay = 1.0 - c1 - cmu + (1.0 - h_sig) * c1 * cc * (2.0 - cc);
            if full_cov {
                for i in 0..n {
                    for j in i..n {
                        let mut rank_mu = 0.0;
                        for (rank, &(_, idx)) in pop_f.iter().take(mu).enumerate() {
                            let di = (pop_u[idx][i] - old_mean[i]) / sigma.max(1e-18);
                            let dj = (pop_u[idx][j] - old_mean[j]) / sigma.max(1e-18);
                            rank_mu += weights[rank] * di * dj;
                        }
                        let nv = decay * c_mat[i * n + j] + c1 * pc[i] * pc[j] + cmu * rank_mu;
                        c_mat[i * n + j] = nv;
                        c_mat[j * n + i] = nv;
                    }
                }
                if gen_count.is_multiple_of(eigen_interval) {
                    let (d_new, b_new) = jacobi_eigen(&c_mat, n);
                    d_vec = d_new;
                    b_mat = b_new;
                }
            } else {
                for i in 0..n {
                    let mut rank_mu = 0.0;
                    for (rank, &(_, idx)) in pop_f.iter().take(mu).enumerate() {
                        let di = (pop_u[idx][i] - old_mean[i]) / sigma.max(1e-18);
                        rank_mu += weights[rank] * di * di;
                    }
                    c_mat[i] = (decay * c_mat[i] + c1 * pc[i] * pc[i] + cmu * rank_mu).max(1e-24);
                    d_vec[i] = c_mat[i].sqrt();
                }
            }

            sigma *= ((cs / damps) * (ps_norm / chi_n - 1.0)).exp();
            sigma = sigma.clamp(1e-13, 2.0);
            gen_count += 1;

            // Restart with doubled population size (IPOP!) on convergence (TolFun / TolX) or stall.
            let fun_spread = pop_f.last().unwrap().0 - pop_f[0].0;
            if sigma < 1e-7
                || fun_spread < 1e-9
                || stall_gens >= 25 + 3 * n
                || d_vec.iter().copied().fold(0.0f64, f64::max) > 1e7
            {
                break;
            }
        }
        restart += 1;
        lambda = (lambda * 2).min(96);
    }

    BlackBoxSolution {
        x: best_x,
        objective: best_f,
        evals,
    }
}

/// Detect whether a continuous model contains non-differentiable operators (`floor`, `ceil`, `round`,
/// `Step`, `Table`, `%`) where CMA-ES outperforms smooth gradient methods.
fn has_nonsmooth_discrete_ops(m: &Model) -> bool {
    m.nodes.iter().any(|node| match &node.op {
        Op::Step(_) | Op::Table(_) | Op::At(_) => true,
        Op::Call(op) => matches!(op.as_str(), "floor" | "ceil" | "round" | "%" | "?"),
        _ => false,
    })
}

/// Hook into `kortral::search` for non-differentiable / discontinuous continuous HXM models!
pub(super) fn search(run: &mut Run<'_>) -> Result<bool> {
    let m = run.m;
    if m.vars.is_empty()
        || !m.vars.iter().all(|v| v.real)
        || !m.lists.is_empty()
        || !m.routes.is_empty()
        || m.objectives.len() != 1
        || !has_nonsmooth_discrete_ops(m)
    {
        return Ok(false);
    }
    let lo: Vec<f64> = m.vars.iter().map(|v| v.lo).collect();
    let hi: Vec<f64> = m.vars.iter().map(|v| v.hi).collect();
    let max_evals = (run.opt.iterations as usize).clamp(500, 12_000);
    let penalty_scale = 1e6;

    let sol = minimize_blackbox(
        |x| {
            let Ok(v) = m.full(x) else {
                return 1e300;
            };
            let Ok(sc) = m.score(&v) else {
                return 1e300;
            };
            if sc[0] > 0.0 {
                penalty_scale * (1.0 + sc[0]) + sc[1].clamp(-1e9, 1e9) * 1e-6
            } else {
                sc[1]
            }
        },
        &lo,
        &hi,
        run.opt.seed,
        max_evals,
    );

    run.starts = 1;
    run.probes = sol.evals as u64;
    let vals = m.full(&sol.x)?;
    let sc = m.score(&vals)?;
    run.observe(&sc, &sol.x);
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cma_es_solves_multimodal_rastrigin_and_nonsmooth_blackbox() {
        // 5D shifted Rastrigin (heavily multimodal black-box benchmark; global min = 0 at x = 0.3).
        let target = [0.3, -0.4, 0.2, -0.1, 0.5];
        let sol = minimize_blackbox(
            |x| {
                let mut s = 10.0 * x.len() as f64;
                for (xi, &ti) in x.iter().zip(&target) {
                    let d = xi - ti;
                    s += d * d - 10.0 * (std::f64::consts::TAU * d).cos();
                }
                s
            },
            &[-3.0; 5],
            &[3.0; 5],
            42,
            20_000,
        );
        assert!(sol.objective < 1e-6, "rastrigin obj={}", sol.objective);
    }
}
