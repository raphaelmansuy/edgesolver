//! Wave 19C-10 — Homogeneous Self-Dual Embedding (HSD) Interior-Point LP Solver
//! (Ye, Todd & Mizuno 1994; Andersen & Andersen 2000; MOSEK / Clarabel / HiGHS IPX):
//!
//! Embeds the standard-form LP `min c^T x  s.t.  A x = b, x >= 0` into the self-dual
//! homogeneous system:
//!     A x - b * tau = 0
//!    -A^T y + c * tau - s = 0
//!    -c^T x + b^T y - kappa = 0
//!     (x, s, tau, kappa) >= 0
//! Simultaneously certifies **Optimal**, **Primal Infeasible (Farkas ray `y`)**, AND
//! **Dual Infeasible / Unbounded (primal ray `x`)** in ONE barrier pass with ZERO artificial bounds!

use crate::time::Instant;

use super::ipm::{cholesky_factor, cholesky_solve};

/// Exact homogeneous self-dual termination certificate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HsdStatus {
    /// Optimal primal-dual solution `(x, y)` with `tau > 0`.
    Optimal,
    /// Certified primal infeasibility with Farkas ray `y` (`A^T y <= 0, b^T y > 0`).
    PrimalInfeasible,
    /// Certified dual infeasibility / primal unboundedness with ray `x >= 0` (`A x = 0, c^T x < 0`).
    DualInfeasible,
    /// Hit iteration or time limit before classification.
    TimeLimit,
}

#[derive(Clone, Debug)]
pub struct HsdSolution {
    pub status: HsdStatus,
    /// Primal solution (if `Optimal`) or primal unboundedness ray (if `DualInfeasible`).
    pub x: Vec<f64>,
    /// Dual solution (if `Optimal`) or Farkas infeasibility ray (if `PrimalInfeasible`).
    pub y: Vec<f64>,
    pub primal_obj: f64,
    pub dual_obj: f64,
    pub tau: f64,
    pub kappa: f64,
    pub iterations: usize,
}

/// Solve standard-form LP `min c^T x  s.t.  A x = b, x >= 0` via the Ye–Todd–Mizuno
/// Homogeneous Self-Dual Embedding using Mehrotra predictor–corrector with exact lifted
/// `(tau, kappa)` Schur-complement solves over a single dense SPD Cholesky factor!
#[allow(clippy::too_many_arguments)]
pub fn solve_standard_lp_hsd(
    m: usize,
    n: usize,
    rows: &[Vec<(usize, f64)>],
    b: &[f64],
    c: &[f64],
    tol: f64,
    max_iters: usize,
    deadline: Option<Instant>,
) -> HsdSolution {
    if m == 0 || n == 0 || rows.len() != m || b.len() != m || c.len() != n || m > 1_200 {
        return HsdSolution {
            status: HsdStatus::TimeLimit,
            x: vec![0.0; n],
            y: vec![0.0; m],
            primal_obj: 0.0,
            dual_obj: 0.0,
            tau: 0.0,
            kappa: 0.0,
            iterations: 0,
        };
    }

    // Build column-major view of `A` for O(nnz) `A^T y` and normal equations `A D^2 A^T`.
    let mut cols: Vec<Vec<(usize, f64)>> = vec![Vec::new(); n];
    for (r, row) in rows.iter().enumerate() {
        for &(j, a) in row {
            if j < n && a != 0.0 {
                cols[j].push((r, a));
            }
        }
    }

    let b_norm = b.iter().map(|v| v * v).sum::<f64>().sqrt().max(1.0);
    let c_norm = c.iter().map(|v| v * v).sum::<f64>().sqrt().max(1.0);

    // Canonical strictly interior self-dual start: `x = 1, s = 1, y = 0, tau = 1, kappa = 1`.
    let mut x = vec![1.0f64; n];
    let mut s = vec![1.0f64; n];
    let mut y = vec![0.0f64; m];
    let mut tau = 1.0f64;
    let mut kappa = 1.0f64;

    let mut d2 = vec![0.0f64; n];
    let mut mat = vec![0.0f64; m * m];
    let mut chol = vec![0.0f64; m * m];
    let mut rp = vec![0.0f64; m];
    let mut rd = vec![0.0f64; n];

    // Pre-allocated workspace for lifted `(tau, kappa)` Schur-complement solver!
    // Given `(rp, rd, rg, rxs, rtk)`, solves the exact linearized HSD KKT system:
    //   A dx - b dtau = rp
    //  -A^T dy + c dtau - ds = rd
    //  -c^T dx + b^T dy - dkappa = rg
    //   S dx + X ds = rxs,   kappa dtau + tau dkappa = rtk
    // Using ONE Cholesky factor of `M = A D^2 A^T`:
    //   Write `dy = p_y + q_y * dtau` and `dx = p_x + q_x * dtau`, then solve ONE scalar equation for `dtau`!
    let mut q_rhs = vec![0.0f64; m];
    let mut q_y = vec![0.0f64; m];
    let mut q_x = vec![0.0f64; n];
    let mut p_rhs = vec![0.0f64; m];
    let mut p_y = vec![0.0f64; m];
    let mut p_x = vec![0.0f64; n];

    let mut status = HsdStatus::TimeLimit;
    let mut iters = 0usize;

    for iter in 0..max_iters {
        if deadline.is_some_and(|d| Instant::now() >= d) {
            break;
        }
        iters = iter;

        // 1. Homogeneous residuals:
        //    rp = b*tau - A*x,   rd = A^T*y + s - c*tau,   rg = c^T*x - b^T*y + kappa
        let mut rp_n2 = 0.0;
        for r in 0..m {
            let mut ax = 0.0;
            for &(j, a) in &rows[r] {
                ax += a * x[j];
            }
            let v = b[r] * tau - ax;
            rp[r] = v;
            rp_n2 += v * v;
        }
        let mut rd_n2 = 0.0;
        let mut ctx = 0.0;
        let mut xs_sum = 0.0;
        for j in 0..n {
            let mut aty = 0.0;
            for &(r, a) in &cols[j] {
                aty += a * y[r];
            }
            let v = aty + s[j] - c[j] * tau;
            rd[j] = v;
            rd_n2 += v * v;
            ctx += c[j] * x[j];
            xs_sum += x[j] * s[j];
        }
        let bty: f64 = b.iter().zip(&y).map(|(bi, yi)| bi * yi).sum();
        let rg = ctx - bty + kappa;
        let mu = (xs_sum + tau * kappa) / ((n + 1) as f64);

        // 2. Exact HSD Convergence & Infeasibility/Unboundedness Certificate Checks!
        if tau > 1e-12 {
            let p_res = rp_n2.sqrt() / (tau * b_norm);
            let d_res = rd_n2.sqrt() / (tau * c_norm);
            let gap = (ctx - bty).abs() / (tau + ctx.abs() + bty.abs());
            if p_res <= tol && d_res <= tol && gap <= tol && mu / (tau * tau) <= tol * 10.0 {
                status = HsdStatus::Optimal;
                break;
            }
        }
        if kappa > 1e4 * tau.max(1e-15) && iter >= 4 {
            // Check certified primal infeasibility ray (`b^T y > 0`, `A^T y <= 0`)!
            if bty > 1e-8 {
                let mut max_aty = 0.0f64;
                for col in cols.iter().take(n) {
                    let mut aty = 0.0;
                    for &(r, a) in col {
                        aty += a * y[r];
                    }
                    if aty > max_aty {
                        max_aty = aty;
                    }
                }
                if max_aty <= tol * 10.0 * bty {
                    status = HsdStatus::PrimalInfeasible;
                    break;
                }
            }
            // Check certified dual infeasibility / unboundedness ray (`c^T x < 0`, `A x = 0`, `x >= 0`)!
            if ctx < -1e-8 {
                let mut ax_n2 = 0.0;
                for row in rows {
                    let mut ax = 0.0;
                    for &(j, a) in row {
                        ax += a * x[j];
                    }
                    ax_n2 += ax * ax;
                }
                if ax_n2.sqrt() <= tol * 10.0 * (-ctx) {
                    status = HsdStatus::DualInfeasible;
                    break;
                }
            }
        }

        // 3. Form & Cholesky-factor `M = A D^2 A^T + reg * I` ONCE for both predictor & corrector!
        for j in 0..n {
            d2[j] = (x[j] / s[j].max(1e-16)).clamp(1e-14, 1e14);
        }
        mat.fill(0.0);
        for (j, col) in cols.iter().enumerate() {
            let dj = d2[j];
            for p in 0..col.len() {
                let (r1, a1) = col[p];
                let d_a1 = dj * a1;
                mat[r1 * m + r1] += d_a1 * a1;
                for &(r2, a2) in &col[p + 1..] {
                    let v = d_a1 * a2;
                    if r1 > r2 {
                        mat[r1 * m + r2] += v;
                    } else {
                        mat[r2 * m + r1] += v;
                    }
                }
            }
        }
        let mut reg = 1e-10;
        let mut ok = false;
        for _ in 0..8 {
            if cholesky_factor(&mat, m, reg, &mut chol, |_| 0) {
                ok = true;
                break;
            }
            reg *= 100.0;
        }
        if !ok {
            break;
        }

        // Precompute `dtau`-direction vector `(q_y, q_x)`:
        //   M q_y = b + A D^2 c,   q_x = D^2 (A^T q_y - c)
        q_rhs[..m].copy_from_slice(&b[..m]);
        for j in 0..n {
            let dc = d2[j] * c[j];
            for &(r, a) in &cols[j] {
                q_rhs[r] += a * dc;
            }
        }
        cholesky_solve(&chol, m, &q_rhs, &mut q_y);
        for j in 0..n {
            let mut atq = 0.0;
            for &(r, a) in &cols[j] {
                atq += a * q_y[r];
            }
            q_x[j] = d2[j] * (atq - c[j]);
        }
        let denom_tau = {
            let b_qy: f64 = b.iter().zip(&q_y).map(|(bi, qi)| bi * qi).sum();
            let c_qx: f64 = c.iter().zip(&q_x).map(|(ci, qi)| ci * qi).sum();
            (kappa / tau.max(1e-16)) + b_qy - c_qx
        };
        if denom_tau.abs() < 1e-16 || !denom_tau.is_finite() {
            break;
        }

        // Helper: solve one lifted HSD system given `(r_p, r_d, r_g, r_xs, r_tk)`!
        let mut solve_hsd_step = |r_p: &[f64],
                                  r_d: &[f64],
                                  r_g: f64,
                                  r_xs: &[f64],
                                  r_tk: f64,
                                  dx: &mut [f64],
                                  dy: &mut [f64],
                                  ds: &mut [f64]|
         -> (f64, f64) {
            // `ds = (r_xs - S dx) / X`, so `-A^T dy + c dtau - (r_xs/X) + D^{-2} dx = r_d`
            // => `dx = D^2 (A^T dy - c dtau + r_d + r_xs/X)`
            // => `A dx - b dtau = r_p` => `M dy = r_p - A D^2 (r_d + r_xs/X) + (b - A D^2 c) dtau`!
            p_rhs.copy_from_slice(r_p);
            for j in 0..n {
                let h = d2[j] * (r_d[j] + r_xs[j] / x[j].max(1e-16));
                for &(r, a) in &cols[j] {
                    p_rhs[r] -= a * h;
                }
            }
            cholesky_solve(&chol, m, &p_rhs, &mut p_y);
            for j in 0..n {
                let mut atp = 0.0;
                for &(r, a) in &cols[j] {
                    atp += a * p_y[r];
                }
                p_x[j] = d2[j] * (atp + r_d[j] + r_xs[j] / x[j].max(1e-16));
            }
            // Substitute `dx = p_x + q_x * dtau`, `dy = p_y + q_y * dtau`,
            // `dkappa = (r_tk - kappa * dtau) / tau` into `-c^T dx + b^T dy - dkappa = r_g`:
            // `(kappa/tau + c^T q_x - b^T q_y) * dtau = r_g + r_tk/tau + c^T p_x - b^T p_y`!
            let c_px: f64 = c.iter().zip(&p_x).map(|(ci, pi)| ci * pi).sum();
            let b_py: f64 = b.iter().zip(&p_y).map(|(bi, pi)| bi * pi).sum();
            let dtau = (r_g + r_tk / tau.max(1e-16) + c_px - b_py) / denom_tau;
            let dkappa = (r_tk - kappa * dtau) / tau.max(1e-16);
            for r in 0..m {
                dy[r] = p_y[r] + q_y[r] * dtau;
            }
            for j in 0..n {
                dx[j] = p_x[j] + q_x[j] * dtau;
                ds[j] = (r_xs[j] - s[j] * dx[j]) / x[j].max(1e-16);
            }
            (dtau, dkappa)
        };

        // 4. Affine-Scaling Predictor (`sigma = 0`)!
        let rxs_aff: Vec<f64> = (0..n).map(|j| -x[j] * s[j]).collect();
        let rtk_aff = -tau * kappa;
        let mut dx_a = vec![0.0; n];
        let mut dy_a = vec![0.0; m];
        let mut ds_a = vec![0.0; n];
        let (dtau_a, dkap_a) = solve_hsd_step(
            &rp, &rd, rg, &rxs_aff, rtk_aff, &mut dx_a, &mut dy_a, &mut ds_a,
        );

        let mut alpha_aff = 1.0f64;
        for j in 0..n {
            if dx_a[j] < 0.0 {
                alpha_aff = alpha_aff.min(-x[j] / dx_a[j]);
            }
            if ds_a[j] < 0.0 {
                alpha_aff = alpha_aff.min(-s[j] / ds_a[j]);
            }
        }
        if dtau_a < 0.0 {
            alpha_aff = alpha_aff.min(-tau / dtau_a);
        }
        if dkap_a < 0.0 {
            alpha_aff = alpha_aff.min(-kappa / dkap_a);
        }
        alpha_aff = alpha_aff.clamp(0.0, 1.0);

        let mut mu_aff = (tau + alpha_aff * dtau_a) * (kappa + alpha_aff * dkap_a);
        for j in 0..n {
            mu_aff += (x[j] + alpha_aff * dx_a[j]) * (s[j] + alpha_aff * ds_a[j]);
        }
        mu_aff /= (n + 1) as f64;
        let sigma = (mu_aff / mu.max(1e-18)).clamp(0.0, 1.0).powi(3);
        let target_mu = sigma * mu;

        // 5. Mehrotra Centering + Corrector Step (reusing the exact same Cholesky factor)!
        let rp_c: Vec<f64> = rp.iter().map(|&v| (1.0 - sigma) * v).collect();
        let rd_c: Vec<f64> = rd.iter().map(|&v| (1.0 - sigma) * v).collect();
        let rg_c = (1.0 - sigma) * rg;
        let rxs_c: Vec<f64> = (0..n)
            .map(|j| target_mu - x[j] * s[j] - dx_a[j] * ds_a[j])
            .collect();
        let rtk_c = target_mu - tau * kappa - dtau_a * dkap_a;

        let mut dx = vec![0.0; n];
        let mut dy = vec![0.0; m];
        let mut ds = vec![0.0; n];
        let (dtau, dkap) =
            solve_hsd_step(&rp_c, &rd_c, rg_c, &rxs_c, rtk_c, &mut dx, &mut dy, &mut ds);

        let mut alpha = 1.0f64;
        for j in 0..n {
            if dx[j] < 0.0 {
                alpha = alpha.min(-x[j] / dx[j]);
            }
            if ds[j] < 0.0 {
                alpha = alpha.min(-s[j] / ds[j]);
            }
        }
        if dtau < 0.0 {
            alpha = alpha.min(-tau / dtau);
        }
        if dkap < 0.0 {
            alpha = alpha.min(-kappa / dkap);
        }
        alpha = (0.99 * alpha.max(0.0)).min(1.0);

        for j in 0..n {
            x[j] = (x[j] + alpha * dx[j]).max(1e-14);
            s[j] = (s[j] + alpha * ds[j]).max(1e-14);
        }
        for r in 0..m {
            y[r] += alpha * dy[r];
        }
        tau = (tau + alpha * dtau).max(1e-14);
        kappa = (kappa + alpha * dkap).max(1e-14);
    }

    match status {
        HsdStatus::Optimal => {
            let inv_t = 1.0 / tau.max(1e-15);
            let x_out: Vec<f64> = x.iter().map(|&v| v * inv_t).collect();
            let y_out: Vec<f64> = y.iter().map(|&v| v * inv_t).collect();
            let primal_obj: f64 = c.iter().zip(&x_out).map(|(ci, xi)| ci * xi).sum();
            let dual_obj: f64 = b.iter().zip(&y_out).map(|(bi, yi)| bi * yi).sum();
            HsdSolution {
                status,
                x: x_out,
                y: y_out,
                primal_obj,
                dual_obj,
                tau,
                kappa,
                iterations: iters,
            }
        }
        HsdStatus::PrimalInfeasible => {
            let bty: f64 = b.iter().zip(&y).map(|(bi, yi)| bi * yi).sum();
            let inv = 1.0 / bty.abs().max(1e-15);
            let y_ray: Vec<f64> = y.iter().map(|&v| v * inv).collect();
            HsdSolution {
                status,
                x: vec![0.0; n],
                y: y_ray,
                primal_obj: f64::INFINITY,
                dual_obj: f64::INFINITY,
                tau,
                kappa,
                iterations: iters,
            }
        }
        HsdStatus::DualInfeasible => {
            let ctx: f64 = c.iter().zip(&x).map(|(ci, xi)| ci * xi).sum();
            let inv = 1.0 / ctx.abs().max(1e-15);
            let x_ray: Vec<f64> = x.iter().map(|&v| v * inv).collect();
            HsdSolution {
                status,
                x: x_ray,
                y: vec![0.0; m],
                primal_obj: f64::NEG_INFINITY,
                dual_obj: f64::NEG_INFINITY,
                tau,
                kappa,
                iterations: iters,
            }
        }
        HsdStatus::TimeLimit => {
            let inv_t = 1.0 / tau.max(1e-15);
            let x_out: Vec<f64> = x.iter().map(|&v| v * inv_t).collect();
            let y_out: Vec<f64> = y.iter().map(|&v| v * inv_t).collect();
            let primal_obj: f64 = c.iter().zip(&x_out).map(|(ci, xi)| ci * xi).sum();
            let dual_obj: f64 = b.iter().zip(&y_out).map(|(bi, yi)| bi * yi).sum();
            HsdSolution {
                status,
                x: x_out,
                y: y_out,
                primal_obj,
                dual_obj,
                tau,
                kappa,
                iterations: iters,
            }
        }
    }
}
