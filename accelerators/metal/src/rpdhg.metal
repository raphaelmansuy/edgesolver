#include <metal_stdlib>
using namespace metal;

struct StepParams {
    uint n;
    uint m;
    float tau;
    float sigma;
    float inv_kp1;
    float coef;
    float reflection;
    float avg_alpha;
};

// Kernel 1: Primal proximal step + over-relaxation x_bar = 2*x_hat - x
kernel void primal_step(
    device const float* c      [[buffer(0)]],
    device const float* lx     [[buffer(1)]],
    device const float* ux     [[buffer(2)]],
    device const float* x      [[buffer(3)]],
    device const float* aty    [[buffer(4)]],
    device float* x_hat        [[buffer(5)]],
    device float* x_bar        [[buffer(6)]],
    constant StepParams& p     [[buffer(7)]],
    uint j [[thread_position_in_grid]])
{
    if (j >= p.n) return;
    float xj = x[j];
    float xn = clamp(xj - p.tau * (c[j] - aty[j]), lx[j], ux[j]);
    x_hat[j] = xn;
    x_bar[j] = 2.0f * xn - xj;
}

// Kernel 2: Fused CSR SpMV (A * x_bar) + Dual proximal step + Reflected Halpern dual update + ergodic avg
kernel void dual_spmv_step(
    device const uint* row_ptr [[buffer(0)]],
    device const uint* col_idx [[buffer(1)]],
    device const float* rval   [[buffer(2)]],
    device const float* lc     [[buffer(3)]],
    device const float* uc     [[buffer(4)]],
    device const float* x_bar  [[buffer(5)]],
    device const float* y0     [[buffer(6)]],
    device float* y            [[buffer(7)]],
    device float* y_avg        [[buffer(8)]],
    constant StepParams& p     [[buffer(9)]],
    uint i [[thread_position_in_grid]])
{
    if (i >= p.m) return;
    uint s = row_ptr[i];
    uint e = row_ptr[i + 1];
    float acc = 0.0f;
    for (uint k = s; k < e; ++k) {
        acc = fma(rval[k], x_bar[col_idx[k]], acc);
    }
    float yi = y[i];
    float lci = lc[i];
    float uci = uc[i];
    float y_lo = isfinite(lci) ? (yi + p.sigma * (lci - acc)) : -INFINITY;
    float y_hi = isfinite(uci) ? (yi + p.sigma * (uci - acc)) :  INFINITY;
    float yh = fmax(y_lo, 0.0f) + fmin(y_hi, 0.0f);

    float refl = (1.0f + p.reflection) * yh - p.reflection * yi;
    float y_next = p.inv_kp1 * y0[i] + p.coef * refl;
    if (!isfinite(lci) && !isfinite(uci)) {
        y_next = 0.0f;
    } else if (!isfinite(lci)) {
        y_next = fmin(y_next, 0.0f);
    } else if (!isfinite(uci)) {
        y_next = fmax(y_next, 0.0f);
    }
    y[i] = y_next;
    y_avg[i] += p.avg_alpha * (yh - y_avg[i]);
}

// Kernel 3: Fused CSC SpMV (A^T * y_next) + Reflected Halpern primal update + ergodic avg
kernel void primal_spmv_update(
    device const uint* col_ptr [[buffer(0)]],
    device const uint* row_idx [[buffer(1)]],
    device const float* cval   [[buffer(2)]],
    device const float* lx     [[buffer(3)]],
    device const float* ux     [[buffer(4)]],
    device const float* x0     [[buffer(5)]],
    device const float* x_hat  [[buffer(6)]],
    device const float* y      [[buffer(7)]],
    device float* x            [[buffer(8)]],
    device float* x_avg        [[buffer(9)]],
    device float* aty          [[buffer(10)]],
    constant StepParams& p     [[buffer(11)]],
    uint j [[thread_position_in_grid]])
{
    if (j >= p.n) return;
    uint s = col_ptr[j];
    uint e = col_ptr[j + 1];
    float acc = 0.0f;
    for (uint k = s; k < e; ++k) {
        acc = fma(cval[k], y[row_idx[k]], acc);
    }
    aty[j] = acc;

    float xj = x[j];
    float xh = x_hat[j];
    float refl = (1.0f + p.reflection) * xh - p.reflection * xj;
    x[j] = clamp(p.inv_kp1 * x0[j] + p.coef * refl, lx[j], ux[j]);
    x_avg[j] += p.avg_alpha * (xh - x_avg[j]);
}

// Utility kernel: refresh A^T * y after a CPU restart.
kernel void refresh_aty(
    device const uint* col_ptr [[buffer(0)]],
    device const uint* row_idx [[buffer(1)]],
    device const float* cval   [[buffer(2)]],
    device const float* y      [[buffer(3)]],
    device float* aty          [[buffer(4)]],
    constant uint& n           [[buffer(5)]],
    uint j [[thread_position_in_grid]])
{
    if (j >= n) return;
    uint s = col_ptr[j];
    uint e = col_ptr[j + 1];
    float acc = 0.0f;
    for (uint k = s; k < e; ++k) {
        acc = fma(cval[k], y[row_idx[k]], acc);
    }
    aty[j] = acc;
}
