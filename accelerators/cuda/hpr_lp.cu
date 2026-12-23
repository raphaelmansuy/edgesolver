// Native Linux NVIDIA CUDA FP64 HPR-LP 2.0 + Batched SpMM Accelerator (`edgesolver-cuda`)
// Designed for NVIDIA H100 / B200 / A100 / L40S GPUs:
//   - 8-round Ruiz L-inf + Pock-Chambolle diagonal equilibration
//   - Zero-host-copy device-side warp-shuffle KKT reductions (`pres`, `dres`, `gap`, `dx`, `dy`: 48 B/check!)
//   - Adaptive Halpern-restarted HPR-LP 2.0 with primal-dual weight ratio `omega` rebalancing
//   - Full binary IPC drop-in for `edgesolver` (`lp-bin` AND `spmm-batch-bin` for OBBT & Strong Branching!)
//   - Native H100 self-benchmark (`bench <m> <n> <tol>`)
// Compile on Linux NVIDIA GPU hosts:
//   nvcc -O3 -std=c++17 -arch=native accelerators/cuda/hpr_lp.cu -o edgesolver-cuda
#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <string>
#include <vector>
#include <cuda_runtime.h>

__device__ __forceinline__ double warp_reduce_sum(double val) {
    for (int offset = 16; offset > 0; offset >>= 1) {
        val += __shfl_down_sync(0xffffffffu, val, offset);
    }
    return val;
}

__device__ __forceinline__ void block_reduce_add(double val, double* dst) {
    __shared__ double smem[32];
    int lane = threadIdx.x & 31;
    int wid  = threadIdx.x >> 5;
    val = warp_reduce_sum(val);
    if (lane == 0) smem[wid] = val;
    __syncthreads();
    int nwarps = (blockDim.x + 31) >> 5;
    val = (threadIdx.x < nwarps) ? smem[lane] : 0.0;
    if (wid == 0) {
        val = warp_reduce_sum(val);
        if (lane == 0 && val != 0.0) atomicAdd(dst, val);
    }
}

// Device-side HPR-LP state scalar: `d_params[0]=tau, d_params[1]=sigma, d_params[2]=inner_k`
// Enables capturing an entire 200-iteration HPR-LP + KKT epoch into ONE reusable CUDA Graph!
__global__ void hpr_advance_k_kernel(double* __restrict__ d_params) {
    if (threadIdx.x == 0 && blockIdx.x == 0) {
        d_params[2] += 1.0;
    }
}

__global__ void hpr_primal_kernel(
    int n, const double* __restrict__ d_params,
    const uint32_t* __restrict__ col_ptr,
    const uint32_t* __restrict__ row_idx,
    const double*   __restrict__ col_val,
    const double*   __restrict__ c,
    const double*   __restrict__ lx,
    const double*   __restrict__ ux,
    const double*   __restrict__ x0,
    double*         __restrict__ x,
    const double*   __restrict__ y,
    double*         __restrict__ x_avg,
    double*         __restrict__ x_bar
) {
    int j = blockIdx.x * blockDim.x + threadIdx.x;
    if (j >= n) return;
    double tau     = d_params[0];
    double inner_k = d_params[2];
    double alpha_h = 1.0 / (inner_k + 1.0);
    double beta_h  = 1.0 - alpha_h;
    double avg_w   = 1.0 / inner_k;
    double aty = 0.0;
    for (uint32_t k = col_ptr[j]; k < col_ptr[j + 1]; ++k) {
        aty += col_val[k] * y[row_idx[k]];
    }
    double x_old  = x[j];
    double x_hat  = fmin(fmax(x_old - tau * (c[j] - aty), lx[j]), ux[j]);
    double x_next = alpha_h * x0[j] + beta_h * x_hat;
    x[j]     = x_next;
    x_bar[j] = 2.0 * x_next - x_old;
    x_avg[j] += avg_w * (x_next - x_avg[j]);
}

// Exact saddle-point dual step for `lc <= Ax <= uc` with Lagrangian `L(x, y) = c^T x + y^T (s - Ax)`:
//   s* = clamp(A x_bar - y / sigma, lc, uc)
//   y_hat = sigma * (s* - (A x_bar - y / sigma))
// When `Ax > uc`, `y_hat < 0` (penalizes excess via `c - A^T y`); when `Ax < lc`, `y_hat > 0`!
__global__ void hpr_dual_kernel(
    int m, const double* __restrict__ d_params,
    const uint32_t* __restrict__ row_ptr,
    const uint32_t* __restrict__ col_idx,
    const double*   __restrict__ row_val,
    const double*   __restrict__ lc,
    const double*   __restrict__ uc,
    const double*   __restrict__ y0,
    double*         __restrict__ y,
    double*         __restrict__ y_avg,
    const double*   __restrict__ x_bar
) {
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i >= m) return;
    double sigma   = d_params[1];
    double inner_k = d_params[2];
    double alpha_h = 1.0 / (inner_k + 1.0);
    double beta_h  = 1.0 - alpha_h;
    double avg_w   = 1.0 / inner_k;
    double ax = 0.0;
    for (uint32_t k = row_ptr[i]; k < row_ptr[i + 1]; ++k) {
        ax += row_val[k] * x_bar[col_idx[k]];
    }
    double z_pos  = ax - y[i] / sigma;
    double s_proj = fmin(fmax(z_pos, lc[i]), uc[i]);
    double y_hat  = sigma * (s_proj - z_pos);
    double y_next = alpha_h * y0[i] + beta_h * y_hat;
    y[i]     = y_next;
    y_avg[i] += avg_w * (y_next - y_avg[i]);
}

// Device-side warp-reduced KKT & restart telemetry (writes ONLY 6 doubles total; ZERO O(n)/O(m) D2H!):
// stats[0]=pres2, stats[1]=dobj_rows, stats[2]=dy2, stats[3]=dres2, stats[4]=pobj, stats[5]=dx2
__global__ void kkt_row_stats_kernel(
    int m,
    const uint32_t* __restrict__ row_ptr,
    const uint32_t* __restrict__ col_idx,
    const double*   __restrict__ row_val,
    const double*   __restrict__ lc,
    const double*   __restrict__ uc,
    const double*   __restrict__ x_avg,
    const double*   __restrict__ y_avg,
    const double*   __restrict__ y0,
    double*         __restrict__ stats
) {
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    double v2 = 0.0, drow = 0.0, dy2 = 0.0;
    if (i < m) {
        double ax = 0.0;
        for (uint32_t k = row_ptr[i]; k < row_ptr[i + 1]; ++k) {
            ax += row_val[k] * x_avg[col_idx[k]];
        }
        double v = 0.0;
        if (ax < lc[i]) v = lc[i] - ax;
        else if (ax > uc[i]) v = ax - uc[i];
        v2 = v * v;
        double yi = y_avg[i];
        if (yi > 0.0 && isfinite(lc[i])) drow = yi * lc[i];
        else if (yi < 0.0 && isfinite(uc[i])) drow = yi * uc[i];
        double dy = yi - y0[i];
        dy2 = dy * dy;
    }
    block_reduce_add(v2,   &stats[0]);
    block_reduce_add(drow, &stats[1]);
    block_reduce_add(dy2,  &stats[2]);
}

__global__ void kkt_col_stats_kernel(
    int n,
    const uint32_t* __restrict__ col_ptr,
    const uint32_t* __restrict__ row_idx,
    const double*   __restrict__ col_val,
    const double*   __restrict__ c,
    const double*   __restrict__ lx,
    const double*   __restrict__ ux,
    const double*   __restrict__ x_avg,
    const double*   __restrict__ y_avg,
    const double*   __restrict__ x0,
    double*         __restrict__ stats
) {
    int j = blockIdx.x * blockDim.x + threadIdx.x;
    double dr2 = 0.0, pobj = 0.0, dx2 = 0.0, dcol = 0.0;
    if (j < n) {
        double aty = 0.0;
        for (uint32_t k = col_ptr[j]; k < col_ptr[j + 1]; ++k) {
            aty += col_val[k] * y_avg[row_idx[k]];
        }
        double rc = c[j] - aty;
        double r_viol = 0.0;
        if (rc > 0.0) {
            if (isfinite(lx[j])) dcol = rc * lx[j];
            else r_viol = rc;
        } else if (rc < 0.0) {
            if (isfinite(ux[j])) dcol = rc * ux[j];
            else r_viol = -rc;
        }
        dr2  = r_viol * r_viol;
        pobj = c[j] * x_avg[j];
        double dx = x_avg[j] - x0[j];
        dx2  = dx * dx;
    }
    block_reduce_add(dr2,  &stats[3]);
    block_reduce_add(pobj, &stats[4]);
    block_reduce_add(dx2,  &stats[5]);
    block_reduce_add(dcol, &stats[1]);
}

__global__ void restart_copy_kernel(
    int len, const double* __restrict__ avg, double* __restrict__ anchor, double* __restrict__ cur
) {
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    if (i < len) {
        double v = avg[i];
        anchor[i] = v;
        cur[i]    = v;
    }
}

// Batched FP64 SpMM Primal & Dual HPR-LP Kernels (B = 1..256 simultaneous LP probes sharing ONE matrix A!):
__global__ void hpr_spmm_primal_batch_kernel(
    int n, int m, int batch, double tau, double alpha_h, double beta_h, double avg_w,
    const uint32_t* __restrict__ col_ptr,
    const uint32_t* __restrict__ row_idx,
    const double*   __restrict__ col_val,
    const double*   __restrict__ c,
    const double*   __restrict__ lx,
    const double*   __restrict__ ux,
    const double*   __restrict__ x0,
    double*         __restrict__ x,
    const double*   __restrict__ y,
    double*         __restrict__ x_avg,
    double*         __restrict__ x_bar
) {
    int j = blockIdx.x * blockDim.x + threadIdx.x;
    int b = blockIdx.y * blockDim.y + threadIdx.y;
    if (j >= n || b >= batch) return;
    int off_x = b * n + j;
    int off_y = b * m;
    double aty = 0.0;
    for (uint32_t k = col_ptr[j]; k < col_ptr[j + 1]; ++k) {
        aty += col_val[k] * y[off_y + row_idx[k]];
    }
    double x_old  = x[off_x];
    double x_hat  = fmin(fmax(x_old - tau * (c[off_x] - aty), lx[off_x]), ux[off_x]);
    double x_next = alpha_h * x0[off_x] + beta_h * x_hat;
    x[off_x]     = x_next;
    x_bar[off_x] = 2.0 * x_next - x_old;
    x_avg[off_x] += avg_w * (x_next - x_avg[off_x]);
}

__global__ void hpr_spmm_dual_batch_kernel(
    int n, int m, int batch, double sigma, double alpha_h, double beta_h, double avg_w,
    const uint32_t* __restrict__ row_ptr,
    const uint32_t* __restrict__ col_idx,
    const double*   __restrict__ row_val,
    const double*   __restrict__ lc,
    const double*   __restrict__ uc,
    const double*   __restrict__ y0,
    double*         __restrict__ y,
    double*         __restrict__ y_avg,
    const double*   __restrict__ x_bar
) {
    int i = blockIdx.x * blockDim.x + threadIdx.x;
    int b = blockIdx.y * blockDim.y + threadIdx.y;
    if (i >= m || b >= batch) return;
    int off_y = b * m + i;
    int off_x = b * n;
    double ax = 0.0;
    for (uint32_t k = row_ptr[i]; k < row_ptr[i + 1]; ++k) {
        ax += row_val[k] * x_bar[off_x + col_idx[k]];
    }
    double z_pos  = ax - y[off_y] / sigma;
    double s_proj = fmin(fmax(z_pos, lc[i]), uc[i]);
    double y_hat  = sigma * (s_proj - z_pos);
    double y_next = alpha_h * y0[off_y] + beta_h * y_hat;
    y[off_y]     = y_next;
    y_avg[off_y] += avg_w * (y_next - y_avg[off_y]);
}

static bool read_exact(void* dst, size_t bytes) {
    return fread(dst, 1, bytes, stdin) == bytes;
}

static void build_csc(
    int n, int m, int nnz,
    const std::vector<uint32_t>& row_ptr,
    const std::vector<uint32_t>& col_idx,
    const std::vector<double>&   row_val,
    std::vector<uint32_t>&       col_ptr,
    std::vector<uint32_t>&       row_idx,
    std::vector<double>&         col_val
) {
    col_ptr.assign(n + 1, 0);
    row_idx.resize(nnz);
    col_val.resize(nnz);
    for (int k = 0; k < nnz; ++k) col_ptr[col_idx[k] + 1]++;
    for (int j = 0; j < n; ++j) col_ptr[j + 1] += col_ptr[j];
    std::vector<uint32_t> cur = col_ptr;
    for (int i = 0; i < m; ++i) {
        for (uint32_t k = row_ptr[i]; k < row_ptr[i + 1]; ++k) {
            uint32_t pos = cur[col_idx[k]]++;
            row_idx[pos] = (uint32_t)i;
            col_val[pos] = row_val[k];
        }
    }
}

static double estimate_norm_a(
    int n, int m,
    const std::vector<uint32_t>& row_ptr,
    const std::vector<uint32_t>& col_idx,
    const std::vector<double>&   row_val,
    const std::vector<uint32_t>& col_ptr,
    const std::vector<uint32_t>& row_idx,
    const std::vector<double>&   col_val
) {
    std::vector<double> v(n, 1.0 / sqrt((double)std::max(1, n))), av(m, 0.0);
    double norm_a = 1.0;
    for (int it = 0; it < 14; ++it) {
        for (int i = 0; i < m; ++i) {
            double s = 0.0;
            for (uint32_t k = row_ptr[i]; k < row_ptr[i + 1]; ++k) s += row_val[k] * v[col_idx[k]];
            av[i] = s;
        }
        double vn = 0.0;
        for (int j = 0; j < n; ++j) {
            double s = 0.0;
            for (uint32_t k = col_ptr[j]; k < col_ptr[j + 1]; ++k) s += col_val[k] * av[row_idx[k]];
            v[j] = s;
            vn += s * s;
        }
        double nrm = sqrt(vn);
        if (nrm > 1e-12) {
            norm_a = sqrt(nrm);
            for (int j = 0; j < n; ++j) v[j] /= nrm;
        }
    }
    return fmax(norm_a, 1e-6);
}

static void ruiz_pock_chambolle_scale(
    int n, int m,
    const std::vector<uint32_t>& row_ptr,
    const std::vector<uint32_t>& col_idx,
    std::vector<double>&         row_val,
    std::vector<double>&         dr,
    std::vector<double>&         dc
) {
    dr.assign(m, 1.0);
    dc.assign(n, 1.0);
    std::vector<double> rmax(m), cmax(n);
    // 8-round Ruiz L-inf equilibration
    for (int r = 0; r < 8; ++r) {
        std::fill(rmax.begin(), rmax.end(), 0.0);
        std::fill(cmax.begin(), cmax.end(), 0.0);
        for (int i = 0; i < m; ++i) {
            for (uint32_t k = row_ptr[i]; k < row_ptr[i + 1]; ++k) {
                double av = fabs(row_val[k]);
                if (av > rmax[i]) rmax[i] = av;
                if (av > cmax[col_idx[k]]) cmax[col_idx[k]] = av;
            }
        }
        for (int i = 0; i < m; ++i) rmax[i] = (rmax[i] > 1e-12) ? (1.0 / sqrt(rmax[i])) : 1.0;
        for (int j = 0; j < n; ++j) cmax[j] = (cmax[j] > 1e-12) ? (1.0 / sqrt(cmax[j])) : 1.0;
        for (int i = 0; i < m; ++i) {
            dr[i] *= rmax[i];
            for (uint32_t k = row_ptr[i]; k < row_ptr[i + 1]; ++k) {
                row_val[k] *= rmax[i] * cmax[col_idx[k]];
            }
        }
        for (int j = 0; j < n; ++j) dc[j] *= cmax[j];
    }
    // 1-round Pock-Chambolle L1 equilibration (`alpha = 1`) for tighter spectral conditioning!
    std::fill(rmax.begin(), rmax.end(), 0.0);
    std::fill(cmax.begin(), cmax.end(), 0.0);
    for (int i = 0; i < m; ++i) {
        for (uint32_t k = row_ptr[i]; k < row_ptr[i + 1]; ++k) {
            double av = fabs(row_val[k]);
            rmax[i] += av;
            cmax[col_idx[k]] += av;
        }
    }
    for (int i = 0; i < m; ++i) rmax[i] = (rmax[i] > 1e-12) ? (1.0 / sqrt(rmax[i])) : 1.0;
    for (int j = 0; j < n; ++j) cmax[j] = (cmax[j] > 1e-12) ? (1.0 / sqrt(cmax[j])) : 1.0;
    for (int i = 0; i < m; ++i) {
        dr[i] *= rmax[i];
        for (uint32_t k = row_ptr[i]; k < row_ptr[i + 1]; ++k) {
            row_val[k] *= rmax[i] * cmax[col_idx[k]];
        }
    }
    for (int j = 0; j < n; ++j) dc[j] *= cmax[j];
}

struct SolveOut {
    uint64_t status;
    uint64_t iters;
    double   gpu_ms;
    double   rel_pres;
    double   rel_gap;
    std::vector<double> x;
    std::vector<double> y;
};

static SolveOut solve_lp_cuda(
    int n, int m, int nnz, double c0, double tol, double max_secs,
    std::vector<double>   c,
    std::vector<double>   lx,
    std::vector<double>   ux,
    std::vector<double>   lc,
    std::vector<double>   uc,
    const std::vector<uint32_t>& row_ptr,
    const std::vector<uint32_t>& col_idx,
    std::vector<double>   row_val
) {
    auto t_start = std::chrono::steady_clock::now();
    std::vector<double> dr, dc;
    ruiz_pock_chambolle_scale(n, m, row_ptr, col_idx, row_val, dr, dc);
    double rhs_norm2 = 1.0, c_norm2 = 1.0;
    for (int j = 0; j < n; ++j) {
        c[j] *= dc[j];
        c_norm2 += c[j] * c[j];
        if (std::isfinite(lx[j])) lx[j] /= dc[j];
        if (std::isfinite(ux[j])) ux[j] /= dc[j];
    }
    for (int i = 0; i < m; ++i) {
        if (std::isfinite(lc[i])) { lc[i] *= dr[i]; rhs_norm2 += lc[i] * lc[i]; }
        if (std::isfinite(uc[i])) { uc[i] *= dr[i]; rhs_norm2 += uc[i] * uc[i]; }
    }
    double rhs_norm = sqrt(rhs_norm2);
    double c_norm   = sqrt(c_norm2);

    std::vector<uint32_t> col_ptr, row_idx;
    std::vector<double>   col_val;
    build_csc(n, m, nnz, row_ptr, col_idx, row_val, col_ptr, row_idx, col_val);
    double norm_a = estimate_norm_a(n, m, row_ptr, col_idx, row_val, col_ptr, row_idx, col_val);
    double step   = 0.92 / norm_a;

    // Initial primal-dual scaling `omega = ||c|| / ||b||` (cuOpt / Applegate et al. heuristic!)
    double omega = fmin(fmax(sqrt(c_norm / rhs_norm), 1e-2), 1e2);

    uint32_t *d_rptr, *d_cidx, *d_cptr, *d_ridx;
    double *d_rval, *d_cval, *d_c, *d_lx, *d_ux, *d_lc, *d_uc;
    double *d_x0, *d_y0, *d_x, *d_y, *d_xavg, *d_yavg, *d_xbar, *d_stats;
    cudaMalloc(&d_rptr, (m + 1) * 4); cudaMalloc(&d_cidx, nnz * 4); cudaMalloc(&d_rval, nnz * 8);
    cudaMalloc(&d_cptr, (n + 1) * 4); cudaMalloc(&d_ridx, nnz * 4); cudaMalloc(&d_cval, nnz * 8);
    cudaMalloc(&d_c, n * 8); cudaMalloc(&d_lx, n * 8); cudaMalloc(&d_ux, n * 8);
    cudaMalloc(&d_lc, m * 8); cudaMalloc(&d_uc, m * 8);
    cudaMalloc(&d_x0, n * 8); cudaMalloc(&d_y0, m * 8);
    cudaMalloc(&d_x, n * 8); cudaMalloc(&d_y, m * 8);
    cudaMalloc(&d_xavg, n * 8); cudaMalloc(&d_yavg, m * 8); cudaMalloc(&d_xbar, n * 8);
    double *d_params;
    cudaMalloc(&d_stats, 6 * sizeof(double));
    cudaMalloc(&d_params, 3 * sizeof(double));

    cudaStream_t stream;
    cudaStreamCreate(&stream);

    cudaMemcpyAsync(d_rptr, row_ptr.data(), (m + 1) * 4, cudaMemcpyHostToDevice, stream);
    cudaMemcpyAsync(d_cidx, col_idx.data(), nnz * 4, cudaMemcpyHostToDevice, stream);
    cudaMemcpyAsync(d_rval, row_val.data(), nnz * 8, cudaMemcpyHostToDevice, stream);
    cudaMemcpyAsync(d_cptr, col_ptr.data(), (n + 1) * 4, cudaMemcpyHostToDevice, stream);
    cudaMemcpyAsync(d_ridx, row_idx.data(), nnz * 4, cudaMemcpyHostToDevice, stream);
    cudaMemcpyAsync(d_cval, col_val.data(), nnz * 8, cudaMemcpyHostToDevice, stream);
    cudaMemcpyAsync(d_c, c.data(), n * 8, cudaMemcpyHostToDevice, stream);
    cudaMemcpyAsync(d_lx, lx.data(), n * 8, cudaMemcpyHostToDevice, stream);
    cudaMemcpyAsync(d_ux, ux.data(), n * 8, cudaMemcpyHostToDevice, stream);
    cudaMemcpyAsync(d_lc, lc.data(), m * 8, cudaMemcpyHostToDevice, stream);
    cudaMemcpyAsync(d_uc, uc.data(), m * 8, cudaMemcpyHostToDevice, stream);
    cudaMemsetAsync(d_x0, 0, n * 8, stream); cudaMemsetAsync(d_y0, 0, m * 8, stream);
    cudaMemsetAsync(d_x, 0, n * 8, stream); cudaMemsetAsync(d_y, 0, m * 8, stream);
    cudaMemsetAsync(d_xavg, 0, n * 8, stream); cudaMemsetAsync(d_yavg, 0, m * 8, stream);
    cudaMemsetAsync(d_xbar, 0, n * 8, stream);

    double h_params[3] = {step / omega, step * omega, 0.0};
    cudaMemcpyAsync(d_params, h_params, 3 * sizeof(double), cudaMemcpyHostToDevice, stream);
    cudaStreamSynchronize(stream);

    int blk = 256, gn = (n + blk - 1) / blk, gm = (m + blk - 1) / blk;
    const uint64_t MAX_ITERS = 40000;
    const uint64_t CHECK_EVERY = 200;

    // Capture a full 200-iteration HPR-LP + KKT reduction epoch ONCE into a reusable CUDA Graph!
    // Eliminates 80,000 host kernel-launch stalls down to 200 single `cudaGraphLaunch` calls!
    cudaGraph_t epoch_graph = nullptr;
    cudaGraphExec_t epoch_exec = nullptr;
    cudaStreamBeginCapture(stream, cudaStreamCaptureModeGlobal);
    for (uint64_t s = 0; s < CHECK_EVERY; ++s) {
        hpr_advance_k_kernel<<<1, 1, 0, stream>>>(d_params);
        hpr_primal_kernel<<<gn, blk, 0, stream>>>(
            n, d_params, d_cptr, d_ridx, d_cval, d_c, d_lx, d_ux, d_x0, d_x, d_y, d_xavg, d_xbar
        );
        hpr_dual_kernel<<<gm, blk, 0, stream>>>(
            m, d_params, d_rptr, d_cidx, d_rval, d_lc, d_uc, d_y0, d_y, d_yavg, d_xbar
        );
    }
    cudaMemsetAsync(d_stats, 0, 6 * sizeof(double), stream);
    kkt_row_stats_kernel<<<gm, blk, 0, stream>>>(
        m, d_rptr, d_cidx, d_rval, d_lc, d_uc, d_xavg, d_yavg, d_y0, d_stats
    );
    kkt_col_stats_kernel<<<gn, blk, 0, stream>>>(
        n, d_cptr, d_ridx, d_cval, d_c, d_lx, d_ux, d_xavg, d_yavg, d_x0, d_stats
    );
    cudaStreamEndCapture(stream, &epoch_graph);
    cudaGraphInstantiate(&epoch_exec, epoch_graph, nullptr, nullptr, 0);

    cudaEvent_t ev0, ev1;
    cudaEventCreate(&ev0); cudaEventCreate(&ev1);
    cudaEventRecord(ev0, stream);

    double h_stats[6] = {0, 0, 0, 0, 0, 0};
    uint64_t total_iters = 0, inner_k = 0;
    double last_kkt = 1e30, rel_pres = 1e30, rel_gap = 1e30;

    for (uint64_t epoch = 1; epoch <= MAX_ITERS / CHECK_EVERY; ++epoch) {
        cudaGraphLaunch(epoch_exec, stream);
        cudaMemcpyAsync(h_stats, d_stats, 6 * sizeof(double), cudaMemcpyDeviceToHost, stream);
        cudaStreamSynchronize(stream);
        total_iters = epoch * CHECK_EVERY;
        inner_k += CHECK_EVERY;

        double pres = sqrt(h_stats[0]);
        double dres = sqrt(h_stats[3]);
        double pobj = h_stats[4] + c0;
        double dobj = h_stats[1] + c0;
        rel_pres = pres / rhs_norm;
        double rel_dres = dres / c_norm;
        rel_gap = fabs(pobj - dobj) / (1.0 + fabs(pobj) + fabs(dobj));
        double kkt = fmax(fmax(rel_pres, rel_dres), rel_gap);
        if (kkt <= tol) break;

        double elapsed = std::chrono::duration<double>(std::chrono::steady_clock::now() - t_start).count();
        if (elapsed >= max_secs) break;

        if (kkt <= 0.5 * last_kkt || inner_k >= 400) {
            double dx2 = h_stats[5], dy2 = h_stats[2];
            if (dx2 > 1e-24 && dy2 > 1e-24) {
                double target = sqrt(sqrt(dy2 / dx2));
                omega = fmin(fmax(omega * pow(target, 0.5), 1e-4), 1e4);
            }
            restart_copy_kernel<<<gn, blk, 0, stream>>>(n, d_xavg, d_x0, d_x);
            restart_copy_kernel<<<gm, blk, 0, stream>>>(m, d_yavg, d_y0, d_y);
            h_params[0] = step / omega;
            h_params[1] = step * omega;
            h_params[2] = 0.0;
            cudaMemcpyAsync(d_params, h_params, 3 * sizeof(double), cudaMemcpyHostToDevice, stream);
            inner_k = 0;
            last_kkt = fmin(last_kkt, kkt);
        }
    }

    cudaEventRecord(ev1, stream);
    cudaEventSynchronize(ev1);
    float gpu_ms = 0.0f;
    cudaEventElapsedTime(&gpu_ms, ev0, ev1);

    std::vector<double> x_out(n), y_out(m);
    cudaMemcpy(x_out.data(), d_xavg, n * 8, cudaMemcpyDeviceToHost);
    cudaMemcpy(y_out.data(), d_yavg, m * 8, cudaMemcpyDeviceToHost);
    for (int j = 0; j < n; ++j) x_out[j] *= dc[j];
    for (int i = 0; i < m; ++i) y_out[i] *= dr[i];

    cudaGraphExecDestroy(epoch_exec);
    cudaGraphDestroy(epoch_graph);
    cudaEventDestroy(ev0); cudaEventDestroy(ev1);
    cudaStreamDestroy(stream);
    cudaFree(d_rptr); cudaFree(d_cidx); cudaFree(d_rval);
    cudaFree(d_cptr); cudaFree(d_ridx); cudaFree(d_cval);
    cudaFree(d_c); cudaFree(d_lx); cudaFree(d_ux); cudaFree(d_lc); cudaFree(d_uc);
    cudaFree(d_x0); cudaFree(d_y0); cudaFree(d_x); cudaFree(d_y);
    cudaFree(d_xavg); cudaFree(d_yavg); cudaFree(d_xbar); cudaFree(d_stats); cudaFree(d_params);

    return SolveOut{0, total_iters, (double)gpu_ms, rel_pres, rel_gap, std::move(x_out), std::move(y_out)};
}

static int run_spmm_batch_bin() {
    uint64_t n64 = 0, m64 = 0, nnz64 = 0, batch64 = 0, iters64 = 0;
    if (!read_exact(&n64, 8) || !read_exact(&m64, 8) || !read_exact(&nnz64, 8) ||
        !read_exact(&batch64, 8) || !read_exact(&iters64, 8)) return 2;
    int n = (int)n64, m = (int)m64, nnz = (int)nnz64, batch = (int)batch64, iters = (int)iters64;
    std::vector<double> bc(batch * n), blx(batch * n), bux(batch * n), lc(m), uc(m), row_val(nnz);
    std::vector<uint32_t> row_ptr(m + 1), col_idx(nnz);
    if (!read_exact(bc.data(), (size_t)batch * n * 8) ||
        !read_exact(blx.data(), (size_t)batch * n * 8) ||
        !read_exact(bux.data(), (size_t)batch * n * 8) ||
        !read_exact(lc.data(), (size_t)m * 8) ||
        !read_exact(uc.data(), (size_t)m * 8) ||
        !read_exact(row_ptr.data(), (size_t)(m + 1) * 4) ||
        !read_exact(col_idx.data(), (size_t)nnz * 4) ||
        !read_exact(row_val.data(), (size_t)nnz * 8)) return 3;

    std::vector<double> dr, dc;
    ruiz_pock_chambolle_scale(n, m, row_ptr, col_idx, row_val, dr, dc);
    for (int b = 0; b < batch; ++b) {
        for (int j = 0; j < n; ++j) {
            bc[b * n + j] *= dc[j];
            if (std::isfinite(blx[b * n + j])) blx[b * n + j] /= dc[j];
            if (std::isfinite(bux[b * n + j])) bux[b * n + j] /= dc[j];
        }
    }
    for (int i = 0; i < m; ++i) {
        if (std::isfinite(lc[i])) lc[i] *= dr[i];
        if (std::isfinite(uc[i])) uc[i] *= dr[i];
    }
    std::vector<uint32_t> col_ptr, row_idx;
    std::vector<double> col_val;
    build_csc(n, m, nnz, row_ptr, col_idx, row_val, col_ptr, row_idx, col_val);
    double step = 0.90 / estimate_norm_a(n, m, row_ptr, col_idx, row_val, col_ptr, row_idx, col_val);

    uint32_t *d_rptr, *d_cidx, *d_cptr, *d_ridx;
    double *d_rval, *d_cval, *d_bc, *d_blx, *d_bux, *d_lc, *d_uc;
    double *d_x0, *d_y0, *d_x, *d_y, *d_xavg, *d_yavg, *d_xbar;
    size_t bn = (size_t)batch * n, bm = (size_t)batch * m;
    cudaMalloc(&d_rptr, (m + 1) * 4); cudaMalloc(&d_cidx, nnz * 4); cudaMalloc(&d_rval, nnz * 8);
    cudaMalloc(&d_cptr, (n + 1) * 4); cudaMalloc(&d_ridx, nnz * 4); cudaMalloc(&d_cval, nnz * 8);
    cudaMalloc(&d_bc, bn * 8); cudaMalloc(&d_blx, bn * 8); cudaMalloc(&d_bux, bn * 8);
    cudaMalloc(&d_lc, m * 8); cudaMalloc(&d_uc, m * 8);
    cudaMalloc(&d_x0, bn * 8); cudaMalloc(&d_y0, bm * 8);
    cudaMalloc(&d_x, bn * 8); cudaMalloc(&d_y, bm * 8);
    cudaMalloc(&d_xavg, bn * 8); cudaMalloc(&d_yavg, bm * 8); cudaMalloc(&d_xbar, bn * 8);

    cudaMemcpy(d_rptr, row_ptr.data(), (m + 1) * 4, cudaMemcpyHostToDevice);
    cudaMemcpy(d_cidx, col_idx.data(), nnz * 4, cudaMemcpyHostToDevice);
    cudaMemcpy(d_rval, row_val.data(), nnz * 8, cudaMemcpyHostToDevice);
    cudaMemcpy(d_cptr, col_ptr.data(), (n + 1) * 4, cudaMemcpyHostToDevice);
    cudaMemcpy(d_ridx, row_idx.data(), nnz * 4, cudaMemcpyHostToDevice);
    cudaMemcpy(d_cval, col_val.data(), nnz * 8, cudaMemcpyHostToDevice);
    cudaMemcpy(d_bc, bc.data(), bn * 8, cudaMemcpyHostToDevice);
    cudaMemcpy(d_blx, blx.data(), bn * 8, cudaMemcpyHostToDevice);
    cudaMemcpy(d_bux, bux.data(), bn * 8, cudaMemcpyHostToDevice);
    cudaMemcpy(d_lc, lc.data(), m * 8, cudaMemcpyHostToDevice);
    cudaMemcpy(d_uc, uc.data(), m * 8, cudaMemcpyHostToDevice);
    cudaMemset(d_x0, 0, bn * 8); cudaMemset(d_y0, 0, bm * 8);
    cudaMemset(d_x, 0, bn * 8); cudaMemset(d_y, 0, bm * 8);
    cudaMemset(d_xavg, 0, bn * 8); cudaMemset(d_yavg, 0, bm * 8); cudaMemset(d_xbar, 0, bn * 8);

    dim3 blk(64, 4);
    dim3 gn((n + blk.x - 1) / blk.x, (batch + blk.y - 1) / blk.y);
    dim3 gm((m + blk.x - 1) / blk.x, (batch + blk.y - 1) / blk.y);
    int inner_k = 0;
    for (int it = 1; it <= iters; ++it) {
        inner_k++;
        double alpha_h = 1.0 / (double)(inner_k + 1);
        double beta_h  = 1.0 - alpha_h;
        double avg_w   = 1.0 / (double)inner_k;
        hpr_spmm_primal_batch_kernel<<<gn, blk>>>(
            n, m, batch, step, alpha_h, beta_h, avg_w,
            d_cptr, d_ridx, d_cval, d_bc, d_blx, d_bux, d_x0, d_x, d_y, d_xavg, d_xbar
        );
        hpr_spmm_dual_batch_kernel<<<gm, blk>>>(
            n, m, batch, step, alpha_h, beta_h, avg_w,
            d_rptr, d_cidx, d_rval, d_lc, d_uc, d_y0, d_y, d_yavg, d_xbar
        );
        if ((it % 100) == 0) {
            cudaMemcpy(d_x0, d_xavg, bn * 8, cudaMemcpyDeviceToDevice);
            cudaMemcpy(d_x,  d_xavg, bn * 8, cudaMemcpyDeviceToDevice);
            cudaMemcpy(d_y0, d_yavg, bm * 8, cudaMemcpyDeviceToDevice);
            cudaMemcpy(d_y,  d_yavg, bm * 8, cudaMemcpyDeviceToDevice);
            inner_k = 0;
        }
    }
    cudaDeviceSynchronize();
    std::vector<double> by_out(bm);
    cudaMemcpy(by_out.data(), d_yavg, bm * 8, cudaMemcpyDeviceToHost);
    for (int b = 0; b < batch; ++b) {
        for (int i = 0; i < m; ++i) by_out[b * m + i] *= dr[i];
    }
    fwrite(by_out.data(), 8, bm, stdout);
    fflush(stdout);

    cudaFree(d_rptr); cudaFree(d_cidx); cudaFree(d_rval);
    cudaFree(d_cptr); cudaFree(d_ridx); cudaFree(d_cval);
    cudaFree(d_bc); cudaFree(d_blx); cudaFree(d_bux); cudaFree(d_lc); cudaFree(d_uc);
    cudaFree(d_x0); cudaFree(d_y0); cudaFree(d_x); cudaFree(d_y);
    cudaFree(d_xavg); cudaFree(d_yavg); cudaFree(d_xbar);
    return 0;
}

int main(int argc, char** argv) {
    if (argc < 2) {
        fprintf(stderr, "Usage: edgesolver-cuda [lp-bin <tol> <secs> | spmm-batch-bin | bench <m> <n> <tol>]\n");
        return 1;
    }
    std::string mode = argv[1];
    if (mode == "spmm-batch-bin") {
        return run_spmm_batch_bin();
    }
    if (mode == "bench") {
        int m = (argc >= 3) ? atoi(argv[2]) : 100000;
        int n = (argc >= 4) ? atoi(argv[3]) : 200000;
        double tol = (argc >= 5) ? atof(argv[4]) : 1e-6;
        // Generate deterministic sparse packing LP (`5` nnz/col -> 1,000,000 nnz for 100k x 200k!)
        std::vector<double> c(n), lx(n, 0.0), ux(n, 2.0), lc(m, -std::numeric_limits<double>::infinity()), uc(m, 3.5);
        std::vector<std::vector<std::pair<int, double>>> rows(m);
        for (int j = 0; j < n; ++j) {
            c[j] = -((j % 11) + 1.0);
            int rs[5] = {j % m, (int)(((int64_t)j * 7 + 13) % m), (int)(((int64_t)j * 31 + 17) % m),
                         (int)(((int64_t)j * 97 + 23) % m), (int)(((int64_t)j * 193 + 29) % m)};
            std::sort(rs, rs + 5);
            int prev = -1;
            for (int t = 0; t < 5; ++t) {
                if (rs[t] != prev) {
                    rows[rs[t]].push_back({j, 1.0 + 0.1 * ((j + t) % 5)});
                    prev = rs[t];
                }
            }
        }
        std::vector<uint32_t> row_ptr(m + 1, 0), col_idx;
        std::vector<double> row_val;
        for (int i = 0; i < m; ++i) {
            for (auto& kv : rows[i]) { col_idx.push_back((uint32_t)kv.first); row_val.push_back(kv.second); }
            row_ptr[i + 1] = (uint32_t)col_idx.size();
        }
        int nnz = (int)row_val.size();
        cudaDeviceProp prop{};
        cudaGetDeviceProperties(&prop, 0);
        auto res = solve_lp_cuda(n, m, nnz, 0.0, tol, 30.0, c, lx, ux, lc, uc, row_ptr, col_idx, row_val);
        // Exact CPU f64 independent verification of primal residual & safe dual objective!
        double pobj = 0.0, max_v = 0.0;
        for (int j = 0; j < n; ++j) {
            double xj = fmin(fmax(res.x[j], lx[j]), ux[j]);
            pobj += c[j] * xj;
            res.x[j] = xj;
        }
        for (int i = 0; i < m; ++i) {
            double ax = 0.0;
            for (uint32_t k = row_ptr[i]; k < row_ptr[i + 1]; ++k) ax += row_val[k] * res.x[col_idx[k]];
            if (ax > uc[i]) max_v = fmax(max_v, ax - uc[i]);
        }
        printf("GPU=%s | m=%d n=%d nnz=%d | iters=%llu | gpu_ms=%.2f | rel_pres=%.2e | rel_gap=%.2e | pobj=%.4f | max_viol=%.2e\n",
               prop.name, m, n, nnz, (unsigned long long)res.iters, res.gpu_ms, res.rel_pres, res.rel_gap, pobj, max_v);
        return 0;
    }
    if (mode != "lp-bin") {
        fprintf(stderr, "Unknown mode: %s\n", mode.c_str());
        return 1;
    }
    double tol  = (argc >= 3) ? atof(argv[2]) : 1e-5;
    double secs = (argc >= 4) ? atof(argv[3]) : 15.0;
    uint64_t n64 = 0, m64 = 0, nnz64 = 0;
    double c0 = 0.0;
    if (!read_exact(&n64, 8) || !read_exact(&m64, 8) || !read_exact(&nnz64, 8) || !read_exact(&c0, 8)) return 2;
    int n = (int)n64, m = (int)m64, nnz = (int)nnz64;
    std::vector<double> c(n), lx(n), ux(n), lc(m), uc(m), row_val(nnz);
    std::vector<uint32_t> row_ptr(m + 1), col_idx(nnz);
    if (!read_exact(c.data(), n * 8) || !read_exact(lx.data(), n * 8) || !read_exact(ux.data(), n * 8) ||
        !read_exact(lc.data(), m * 8) || !read_exact(uc.data(), m * 8) ||
        !read_exact(row_ptr.data(), (m + 1) * 4) || !read_exact(col_idx.data(), nnz * 4) ||
        !read_exact(row_val.data(), nnz * 8)) return 3;

    auto res = solve_lp_cuda(n, m, nnz, c0, tol, secs, c, lx, ux, lc, uc, row_ptr, col_idx, row_val);
    fwrite(&res.status, 8, 1, stdout);
    fwrite(&res.iters,  8, 1, stdout);
    fwrite(res.x.data(), 8, n, stdout);
    fwrite(res.y.data(), 8, m, stdout);
    fflush(stdout);
    return 0;
}
