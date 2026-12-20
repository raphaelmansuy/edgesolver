// Vendor-Neutral Portable WebGPU Shading Language (WGSL) Compute Kernels for HPR-LP
// (Halpern-Peaceman-Rachford Linear Programming — Chen, Sun & Toh 2026).
// Mirrors `accelerators/metal/src/rpdhg.rs` for cross-vendor Linux/Windows/macOS GPU execution
// across NVIDIA (Vulkan/CUDA), AMD (ROCm/Vulkan), Intel, and Apple Silicon (Metal via wgpu)!

struct Params {
    n: u32,
    m: u32,
    tau: f32,
    sigma: f32,
    alpha_h: f32,
    beta_h: f32,
    avg_w: f32,
    batch: u32,
};

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var<storage, read> col_ptr: array<u32>;
@group(0) @binding(2) var<storage, read> row_idx: array<u32>;
@group(0) @binding(3) var<storage, read> col_val: array<f32>;
@group(0) @binding(4) var<storage, read> row_ptr: array<u32>;
@group(0) @binding(5) var<storage, read> col_idx: array<u32>;
@group(0) @binding(6) var<storage, read> row_val: array<f32>;
@group(0) @binding(7) var<storage, read> c_vec: array<f32>;
@group(0) @binding(8) var<storage, read> lx: array<f32>;
@group(0) @binding(9) var<storage, read> ux: array<f32>;
@group(0) @binding(10) var<storage, read> lc: array<f32>;
@group(0) @binding(11) var<storage, read> uc: array<f32>;
@group(0) @binding(12) var<storage, read> x0: array<f32>;
@group(0) @binding(13) var<storage, read> y0: array<f32>;
@group(0) @binding(14) var<storage, read_write> x: array<f32>;
@group(0) @binding(15) var<storage, read_write> y: array<f32>;
@group(0) @binding(16) var<storage, read_write> x_avg: array<f32>;
@group(0) @binding(17) var<storage, read_write> y_avg: array<f32>;
@group(0) @binding(18) var<storage, read_write> x_bar: array<f32>;

@compute @workgroup_size(256)
fn hpr_primal_step(@builtin(global_invocation_id) gid: vec3<u32>) {
    let j = gid.x;
    if (j >= params.n) {
        return;
    }
    let s = col_ptr[j];
    let e = col_ptr[j + 1u];
    var aty: f32 = 0.0;
    for (var k: u32 = s; k < e; k = k + 1u) {
        aty = fma(col_val[k], y[row_idx[k]], aty);
    }
    let x_cur = x[j];
    let x_hat = clamp(x_cur - params.tau * (c_vec[j] - aty), lx[j], ux[j]);
    let x_refl = 2.0 * x_hat - x_cur;
    x_bar[j] = x_refl;
    let x_next = params.alpha_h * x0[j] + params.beta_h * x_refl;
    x[j] = x_next;
    x_avg[j] = x_avg[j] + params.avg_w * (x_hat - x_avg[j]);
}

@compute @workgroup_size(256)
fn hpr_dual_step(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i >= params.m) {
        return;
    }
    let s = row_ptr[i];
    let e = row_ptr[i + 1u];
    var ax: f32 = 0.0;
    for (var k: u32 = s; k < e; k = k + 1u) {
        ax = fma(row_val[k], x_bar[col_idx[k]], ax);
    }
    let y_cur = y[i];
    let z = y_cur - params.sigma * ax;
    let proj = clamp(z / params.sigma, lc[i], uc[i]);
    let y_hat = z - params.sigma * proj;
    let y_refl = 2.0 * y_hat - y_cur;
    y[i] = params.alpha_h * y0[i] + params.beta_h * y_refl;
    y_avg[i] = y_avg[i] + params.avg_w * (y_hat - y_avg[i]);
}

// Batched Multi-RHS SpMM Kernels (`A * X` for `B` simultaneous MILP Strong-Branching / MINLP OBBT probes):
// Loads the shared sparse matrix `A` ONCE across `B` probes (boosting arithmetic intensity `B×`!).
@compute @workgroup_size(64, 4)
fn hpr_spmm_primal_batch(@builtin(global_invocation_id) gid: vec3<u32>) {
    let j = gid.x;
    let b = gid.y;
    if (j >= params.n || b >= params.batch) {
        return;
    }
    let off_x = b * params.n + j;
    let off_y = b * params.m;
    let s = col_ptr[j];
    let e = col_ptr[j + 1u];
    var aty: f32 = 0.0;
    for (var k: u32 = s; k < e; k = k + 1u) {
        aty = fma(col_val[k], y[off_y + row_idx[k]], aty);
    }
    let x_cur = x[off_x];
    let x_hat = clamp(x_cur - params.tau * (c_vec[off_x] - aty), lx[off_x], ux[off_x]);
    let x_refl = 2.0 * x_hat - x_cur;
    x_bar[off_x] = x_refl;
    x[off_x] = params.alpha_h * x0[off_x] + params.beta_h * x_refl;
    x_avg[off_x] = x_avg[off_x] + params.avg_w * (x_hat - x_avg[off_x]);
}

@compute @workgroup_size(64, 4)
fn hpr_spmm_dual_batch(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    let b = gid.y;
    if (i >= params.m || b >= params.batch) {
        return;
    }
    let off_y = b * params.m + i;
    let off_x = b * params.n;
    let s = row_ptr[i];
    let e = row_ptr[i + 1u];
    var ax: f32 = 0.0;
    for (var k: u32 = s; k < e; k = k + 1u) {
        ax = fma(row_val[k], x_bar[off_x + col_idx[k]], ax);
    }
    let y_cur = y[off_y];
    let z = y_cur - params.sigma * ax;
    let proj = clamp(z / params.sigma, lc[i], uc[i]);
    let y_hat = z - params.sigma * proj;
    let y_refl = 2.0 * y_hat - y_cur;
    y[off_y] = params.alpha_h * y0[off_y] + params.beta_h * y_refl;
    y_avg[off_y] = y_avg[off_y] + params.avg_w * (y_hat - y_avg[off_y]);
}
