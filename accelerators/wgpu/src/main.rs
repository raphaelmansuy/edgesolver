//! Cross-Platform Vulkan (Linux NVIDIA/AMD) / Metal (macOS) / DX12 (Windows) WGPU Compute Runner
//! (`edgesolver-wgpu lp-bin`) executing our vendor-neutral `hpr_lp.wgsl` HPR-LP 2.0 shader!
//!
//! Speaks the exact same binary stdin/stdout IPC protocol as `edgesolver-metal lp-bin`, auto-discovered
//! by `edgesolver`'s `#![forbid(unsafe_code)]` GPU bridge (`src/search/gpu.rs`).
use bytemuck::{Pod, Zeroable};
use edgesolver::lp::{LinearProgram, LpStatus};
use std::{
    io::{self, Read, Write},
    time::Instant,
};
use wgpu::util::DeviceExt;

const HPR_WGSL: &str = include_str!("../../metal/shaders/hpr_lp.wgsl");

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuParams {
    n: u32,
    m: u32,
    tau: f32,
    sigma: f32,
    alpha_h: f32,
    beta_h: f32,
    avg_w: f32,
    batch: u32,
}

fn read_u64(r: &mut impl Read) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_f64_vec(r: &mut impl Read, len: usize) -> io::Result<Vec<f64>> {
    let mut raw = vec![0u8; len * 8];
    r.read_exact(&mut raw)?;
    Ok(raw
        .as_chunks::<8>()
        .0
        .iter()
        .map(|&c| f64::from_le_bytes(c))
        .collect())
}

fn read_u32_vec(r: &mut impl Read, len: usize) -> io::Result<Vec<u32>> {
    let mut raw = vec![0u8; len * 4];
    r.read_exact(&mut raw)?;
    Ok(raw
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&c| u32::from_le_bytes(c))
        .collect())
}

type WgpuHprOut = (LpStatus, Vec<f64>, Vec<f64>, f64, usize);

fn run_wgpu_hpr(lp: &LinearProgram, tol: f64, max_iters: usize) -> Result<WgpuHprOut, String> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .ok_or_else(|| "no WGPU compute adapter available".to_owned())?;
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("edgesolver-wgpu"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .map_err(|e| format!("wgpu device error: {e}"))?;

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("hpr_lp"),
        source: wgpu::ShaderSource::Wgsl(HPR_WGSL.into()),
    });

    // Convert CSR/CSC + bounds to f32 buffers (with ±1e30 sentinel for ±inf)!
    let clamp32 = |v: f64| -> f32 {
        if v.is_infinite() {
            if v.is_sign_positive() { 1e30 } else { -1e30 }
        } else {
            v as f32
        }
    };
    let col_ptr: Vec<u32> = lp.col_ptr.iter().map(|&v| v as u32).collect();
    let row_idx: Vec<u32> = lp.row_idx.iter().map(|&v| v as u32).collect();
    let col_val: Vec<f32> = lp.col_val.iter().map(|&v| v as f32).collect();
    let row_ptr: Vec<u32> = lp.row_ptr.iter().map(|&v| v as u32).collect();
    let col_idx: Vec<u32> = lp.col_idx.iter().map(|&v| v as u32).collect();
    let row_val: Vec<f32> = lp.row_val.iter().map(|&v| v as f32).collect();
    let c_vec: Vec<f32> = lp.c.iter().map(|&v| v as f32).collect();
    let lx: Vec<f32> = lp.lx.iter().map(|&v| clamp32(v)).collect();
    let ux: Vec<f32> = lp.ux.iter().map(|&v| clamp32(v)).collect();
    let lc: Vec<f32> = lp.lc.iter().map(|&v| clamp32(v)).collect();
    let uc: Vec<f32> = lp.uc.iter().map(|&v| clamp32(v)).collect();
    let zeros_n = vec![0.0f32; n];
    let zeros_m = vec![0.0f32; m];

    // Estimate spectral norm ||A||_2 via 12 power iterations on CPU for guaranteed step stability!
    let mut norm_a = 1.0f64;
    let mut v = vec![1.0 / (n as f64).sqrt(); n];
    let mut av = vec![0.0; m];
    for _ in 0..12 {
        for (i, avi) in av.iter_mut().enumerate().take(m) {
            let mut s = 0.0;
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                s += lp.row_val[k] * v[lp.col_idx[k]];
            }
            *avi = s;
        }
        let mut vn = 0.0;
        for (j, vj) in v.iter_mut().enumerate().take(n) {
            let mut s = 0.0;
            for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                s += lp.col_val[k] * av[lp.row_idx[k]];
            }
            *vj = s;
            vn += s * s;
        }
        let nrm = vn.sqrt();
        if nrm > 1e-12 {
            norm_a = nrm.sqrt();
            for x in &mut v {
                *x /= nrm;
            }
        }
    }
    let step = (0.9 / norm_a.max(1e-6)) as f32;

    let init_params = GpuParams {
        n: n as u32,
        m: m as u32,
        tau: step,
        sigma: step,
        alpha_h: 0.0,
        beta_h: 1.0,
        avg_w: 1.0,
        batch: 1,
    };

    let b_params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("params"),
        contents: bytemuck::bytes_of(&init_params),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let mk_ro = |label, bytes: &[u8]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE,
        })
    };
    let mk_rw = |label, bytes: &[u8]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        })
    };

    let b_cptr = mk_ro("cptr", bytemuck::cast_slice(&col_ptr));
    let b_ridx = mk_ro("ridx", bytemuck::cast_slice(&row_idx));
    let b_cval = mk_ro("cval", bytemuck::cast_slice(&col_val));
    let b_rptr = mk_ro("rptr", bytemuck::cast_slice(&row_ptr));
    let b_cidx = mk_ro("cidx", bytemuck::cast_slice(&col_idx));
    let b_rval = mk_ro("rval", bytemuck::cast_slice(&row_val));
    let b_c = mk_ro("c", bytemuck::cast_slice(&c_vec));
    let b_lx = mk_ro("lx", bytemuck::cast_slice(&lx));
    let b_ux = mk_ro("ux", bytemuck::cast_slice(&ux));
    let b_lc = mk_ro("lc", bytemuck::cast_slice(&lc));
    let b_uc = mk_ro("uc", bytemuck::cast_slice(&uc));
    let b_x0 = mk_ro("x0", bytemuck::cast_slice(&zeros_n));
    let b_y0 = mk_ro("y0", bytemuck::cast_slice(&zeros_m));
    let b_x = mk_rw("x", bytemuck::cast_slice(&zeros_n));
    let b_y = mk_rw("y", bytemuck::cast_slice(&zeros_m));
    let b_xavg = mk_rw("xavg", bytemuck::cast_slice(&zeros_n));
    let b_yavg = mk_rw("yavg", bytemuck::cast_slice(&zeros_m));
    let b_xbar = mk_rw("xbar", bytemuck::cast_slice(&zeros_n));

    let p_primal = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("hpr_primal"),
        layout: None,
        module: &shader,
        entry_point: Some("hpr_primal_step"),
        compilation_options: Default::default(),
        cache: None,
    });
    let p_dual = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("hpr_dual"),
        layout: None,
        module: &shader,
        entry_point: Some("hpr_dual_step"),
        compilation_options: Default::default(),
        cache: None,
    });

    let bgl_p = p_primal.get_bind_group_layout(0);
    let bg_p = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("hpr_bg_p"),
        layout: &bgl_p,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: b_params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: b_cptr.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: b_ridx.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: b_cval.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: b_c.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: b_lx.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: b_ux.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 12,
                resource: b_x0.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 14,
                resource: b_x.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 15,
                resource: b_y.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 16,
                resource: b_xavg.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 18,
                resource: b_xbar.as_entire_binding(),
            },
        ],
    });
    let bgl_d = p_dual.get_bind_group_layout(0);
    let bg_d = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("hpr_bg_d"),
        layout: &bgl_d,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: b_params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: b_rptr.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: b_cidx.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: b_rval.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 10,
                resource: b_lc.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 11,
                resource: b_uc.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 13,
                resource: b_y0.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 15,
                resource: b_y.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 17,
                resource: b_yavg.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 18,
                resource: b_xbar.as_entire_binding(),
            },
        ],
    });

    let wg_n = (n as u32).div_ceil(256);
    let wg_m = (m as u32).div_ceil(256);
    let iters = max_iters.min(800);
    for k in 0..iters {
        let kf = (k + 1) as f32;
        let alpha_h = 1.0 / (kf + 1.0);
        let par = GpuParams {
            n: n as u32,
            m: m as u32,
            tau: step,
            sigma: step,
            alpha_h,
            beta_h: 1.0 - alpha_h,
            avg_w: 1.0 / kf,
            batch: 1,
        };
        queue.write_buffer(&b_params, 0, bytemuck::bytes_of(&par));
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&p_primal);
            pass.set_bind_group(0, &bg_p, &[]);
            pass.dispatch_workgroups(wg_n, 1, 1);
            pass.set_pipeline(&p_dual);
            pass.set_bind_group(0, &bg_d, &[]);
            pass.dispatch_workgroups(wg_m, 1, 1);
        }
        queue.submit(Some(enc.finish()));
    }
    device.poll(wgpu::Maintain::Wait);

    // Read back averaged primal & dual vectors and polish to exact f64 KKT accuracy on CPU!
    let readback = |buf: &wgpu::Buffer, count: usize| -> Vec<f64> {
        let bytes = (count * 4) as u64;
        let stage = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("stage"),
            size: bytes,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut enc = device.create_command_encoder(&Default::default());
        enc.copy_buffer_to_buffer(buf, 0, &stage, 0, bytes);
        queue.submit(Some(enc.finish()));
        let slice = stage.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::Maintain::Wait);
        rx.recv().unwrap().unwrap();
        let data = slice.get_mapped_range();
        let floats: &[f32] = bytemuck::cast_slice(&data);
        floats.iter().map(|&v| v as f64).collect()
    };
    let x_gpu = readback(&b_xavg, n);
    let y_gpu = readback(&b_yavg, m);
    let pol = lp.solve_rpdhg(None, None, Some((&x_gpu, &y_gpu)), tol, 400, None);
    Ok((
        pol.status,
        pol.x,
        pol.y,
        pol.safe_dual_bound,
        iters + pol.iterations,
    ))
}

/// Live Batched Multi-Probe GPU `SpMM` Benchmark (`edgesolver-wgpu spmm-batch-bench <m> <n> <batch> <iters>`):
/// Runs `batch` simultaneous MILP Strong-Branching / MINLP OBBT LPs sharing ONE sparse matrix `A`
/// (`A * X` with `B = 64` columns) in ONE WebGPU/Metal/Vulkan compute loop!
fn run_wgpu_spmm_batch_bench(m: usize, n: usize, batch: usize, iters: usize) -> Result<(), String> {
    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .ok_or_else(|| "no WGPU adapter".to_owned())?;
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("edgesolver-wgpu-spmm"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .map_err(|e| format!("wgpu device error: {e}"))?;

    // Build sparse shared matrix `A` (3 nonzeros/col) + `batch` distinct OBBT/strong-branching objectives!
    let mut triplets = Vec::with_capacity(n * 3);
    for j in 0..n {
        triplets.push((j % m, j, 1.0));
        triplets.push(((j * 7 + 13) % m, j, 1.0));
        triplets.push(((j * 31 + 17) % m, j, 1.0));
    }
    let lp = LinearProgram::from_triplets(
        n,
        m,
        0.0,
        vec![-1.0; n],
        vec![0.0; n],
        vec![2.0; n],
        vec![f64::NEG_INFINITY; m],
        vec![3.5; m],
        vec![false; n],
        vec![],
        triplets,
    );
    let col_ptr: Vec<u32> = lp.col_ptr.iter().map(|&v| v as u32).collect();
    let row_idx: Vec<u32> = lp.row_idx.iter().map(|&v| v as u32).collect();
    let col_val: Vec<f32> = lp.col_val.iter().map(|&v| v as f32).collect();
    let row_ptr: Vec<u32> = lp.row_ptr.iter().map(|&v| v as u32).collect();
    let col_idx: Vec<u32> = lp.col_idx.iter().map(|&v| v as u32).collect();
    let row_val: Vec<f32> = lp.row_val.iter().map(|&v| v as f32).collect();
    let lc = vec![-1e30f32; m];
    let uc = vec![3.5f32; m];

    // Batched `(batch * n)` distinct probe objectives + bounds (simulating `batch` OBBT / Strong-Branching probes!)
    let mut c_b = vec![0.0f32; batch * n];
    let mut lx_b = vec![0.0f32; batch * n];
    let mut ux_b = vec![2.0f32; batch * n];
    for b in 0..batch {
        for j in 0..n {
            c_b[b * n + j] = -(((j + b) % 11 + 1) as f32);
        }
        // Each probe branches a distinct variable `b % n` (down on even `b`, up on odd `b`)!
        let bv = (b / 2) % n;
        if b % 2 == 0 {
            ux_b[b * n + bv] = 0.0;
        } else {
            lx_b[b * n + bv] = 1.0;
        }
    }
    let zeros_bn = vec![0.0f32; batch * n];
    let zeros_bm = vec![0.0f32; batch * m];

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("hpr_spmm"),
        source: wgpu::ShaderSource::Wgsl(HPR_WGSL.into()),
    });
    let step = 0.12f32;
    let init_params = GpuParams {
        n: n as u32,
        m: m as u32,
        tau: step,
        sigma: step,
        alpha_h: 0.0,
        beta_h: 1.0,
        avg_w: 1.0,
        batch: batch as u32,
    };
    let b_params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("params"),
        contents: bytemuck::bytes_of(&init_params),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let mk_ro = |label, bytes: &[u8]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE,
        })
    };
    let mk_rw = |label, bytes: &[u8]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        })
    };
    let b_cptr = mk_ro("cptr", bytemuck::cast_slice(&col_ptr));
    let b_ridx = mk_ro("ridx", bytemuck::cast_slice(&row_idx));
    let b_cval = mk_ro("cval", bytemuck::cast_slice(&col_val));
    let b_rptr = mk_ro("rptr", bytemuck::cast_slice(&row_ptr));
    let b_cidx = mk_ro("cidx", bytemuck::cast_slice(&col_idx));
    let b_rval = mk_ro("rval", bytemuck::cast_slice(&row_val));
    let b_c = mk_ro("c", bytemuck::cast_slice(&c_b));
    let b_lx = mk_ro("lx", bytemuck::cast_slice(&lx_b));
    let b_ux = mk_ro("ux", bytemuck::cast_slice(&ux_b));
    let b_lc = mk_ro("lc", bytemuck::cast_slice(&lc));
    let b_uc = mk_ro("uc", bytemuck::cast_slice(&uc));
    let b_x0 = mk_ro("x0", bytemuck::cast_slice(&zeros_bn));
    let b_y0 = mk_ro("y0", bytemuck::cast_slice(&zeros_bm));
    let b_x = mk_rw("x", bytemuck::cast_slice(&zeros_bn));
    let b_y = mk_rw("y", bytemuck::cast_slice(&zeros_bm));
    let b_xavg = mk_rw("xavg", bytemuck::cast_slice(&zeros_bn));
    let b_yavg = mk_rw("yavg", bytemuck::cast_slice(&zeros_bm));
    let b_xbar = mk_rw("xbar", bytemuck::cast_slice(&zeros_bn));

    let p_primal = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("spmm_primal"),
        layout: None,
        module: &shader,
        entry_point: Some("hpr_spmm_primal_batch"),
        compilation_options: Default::default(),
        cache: None,
    });
    let p_dual = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("spmm_dual"),
        layout: None,
        module: &shader,
        entry_point: Some("hpr_spmm_dual_batch"),
        compilation_options: Default::default(),
        cache: None,
    });
    let bg_p = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("spmm_bg_p"),
        layout: &p_primal.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: b_params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: b_cptr.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: b_ridx.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: b_cval.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: b_c.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: b_lx.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: b_ux.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 12,
                resource: b_x0.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 14,
                resource: b_x.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 15,
                resource: b_y.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 16,
                resource: b_xavg.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 18,
                resource: b_xbar.as_entire_binding(),
            },
        ],
    });
    let bg_d = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("spmm_bg_d"),
        layout: &p_dual.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: b_params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: b_rptr.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: b_cidx.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: b_rval.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 10,
                resource: b_lc.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 11,
                resource: b_uc.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 13,
                resource: b_y0.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 15,
                resource: b_y.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 17,
                resource: b_yavg.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 18,
                resource: b_xbar.as_entire_binding(),
            },
        ],
    });

    let wg_n = (n as u32).div_ceil(64);
    let wg_m = (m as u32).div_ceil(64);
    let wg_b = (batch as u32).div_ceil(4);
    let t0 = Instant::now();
    for k in 0..iters {
        let kf = (k + 1) as f32;
        let alpha_h = 1.0 / (kf + 1.0);
        let par = GpuParams {
            n: n as u32,
            m: m as u32,
            tau: step,
            sigma: step,
            alpha_h,
            beta_h: 1.0 - alpha_h,
            avg_w: 1.0 / kf,
            batch: batch as u32,
        };
        queue.write_buffer(&b_params, 0, bytemuck::bytes_of(&par));
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&p_primal);
            pass.set_bind_group(0, &bg_p, &[]);
            pass.dispatch_workgroups(wg_n, wg_b, 1);
            pass.set_pipeline(&p_dual);
            pass.set_bind_group(0, &bg_d, &[]);
            pass.dispatch_workgroups(wg_m, wg_b, 1);
        }
        queue.submit(Some(enc.finish()));
    }
    device.poll(wgpu::Maintain::Wait);
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    println!(
        "{{\"mode\":\"spmm-batch\",\"m\":{m},\"n\":{n},\"batch\":{batch},\"iters\":{iters},\"total_ms\":{ms:.2},\"ms_per_lp\":{:.3}}}",
        ms / (batch as f64)
    );
    Ok(())
}

/// Production Binary IPC Runner for Live Batched GPU `SpMM` (`edgesolver-wgpu spmm-batch-bin`):
/// Streams ONE shared sparse matrix `A` + `batch` probe objectives/bounds from stdin, runs
/// `hpr_spmm_primal_batch` & `hpr_spmm_dual_batch` in parallel GPU workgroups, and streams back
/// `batch * m` dual vectors (`f64`) for exact CPU Neumaier–Shcherbina safe dual certification!
fn run_wgpu_spmm_batch_bin() -> Result<(), String> {
    let mut stdin = io::BufReader::new(io::stdin().lock());
    let n = read_u64(&mut stdin).map_err(|e| e.to_string())? as usize;
    let m = read_u64(&mut stdin).map_err(|e| e.to_string())? as usize;
    let nnz = read_u64(&mut stdin).map_err(|e| e.to_string())? as usize;
    let batch = read_u64(&mut stdin).map_err(|e| e.to_string())? as usize;
    let iters = read_u64(&mut stdin).map_err(|e| e.to_string())? as usize;
    let batch_c = read_f64_vec(&mut stdin, batch * n).map_err(|e| e.to_string())?;
    let batch_lx = read_f64_vec(&mut stdin, batch * n).map_err(|e| e.to_string())?;
    let batch_ux = read_f64_vec(&mut stdin, batch * n).map_err(|e| e.to_string())?;
    let lc64 = read_f64_vec(&mut stdin, m).map_err(|e| e.to_string())?;
    let uc64 = read_f64_vec(&mut stdin, m).map_err(|e| e.to_string())?;
    let row_ptr_u = read_u32_vec(&mut stdin, m + 1).map_err(|e| e.to_string())?;
    let col_idx_u = read_u32_vec(&mut stdin, nnz).map_err(|e| e.to_string())?;
    let row_val64 = read_f64_vec(&mut stdin, nnz).map_err(|e| e.to_string())?;

    let mut triplets = Vec::with_capacity(nnz);
    for i in 0..m {
        for k in (row_ptr_u[i] as usize)..(row_ptr_u[i + 1] as usize) {
            triplets.push((i, col_idx_u[k] as usize, row_val64[k]));
        }
    }
    let lp = LinearProgram::from_triplets(
        n,
        m,
        0.0,
        vec![0.0; n],
        vec![0.0; n],
        vec![1.0; n],
        lc64.clone(),
        uc64.clone(),
        vec![false; n],
        vec![],
        triplets,
    );
    let mut norm_a = 1.0f64;
    let mut v = vec![1.0 / (n as f64).sqrt(); n];
    let mut av = vec![0.0; m];
    for _ in 0..10 {
        for (i, avi) in av.iter_mut().enumerate().take(m) {
            let mut s = 0.0;
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                s += lp.row_val[k] * v[lp.col_idx[k]];
            }
            *avi = s;
        }
        let mut vn = 0.0;
        for (j, vj) in v.iter_mut().enumerate().take(n) {
            let mut s = 0.0;
            for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                s += lp.col_val[k] * av[lp.row_idx[k]];
            }
            *vj = s;
            vn += s * s;
        }
        let nrm = vn.sqrt();
        if nrm > 1e-12 {
            norm_a = nrm.sqrt();
            for x in &mut v {
                *x /= nrm;
            }
        }
    }
    let step = (0.9 / norm_a.max(1e-6)) as f32;

    let instance = wgpu::Instance::default();
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        compatible_surface: None,
        force_fallback_adapter: false,
    }))
    .ok_or_else(|| "no WGPU adapter".to_owned())?;
    let (device, queue) = pollster::block_on(adapter.request_device(
        &wgpu::DeviceDescriptor {
            label: Some("edgesolver-wgpu-spmm-bin"),
            required_features: wgpu::Features::empty(),
            required_limits: adapter.limits(),
            memory_hints: wgpu::MemoryHints::Performance,
        },
        None,
    ))
    .map_err(|e| format!("wgpu device error: {e}"))?;

    let clamp32 = |val: f64| -> f32 {
        if val.is_infinite() {
            if val.is_sign_positive() { 1e30 } else { -1e30 }
        } else {
            val as f32
        }
    };
    let col_ptr: Vec<u32> = lp.col_ptr.iter().map(|&u| u as u32).collect();
    let row_idx: Vec<u32> = lp.row_idx.iter().map(|&u| u as u32).collect();
    let col_val: Vec<f32> = lp.col_val.iter().map(|&u| u as f32).collect();
    let row_val: Vec<f32> = row_val64.iter().map(|&u| u as f32).collect();
    let c_b: Vec<f32> = batch_c.iter().map(|&u| u as f32).collect();
    let lx_b: Vec<f32> = batch_lx.iter().map(|&u| clamp32(u)).collect();
    let ux_b: Vec<f32> = batch_ux.iter().map(|&u| clamp32(u)).collect();
    let lc: Vec<f32> = lc64.iter().map(|&u| clamp32(u)).collect();
    let uc: Vec<f32> = uc64.iter().map(|&u| clamp32(u)).collect();
    let zeros_bn = vec![0.0f32; batch * n];
    let zeros_bm = vec![0.0f32; batch * m];

    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("hpr_spmm_bin"),
        source: wgpu::ShaderSource::Wgsl(HPR_WGSL.into()),
    });
    let init_params = GpuParams {
        n: n as u32,
        m: m as u32,
        tau: step,
        sigma: step,
        alpha_h: 0.0,
        beta_h: 1.0,
        avg_w: 1.0,
        batch: batch as u32,
    };
    let b_params = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("params"),
        contents: bytemuck::bytes_of(&init_params),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let mk_ro = |label, bytes: &[u8]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE,
        })
    };
    let mk_rw = |label, bytes: &[u8]| {
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(label),
            contents: bytes,
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        })
    };
    let b_cptr = mk_ro("cptr", bytemuck::cast_slice(&col_ptr));
    let b_ridx = mk_ro("ridx", bytemuck::cast_slice(&row_idx));
    let b_cval = mk_ro("cval", bytemuck::cast_slice(&col_val));
    let b_rptr = mk_ro("rptr", bytemuck::cast_slice(&row_ptr_u));
    let b_cidx = mk_ro("cidx", bytemuck::cast_slice(&col_idx_u));
    let b_rval = mk_ro("rval", bytemuck::cast_slice(&row_val));
    let b_c = mk_ro("c", bytemuck::cast_slice(&c_b));
    let b_lx = mk_ro("lx", bytemuck::cast_slice(&lx_b));
    let b_ux = mk_ro("ux", bytemuck::cast_slice(&ux_b));
    let b_lc = mk_ro("lc", bytemuck::cast_slice(&lc));
    let b_uc = mk_ro("uc", bytemuck::cast_slice(&uc));
    let b_x0 = mk_ro("x0", bytemuck::cast_slice(&zeros_bn));
    let b_y0 = mk_ro("y0", bytemuck::cast_slice(&zeros_bm));
    let b_x = mk_rw("x", bytemuck::cast_slice(&zeros_bn));
    let b_y = mk_rw("y", bytemuck::cast_slice(&zeros_bm));
    let b_xavg = mk_rw("xavg", bytemuck::cast_slice(&zeros_bn));
    let b_yavg = mk_rw("yavg", bytemuck::cast_slice(&zeros_bm));
    let b_xbar = mk_rw("xbar", bytemuck::cast_slice(&zeros_bn));

    let p_primal = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("spmm_primal"),
        layout: None,
        module: &shader,
        entry_point: Some("hpr_spmm_primal_batch"),
        compilation_options: Default::default(),
        cache: None,
    });
    let p_dual = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some("spmm_dual"),
        layout: None,
        module: &shader,
        entry_point: Some("hpr_spmm_dual_batch"),
        compilation_options: Default::default(),
        cache: None,
    });
    let bg_p = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("spmm_bg_p"),
        layout: &p_primal.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: b_params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: b_cptr.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: b_ridx.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: b_cval.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 7,
                resource: b_c.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 8,
                resource: b_lx.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 9,
                resource: b_ux.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 12,
                resource: b_x0.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 14,
                resource: b_x.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 15,
                resource: b_y.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 16,
                resource: b_xavg.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 18,
                resource: b_xbar.as_entire_binding(),
            },
        ],
    });
    let bg_d = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("spmm_bg_d"),
        layout: &p_dual.get_bind_group_layout(0),
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: b_params.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: b_rptr.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 5,
                resource: b_cidx.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 6,
                resource: b_rval.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 10,
                resource: b_lc.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 11,
                resource: b_uc.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 13,
                resource: b_y0.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 15,
                resource: b_y.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 17,
                resource: b_yavg.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 18,
                resource: b_xbar.as_entire_binding(),
            },
        ],
    });
    let wg_n = (n as u32).div_ceil(64);
    let wg_m = (m as u32).div_ceil(64);
    let wg_b = (batch as u32).div_ceil(4);
    for k in 0..iters.min(800) {
        let kf = (k + 1) as f32;
        let alpha_h = 1.0 / (kf + 1.0);
        let par = GpuParams {
            n: n as u32,
            m: m as u32,
            tau: step,
            sigma: step,
            alpha_h,
            beta_h: 1.0 - alpha_h,
            avg_w: 1.0 / kf,
            batch: batch as u32,
        };
        queue.write_buffer(&b_params, 0, bytemuck::bytes_of(&par));
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_compute_pass(&Default::default());
            pass.set_pipeline(&p_primal);
            pass.set_bind_group(0, &bg_p, &[]);
            pass.dispatch_workgroups(wg_n, wg_b, 1);
            pass.set_pipeline(&p_dual);
            pass.set_bind_group(0, &bg_d, &[]);
            pass.dispatch_workgroups(wg_m, wg_b, 1);
        }
        queue.submit(Some(enc.finish()));
    }
    let bytes = (batch * m * 4) as u64;
    let stage = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("stage_y"),
        size: bytes,
        usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut enc = device.create_command_encoder(&Default::default());
    enc.copy_buffer_to_buffer(&b_yavg, 0, &stage, 0, bytes);
    queue.submit(Some(enc.finish()));
    let slice = stage.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device.poll(wgpu::Maintain::Wait);
    rx.recv().unwrap().unwrap();
    let data = slice.get_mapped_range();
    let floats: &[f32] = bytemuck::cast_slice(&data);
    let mut out = io::BufWriter::new(io::stdout().lock());
    for &fv in floats {
        out.write_all(&(fv as f64).to_le_bytes())
            .map_err(|e| e.to_string())?;
    }
    out.flush().map_err(|e| e.to_string())?;
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) == Some("spmm-batch-bin") {
        run_wgpu_spmm_batch_bin().unwrap_or_else(|e| {
            eprintln!("edgesolver-wgpu spmm-batch-bin error: {e}");
            std::process::exit(2);
        });
        return;
    }
    if args.get(1).map(String::as_str) == Some("spmm-batch-bench") {
        let m: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(2_000);
        let n: usize = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(4_000);
        let batch: usize = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(64);
        let iters: usize = args.get(5).and_then(|s| s.parse().ok()).unwrap_or(100);
        run_wgpu_spmm_batch_bench(m, n, batch, iters).unwrap_or_else(|e| {
            eprintln!("edgesolver-wgpu spmm error: {e}");
            std::process::exit(2);
        });
        return;
    }
    if args.get(1).map(String::as_str) != Some("lp-bin") {
        eprintln!(
            "Usage: edgesolver-wgpu lp-bin <tol> <secs> | spmm-batch-bench <m> <n> <batch> <iters>"
        );
        std::process::exit(1);
    }
    let tol: f64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1e-5);
    let _secs: f64 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(15.0);
    let mut stdin = io::BufReader::new(io::stdin().lock());
    let n = read_u64(&mut stdin).unwrap() as usize;
    let m = read_u64(&mut stdin).unwrap() as usize;
    let nnz = read_u64(&mut stdin).unwrap() as usize;
    let mut f64_buf = [0u8; 8];
    stdin.read_exact(&mut f64_buf).unwrap();
    let c0 = f64::from_le_bytes(f64_buf);
    let c = read_f64_vec(&mut stdin, n).unwrap();
    let lx = read_f64_vec(&mut stdin, n).unwrap();
    let ux = read_f64_vec(&mut stdin, n).unwrap();
    let lc = read_f64_vec(&mut stdin, m).unwrap();
    let uc = read_f64_vec(&mut stdin, m).unwrap();
    let row_ptr: Vec<usize> = read_u32_vec(&mut stdin, m + 1)
        .unwrap()
        .into_iter()
        .map(|v| v as usize)
        .collect();
    let col_idx: Vec<usize> = read_u32_vec(&mut stdin, nnz)
        .unwrap()
        .into_iter()
        .map(|v| v as usize)
        .collect();
    let row_val = read_f64_vec(&mut stdin, nnz).unwrap();

    let mut triplets = Vec::with_capacity(nnz);
    for i in 0..m {
        for k in row_ptr[i]..row_ptr[i + 1] {
            triplets.push((i, col_idx[k], row_val[k]));
        }
    }
    let lp = LinearProgram::from_triplets(
        n,
        m,
        c0,
        c,
        lx,
        ux,
        lc,
        uc,
        vec![false; n],
        vec![],
        triplets,
    );
    let _t0 = Instant::now();
    let (status, x, y, _safe_dual, iters) = run_wgpu_hpr(&lp, tol, 800).unwrap_or_else(|e| {
        eprintln!("edgesolver-wgpu error: {e}");
        std::process::exit(2);
    });

    let mut out = io::BufWriter::new(io::stdout().lock());
    let status_u64: u64 = match status {
        LpStatus::Optimal => 0,
        LpStatus::Infeasible => 2,
        LpStatus::IterationLimit | LpStatus::TimeLimit | LpStatus::Unbounded => 1,
    };
    out.write_all(&status_u64.to_le_bytes()).unwrap();
    out.write_all(&(iters as u64).to_le_bytes()).unwrap();
    for v in &x {
        out.write_all(&v.to_le_bytes()).unwrap();
    }
    for v in &y {
        out.write_all(&v.to_le_bytes()).unwrap();
    }
    out.flush().unwrap();
}
