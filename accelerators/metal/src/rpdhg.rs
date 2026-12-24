//! Apple Silicon Metal GPU Halpern-Reflected Restarted PDHG (rPDHG) LP Solver.
//!
//! Batches 40 fused primal-dual iterations inside a single Metal command buffer on
//! StorageModeShared unified memory (zero PCIe copy), then certifies exact f64 KKT
//! residuals and Neumaier-Shcherbina mathematically sound safe dual bounds on CPU.
#![cfg(target_os = "macos")]
use kortral::{
    Result,
    lp::{LinearProgram, LpSolution, LpStatus},
};
use metal::*;
use objc::rc::autoreleasepool;
use std::time::Instant;

#[repr(C)]
#[derive(Clone, Copy)]
struct StepParams {
    n: u32,
    m: u32,
    tau: f32,
    sigma: f32,
    inv_kp1: f32,
    coef: f32,
    reflection: f32,
    avg_alpha: f32,
}

pub struct GpuLpBackend {
    device: Device,
    queue: CommandQueue,
    primal_step: ComputePipelineState,
    dual_spmv_step: ComputePipelineState,
    primal_spmv_update: ComputePipelineState,
    refresh_aty: ComputePipelineState,
}

impl GpuLpBackend {
    pub fn new() -> Result<Self> {
        autoreleasepool(|| {
            let device = Device::system_default().ok_or("Metal device unavailable")?;
            let lib = device
                .new_library_with_source(include_str!("rpdhg.metal"), &CompileOptions::new())?;
            let make = |name: &str| -> Result<ComputePipelineState> {
                let f = lib.get_function(name, None)?;
                device
                    .new_compute_pipeline_state_with_function(&f)
                    .map_err(|e| e.to_string())
            };
            let primal_step = make("primal_step")?;
            let dual_spmv_step = make("dual_spmv_step")?;
            let primal_spmv_update = make("primal_spmv_update")?;
            let refresh_aty = make("refresh_aty")?;
            let queue = device.new_command_queue();
            Ok(Self {
                device,
                queue,
                primal_step,
                dual_spmv_step,
                primal_spmv_update,
                refresh_aty,
            })
        })
    }

    pub fn solve_lp(
        &self,
        lp: &LinearProgram,
        tol: f64,
        max_iters: usize,
        deadline: Option<Instant>,
    ) -> Result<LpSolution> {
        let n = lp.num_vars;
        let m = lp.num_cons;
        if n == 0 || m == 0 {
            return Ok(lp.solve_rpdhg(None, None, None, tol, max_iters, deadline));
        }

        // 1. Ruiz (10 passes) + Pock-Chambolle diagonal equilibration in f64 on CPU.
        let mut dr = vec![1.0f64; m];
        let mut dc = vec![1.0f64; n];
        let mut row_norm = vec![0.0f64; m];
        let mut col_norm = vec![0.0f64; n];
        for _ in 0..10 {
            row_norm.fill(0.0);
            col_norm.fill(0.0);
            for i in 0..m {
                let mut rmax = 0.0f64;
                for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                    let j = lp.col_idx[k];
                    let v = (lp.row_val[k] / (dr[i] * dc[j])).abs();
                    if v > rmax {
                        rmax = v;
                    }
                    if v > col_norm[j] {
                        col_norm[j] = v;
                    }
                }
                row_norm[i] = rmax;
            }
            for i in 0..m {
                if row_norm[i] > 1e-12 {
                    dr[i] *= row_norm[i].sqrt();
                }
            }
            for j in 0..n {
                if col_norm[j] > 1e-12 {
                    dc[j] *= col_norm[j].sqrt();
                }
            }
        }
        row_norm.fill(0.0);
        col_norm.fill(0.0);
        for i in 0..m {
            let mut rsum = 0.0;
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                let j = lp.col_idx[k];
                let v = (lp.row_val[k] / (dr[i] * dc[j])).abs();
                rsum += v;
                col_norm[j] += v;
            }
            row_norm[i] = rsum;
        }
        for i in 0..m {
            if row_norm[i] > 1e-12 {
                dr[i] *= row_norm[i].sqrt();
            }
        }
        for j in 0..n {
            if col_norm[j] > 1e-12 {
                dc[j] *= col_norm[j].sqrt();
            }
        }

        // Convert equilibrated sparse matrix and vectors to f32 for Metal GPU.
        let row_ptr_u32: Vec<u32> = lp.row_ptr.iter().map(|&v| v as u32).collect();
        let col_idx_u32: Vec<u32> = lp.col_idx.iter().map(|&v| v as u32).collect();
        let col_ptr_u32: Vec<u32> = lp.col_ptr.iter().map(|&v| v as u32).collect();
        let row_idx_u32: Vec<u32> = lp.row_idx.iter().map(|&v| v as u32).collect();

        let mut s_rval = vec![0.0f32; lp.row_val.len()];
        for (i, &dri) in dr.iter().enumerate() {
            let inv_dr = 1.0 / dri;
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                s_rval[k] = (lp.row_val[k] * inv_dr / dc[lp.col_idx[k]]) as f32;
            }
        }
        let mut s_cval = vec![0.0f32; lp.col_val.len()];
        for (j, &dcj) in dc.iter().enumerate() {
            let inv_dc = 1.0 / dcj;
            for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                s_cval[k] = (lp.col_val[k] * inv_dc / dr[lp.row_idx[k]]) as f32;
            }
        }
        let sc: Vec<f32> = (0..n).map(|j| (lp.c[j] / dc[j]) as f32).collect();
        let slx: Vec<f32> = (0..n).map(|j| (lp.lx[j] * dc[j]) as f32).collect();
        let sux: Vec<f32> = (0..n).map(|j| (lp.ux[j] * dc[j]) as f32).collect();
        let slc: Vec<f32> = (0..m).map(|i| (lp.lc[i] / dr[i]) as f32).collect();
        let suc: Vec<f32> = (0..m).map(|i| (lp.uc[i] / dr[i]) as f32).collect();

        // Power iteration spectral norm estimate in f64 on scaled matrix.
        let mut norm_est = 1.0f64;
        {
            let mut v: Vec<f64> = (0..n)
                .map(|j| ((j.wrapping_mul(2654435761) & 1023) as f64 + 1.0) / 1024.0)
                .collect();
            let mut u = vec![0.0f64; m];
            let vn = v.iter().map(|z| z * z).sum::<f64>().sqrt();
            for z in &mut v {
                *z /= vn;
            }
            for _ in 0..16 {
                for (i, ui) in u.iter_mut().enumerate() {
                    let mut acc = 0.0;
                    for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                        acc += s_rval[k] as f64 * v[lp.col_idx[k]];
                    }
                    *ui = acc;
                }
                let un = u.iter().map(|z| z * z).sum::<f64>().sqrt();
                if un < 1e-12 {
                    break;
                }
                for z in &mut u {
                    *z /= un;
                }
                for (j, vj) in v.iter_mut().enumerate() {
                    let mut acc = 0.0;
                    for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                        acc += s_cval[k] as f64 * u[lp.row_idx[k]];
                    }
                    *vj = acc;
                }
                let vn2 = v.iter().map(|z| z * z).sum::<f64>().sqrt();
                if vn2 < 1e-12 {
                    break;
                }
                norm_est = vn2;
                for z in &mut v {
                    *z /= vn2;
                }
            }
        }

        let c_norm = sc
            .iter()
            .map(|&v| (v as f64) * (v as f64))
            .sum::<f64>()
            .sqrt();
        let b_norm = (0..m)
            .map(|i| {
                let a = if slc[i].is_finite() {
                    slc[i].abs() as f64
                } else {
                    0.0
                };
                let b = if suc[i].is_finite() {
                    suc[i].abs() as f64
                } else {
                    0.0
                };
                let v = a.max(b);
                v * v
            })
            .sum::<f64>()
            .sqrt();
        let mut omega = if c_norm > 1e-10 && b_norm > 1e-10 {
            (c_norm / b_norm).clamp(1e-4, 1e4)
        } else {
            1.0
        };
        let eta = 0.96 / norm_est.max(1e-6);

        let x_init: Vec<f32> = (0..n).map(|j| 0.0f32.clamp(slx[j], sux[j])).collect();
        let y_init = vec![0.0f32; m];
        let zeros_n = vec![0.0f32; n];

        let orig_c_norm = lp.c.iter().map(|v| v * v).sum::<f64>().sqrt().max(1.0);
        let orig_b_norm = (0..m)
            .map(|i| {
                let a = if lp.lc[i].is_finite() {
                    lp.lc[i].abs()
                } else {
                    0.0
                };
                let b = if lp.uc[i].is_finite() {
                    lp.uc[i].abs()
                } else {
                    0.0
                };
                let v = a.max(b);
                v * v
            })
            .sum::<f64>()
            .sqrt()
            .max(1.0);

        autoreleasepool(|| {
            let shared = MTLResourceOptions::StorageModeShared;
            let buf_of = |slice: &[f32]| {
                self.device.new_buffer_with_data(
                    slice.as_ptr().cast(),
                    std::mem::size_of_val(slice) as u64,
                    shared,
                )
            };
            let buf_u32 = |slice: &[u32]| {
                self.device.new_buffer_with_data(
                    slice.as_ptr().cast(),
                    std::mem::size_of_val(slice) as u64,
                    shared,
                )
            };

            let b_rptr = buf_u32(&row_ptr_u32);
            let b_cidx = buf_u32(&col_idx_u32);
            let b_rval = buf_of(&s_rval);
            let b_cptr = buf_u32(&col_ptr_u32);
            let b_ridx = buf_u32(&row_idx_u32);
            let b_cval = buf_of(&s_cval);
            let b_c = buf_of(&sc);
            let b_lx = buf_of(&slx);
            let b_ux = buf_of(&sux);
            let b_lc = buf_of(&slc);
            let b_uc = buf_of(&suc);

            let b_x0 = buf_of(&x_init);
            let b_y0 = buf_of(&y_init);
            let b_x = buf_of(&x_init);
            let b_y = buf_of(&y_init);
            let b_xavg = buf_of(&x_init);
            let b_yavg = buf_of(&y_init);
            let b_xhat = buf_of(&zeros_n);
            let b_xbar = buf_of(&zeros_n);
            let b_aty = buf_of(&zeros_n);

            let tg_n = MTLSize::new(256, 1, 1);
            let grid_n = MTLSize::new(n as u64, 1, 1);
            let grid_m = MTLSize::new(m as u64, 1, 1);

            let batch = 40usize;
            let mut total_iters = 0usize;
            let mut inner_k = 0usize;
            let mut last_restart_kkt = f64::INFINITY;
            let mut prev_kkt = f64::INFINITY;
            let mut status = LpStatus::IterationLimit;

            let mut orig_x = vec![0.0f64; n];
            let mut orig_y = vec![0.0f64; m];
            let mut eval_ax = vec![0.0f64; m];
            let mut best_x = vec![0.0f64; n];
            let mut best_y = vec![0.0f64; m];
            let mut best_safe = f64::NEG_INFINITY;
            let mut best_pobj = f64::INFINITY;
            let mut best_dobj = f64::NEG_INFINITY;
            let mut best_pres = f64::INFINITY;
            let mut best_dres = f64::INFINITY;

            let gpu_tol = tol.max(5e-5); // f32 precision floor before optional f64 CPU polish!

            while total_iters < max_iters {
                if deadline.is_some_and(|d| Instant::now() >= d) {
                    status = LpStatus::TimeLimit;
                    break;
                }
                let steps = batch.min(max_iters - total_iters);
                let cmd = self.queue.new_command_buffer();
                for _ in 0..steps {
                    inner_k += 1;
                    let inv_kp1 = 1.0f32 / (inner_k as f32 + 1.0);
                    let params = StepParams {
                        n: n as u32,
                        m: m as u32,
                        tau: (eta / omega) as f32,
                        sigma: (eta * omega) as f32,
                        inv_kp1,
                        coef: 1.0 - inv_kp1,
                        reflection: 0.8,
                        avg_alpha: 1.0 / (inner_k as f32),
                    };

                    // Dispatch 1: primal_step
                    let e1 = cmd.new_compute_command_encoder();
                    e1.set_compute_pipeline_state(&self.primal_step);
                    e1.set_buffer(0, Some(&b_c), 0);
                    e1.set_buffer(1, Some(&b_lx), 0);
                    e1.set_buffer(2, Some(&b_ux), 0);
                    e1.set_buffer(3, Some(&b_x), 0);
                    e1.set_buffer(4, Some(&b_aty), 0);
                    e1.set_buffer(5, Some(&b_xhat), 0);
                    e1.set_buffer(6, Some(&b_xbar), 0);
                    e1.set_bytes(
                        7,
                        std::mem::size_of::<StepParams>() as u64,
                        (&params as *const StepParams).cast(),
                    );
                    e1.dispatch_threads(grid_n, tg_n);
                    e1.end_encoding();

                    // Dispatch 2: dual_spmv_step
                    let e2 = cmd.new_compute_command_encoder();
                    e2.set_compute_pipeline_state(&self.dual_spmv_step);
                    e2.set_buffer(0, Some(&b_rptr), 0);
                    e2.set_buffer(1, Some(&b_cidx), 0);
                    e2.set_buffer(2, Some(&b_rval), 0);
                    e2.set_buffer(3, Some(&b_lc), 0);
                    e2.set_buffer(4, Some(&b_uc), 0);
                    e2.set_buffer(5, Some(&b_xbar), 0);
                    e2.set_buffer(6, Some(&b_y0), 0);
                    e2.set_buffer(7, Some(&b_y), 0);
                    e2.set_buffer(8, Some(&b_yavg), 0);
                    e2.set_bytes(
                        9,
                        std::mem::size_of::<StepParams>() as u64,
                        (&params as *const StepParams).cast(),
                    );
                    e2.dispatch_threads(grid_m, tg_n);
                    e2.end_encoding();

                    // Dispatch 3: primal_spmv_update
                    let e3 = cmd.new_compute_command_encoder();
                    e3.set_compute_pipeline_state(&self.primal_spmv_update);
                    e3.set_buffer(0, Some(&b_cptr), 0);
                    e3.set_buffer(1, Some(&b_ridx), 0);
                    e3.set_buffer(2, Some(&b_cval), 0);
                    e3.set_buffer(3, Some(&b_lx), 0);
                    e3.set_buffer(4, Some(&b_ux), 0);
                    e3.set_buffer(5, Some(&b_x0), 0);
                    e3.set_buffer(6, Some(&b_xhat), 0);
                    e3.set_buffer(7, Some(&b_y), 0);
                    e3.set_buffer(8, Some(&b_x), 0);
                    e3.set_buffer(9, Some(&b_xavg), 0);
                    e3.set_buffer(10, Some(&b_aty), 0);
                    e3.set_bytes(
                        11,
                        std::mem::size_of::<StepParams>() as u64,
                        (&params as *const StepParams).cast(),
                    );
                    e3.dispatch_threads(grid_n, tg_n);
                    e3.end_encoding();
                }
                cmd.commit();
                cmd.wait_until_completed();
                total_iters += steps;

                // Read shared unified memory directly on CPU (zero-copy!) for exact f64 KKT & safe dual!
                let (x_gpu, y_gpu, xavg_gpu, yavg_gpu, x0_gpu, y0_gpu) = unsafe {
                    (
                        std::slice::from_raw_parts_mut(b_x.contents().cast::<f32>(), n),
                        std::slice::from_raw_parts_mut(b_y.contents().cast::<f32>(), m),
                        std::slice::from_raw_parts_mut(b_xavg.contents().cast::<f32>(), n),
                        std::slice::from_raw_parts_mut(b_yavg.contents().cast::<f32>(), m),
                        std::slice::from_raw_parts_mut(b_x0.contents().cast::<f32>(), n),
                        std::slice::from_raw_parts_mut(b_y0.contents().cast::<f32>(), m),
                    )
                };

                let eval_f64 =
                    |xs: &[f32], ys: &[f32], ox: &mut [f64], oy: &mut [f64], ax: &mut [f64]| {
                        let mut pobj = lp.c0;
                        for j in 0..n {
                            let v = (xs[j] as f64 / dc[j]).clamp(lp.lx[j], lp.ux[j]);
                            ox[j] = v;
                            pobj += lp.c[j] * v;
                        }
                        for i in 0..m {
                            let yi = ys[i] as f64 / dr[i];
                            oy[i] = if !lp.lc[i].is_finite() && !lp.uc[i].is_finite() {
                                0.0
                            } else if !lp.lc[i].is_finite() {
                                yi.min(0.0)
                            } else if !lp.uc[i].is_finite() {
                                yi.max(0.0)
                            } else {
                                yi
                            };
                        }
                        lp.mul_a(ox, ax);
                        let mut pres2 = 0.0;
                        let mut dobj = lp.c0;
                        for i in 0..m {
                            let v = ax[i];
                            let viol = if v < lp.lc[i] {
                                lp.lc[i] - v
                            } else if v > lp.uc[i] {
                                v - lp.uc[i]
                            } else {
                                0.0
                            };
                            pres2 += viol * viol;
                            let yi = oy[i];
                            if yi > 0.0 && lp.lc[i].is_finite() {
                                dobj += yi * lp.lc[i];
                            } else if yi < 0.0 && lp.uc[i].is_finite() {
                                dobj += yi * lp.uc[i];
                            }
                        }
                        let mut dres2 = 0.0;
                        for j in 0..n {
                            let mut aty = 0.0;
                            for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                                aty += lp.col_val[k] * oy[lp.row_idx[k]];
                            }
                            let r = lp.c[j] - aty;
                            let dv = if r > 0.0 {
                                if lp.lx[j].is_finite() {
                                    dobj += r * lp.lx[j];
                                    0.0
                                } else {
                                    r
                                }
                            } else if r < 0.0 {
                                if lp.ux[j].is_finite() {
                                    dobj += r * lp.ux[j];
                                    0.0
                                } else {
                                    -r
                                }
                            } else {
                                0.0
                            };
                            dres2 += dv * dv;
                        }
                        let pres = pres2.sqrt() / orig_b_norm;
                        let dres = dres2.sqrt() / orig_c_norm;
                        let rgap = (pobj - dobj).abs() / (1.0 + pobj.abs() + dobj.abs());
                        (pres.max(dres).max(rgap), pres, dres, pobj, dobj)
                    };

                let (kkt_c, pres_c, dres_c, pobj_c, dobj_c) =
                    eval_f64(x_gpu, y_gpu, &mut orig_x, &mut orig_y, &mut eval_ax);
                let safe_c = lp.safe_dual_bound(&orig_y, &lp.lx, &lp.ux);
                if safe_c > best_safe {
                    best_safe = safe_c;
                    best_y.copy_from_slice(&orig_y);
                }
                if pres_c < best_pres || (pres_c <= gpu_tol && pobj_c < best_pobj) {
                    best_pres = pres_c;
                    best_dres = dres_c;
                    best_pobj = pobj_c;
                    best_dobj = dobj_c;
                    best_x.copy_from_slice(&orig_x);
                }

                let (kkt_a, pres_a, dres_a, pobj_a, dobj_a) =
                    eval_f64(xavg_gpu, yavg_gpu, &mut orig_x, &mut orig_y, &mut eval_ax);
                let safe_a = lp.safe_dual_bound(&orig_y, &lp.lx, &lp.ux);
                if safe_a > best_safe {
                    best_safe = safe_a;
                    best_y.copy_from_slice(&orig_y);
                }
                if pres_a < best_pres || (pres_a <= gpu_tol && pobj_a < best_pobj) {
                    best_pres = pres_a;
                    best_dres = dres_a;
                    best_pobj = pobj_a;
                    best_dobj = dobj_a;
                    best_x.copy_from_slice(&orig_x);
                }

                let (use_avg, kkt) = if kkt_a < kkt_c {
                    (true, kkt_a)
                } else {
                    (false, kkt_c)
                };
                if kkt <= gpu_tol {
                    // This is a precision handoff, not the final status.
                    break;
                }

                // Adaptive Restart + Primal Weight Rebalancing
                let should_restart = kkt <= 0.2 * last_restart_kkt
                    || (kkt <= 0.8 * last_restart_kkt && kkt > prev_kkt && inner_k >= 40)
                    || (inner_k >= 80 && inner_k * 100 >= total_iters * 36);

                if should_restart {
                    if use_avg {
                        x_gpu.copy_from_slice(xavg_gpu);
                        y_gpu.copy_from_slice(yavg_gpu);
                    }
                    let dx_r = x_gpu
                        .iter()
                        .zip(x0_gpu.iter())
                        .map(|(&a, &b)| ((a - b) as f64).powi(2))
                        .sum::<f64>()
                        .sqrt();
                    let dy_r = y_gpu
                        .iter()
                        .zip(y0_gpu.iter())
                        .map(|(&a, &b)| ((a - b) as f64).powi(2))
                        .sum::<f64>()
                        .sqrt();
                    let (p_cur, d_cur) = if use_avg {
                        (pres_a, dres_a)
                    } else {
                        (pres_c, dres_c)
                    };
                    if dx_r > 1e-12 && dy_r > 1e-12 {
                        // HPR-LP (Chen–Sun–Toh 2026) hybrid displacement + KKT residual metric balancing!
                        let disp_ratio = (dy_r / dx_r).clamp(1e-5, 1e5);
                        let res_ratio = ((p_cur.max(1e-12)) / (d_cur.max(1e-12)))
                            .sqrt()
                            .clamp(0.1, 10.0);
                        let target = (disp_ratio * res_ratio).clamp(1e-5, 1e5);
                        omega = (omega.ln() * 0.5 + target.ln() * 0.5)
                            .exp()
                            .clamp(1e-5, 1e5);
                    }
                    x0_gpu.copy_from_slice(x_gpu);
                    y0_gpu.copy_from_slice(y_gpu);
                    xavg_gpu.copy_from_slice(x_gpu);
                    yavg_gpu.copy_from_slice(y_gpu);
                    inner_k = 0;
                    last_restart_kkt = kkt;

                    // Refresh A^T * y on GPU after restart.
                    let n_u32 = n as u32;
                    let rc = self.queue.new_command_buffer();
                    let enc = rc.new_compute_command_encoder();
                    enc.set_compute_pipeline_state(&self.refresh_aty);
                    enc.set_buffer(0, Some(&b_cptr), 0);
                    enc.set_buffer(1, Some(&b_ridx), 0);
                    enc.set_buffer(2, Some(&b_cval), 0);
                    enc.set_buffer(3, Some(&b_y), 0);
                    enc.set_buffer(4, Some(&b_aty), 0);
                    enc.set_bytes(5, 4, (&n_u32 as *const u32).cast());
                    enc.dispatch_threads(grid_n, tg_n);
                    enc.end_encoding();
                    rc.commit();
                    rc.wait_until_completed();
                }
                prev_kkt = kkt;
            }

            // The f32 stopping floor is only a handoff criterion. Check the
            // returned primal in original units and the conservative bound
            // at the caller's tolerance, even when there is no time to polish.
            let meets = |x: &[f64], y: &[f64], bound: f64| {
                let (violation, obj) = kortral::mip::eval_relaxation(lp, x);
                violation <= tol
                    && obj.is_finite()
                    && bound.is_finite()
                    && y.iter().all(|v| v.is_finite())
                    && (obj - bound).abs() <= tol * obj.abs().max(1.)
            };
            if meets(&best_x, &best_y, best_safe) {
                status = LpStatus::Optimal;
            } else if total_iters < max_iters && deadline.is_none_or(|d| Instant::now() < d) {
                // The CPU stopping test uses a scaled two-norm. Tighten it
                // before demanding an absolute maximum residual.
                // At most 16 CPU checkpoints of 40 steps each, including
                // refinement in the caller's iteration and time budgets.
                let budget = (max_iters - total_iters).min(16 * batch);
                let mut pol = lp.solve_rpdhg(
                    None,
                    None,
                    Some((&best_x, &best_y)),
                    tol / orig_b_norm.max(2.),
                    budget,
                    deadline,
                );
                total_iters += pol.iterations;
                if pol.safe_dual_bound.is_finite() && pol.safe_dual_bound > best_safe {
                    best_safe = pol.safe_dual_bound;
                    best_y.copy_from_slice(&pol.y);
                }
                if meets(&pol.x, &best_y, best_safe) {
                    pol.status = LpStatus::Optimal;
                    pol.iterations = total_iters;
                    pol.safe_dual_bound = best_safe;
                    pol.y = best_y;
                    return Ok(pol);
                }
                if meets(&best_x, &best_y, best_safe) {
                    status = LpStatus::Optimal;
                } else if pol.primal_res + pol.dual_res < best_pres + best_dres {
                    best_x = pol.x;
                    best_pobj = pol.primal_obj;
                    best_dobj = pol.dual_obj;
                    best_pres = pol.primal_res;
                    best_dres = pol.dual_res;
                }
            }
            if status != LpStatus::Optimal && deadline.is_some_and(|d| Instant::now() >= d) {
                status = LpStatus::TimeLimit;
            }

            Ok(LpSolution {
                status,
                x: best_x,
                y: best_y,
                primal_obj: best_pobj,
                dual_obj: best_dobj,
                safe_dual_bound: best_safe,
                primal_res: best_pres,
                dual_res: best_dres,
                iterations: total_iters,
            })
        })
    }
}
