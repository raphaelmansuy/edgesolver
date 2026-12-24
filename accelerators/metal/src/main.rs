#[cfg(target_os = "macos")]
fn main() -> Result<(), String> {
    use kortral::{median::Graph, mps};
    use std::{
        env, fs,
        time::{Duration, Instant},
    };
    let mut args = env::args().skip(1);
    let first = args.next().ok_or(
        "usage: kortral-metal GRAPH [REPEATS] | kortral-metal lp MODEL.mps [TOL] [SECONDS] | kortral-metal maxcut GRAPH [SECONDS] [REPLICAS]",
    )?;
    if first == "maxcut" {
        let path = args
            .next()
            .ok_or("usage: kortral-metal maxcut GRAPH [SECONDS] [REPLICAS]")?;
        let secs: f64 = args
            .next()
            .map_or(Ok(0.5), |v| v.parse().map_err(|_| "invalid seconds"))?;
        let replicas: usize = args
            .next()
            .map_or(Ok(512), |v| v.parse().map_err(|_| "invalid replicas"))?;
        let src = fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let graph = kortral_metal::ising::MaxCutGraph::parse(&src)?;
        let gpu = kortral_metal::ising::GpuIsingBackend::new()?;
        let sol = gpu.solve_maxcut(&graph, replicas, Duration::from_secs_f64(secs), 1)?;
        let sdp = kortral_metal::sdp::solve_burer_monteiro_sdp(&graph, 180, 1);
        let best_cut = sol.best_cut.max(sdp.gw_primal_cut);
        let gap_pct = if best_cut > 0 && sdp.certified_upper_i64 >= best_cut {
            (sdp.certified_upper_i64 - best_cut) as f64 / sdp.certified_upper_i64 as f64 * 100.0
        } else {
            0.0
        };
        println!(
            "{{\"n\":{},\"edges\":{},\"replicas\":{},\"best_cut\":{},\"sdp_certified_ub\":{},\"certified_gap_pct\":{:.2},\"gw_cut\":{},\"sdp_ms\":{:.2},\"proposals\":{},\"proposals_per_sec\":{:.0},\"replica_swaps\":{},\"icm_cluster_swaps\":{},\"elapsed_ms\":{:.2}}}",
            graph.n,
            graph.edges.len(),
            replicas,
            best_cut,
            sdp.certified_upper_i64,
            gap_pct,
            sdp.gw_primal_cut,
            sdp.elapsed_ms,
            sol.total_proposals,
            sol.total_proposals as f64 / (sol.elapsed_ms / 1000.0).max(1e-6),
            sol.replica_swaps,
            sol.icm_cluster_swaps,
            sol.elapsed_ms,
        );
        return Ok(());
    }
    if first == "lp-bin" {
        use std::io::{Read, Write};
        let tol: f64 = args
            .next()
            .map_or(Ok(1e-5), |v| v.parse().map_err(|_| "invalid tol"))?;
        let secs: f64 = args
            .next()
            .map_or(Ok(20.0), |v| v.parse().map_err(|_| "invalid seconds"))?;
        let mut buf = Vec::new();
        std::io::stdin()
            .read_to_end(&mut buf)
            .map_err(|e| e.to_string())?;
        let mut pos = 0usize;
        let read_u64 = |b: &[u8], p: &mut usize| -> Result<u64, String> {
            if *p + 8 > b.len() {
                return Err("truncated u64".into());
            }
            let v = u64::from_le_bytes(b[*p..*p + 8].try_into().unwrap());
            *p += 8;
            Ok(v)
        };
        let read_f64s = |b: &[u8], p: &mut usize, len: usize| -> Result<Vec<f64>, String> {
            if *p + len * 8 > b.len() {
                return Err("truncated f64s".into());
            }
            let mut out = Vec::with_capacity(len);
            for _ in 0..len {
                out.push(f64::from_le_bytes(b[*p..*p + 8].try_into().unwrap()));
                *p += 8;
            }
            Ok(out)
        };
        let read_u32s = |b: &[u8], p: &mut usize, len: usize| -> Result<Vec<usize>, String> {
            if *p + len * 4 > b.len() {
                return Err("truncated u32s".into());
            }
            let mut out = Vec::with_capacity(len);
            for _ in 0..len {
                out.push(u32::from_le_bytes(b[*p..*p + 4].try_into().unwrap()) as usize);
                *p += 4;
            }
            Ok(out)
        };
        let n = read_u64(&buf, &mut pos)? as usize;
        let m = read_u64(&buf, &mut pos)? as usize;
        let nnz = read_u64(&buf, &mut pos)? as usize;
        let c0 = read_f64s(&buf, &mut pos, 1)?[0];
        let c = read_f64s(&buf, &mut pos, n)?;
        let lx = read_f64s(&buf, &mut pos, n)?;
        let ux = read_f64s(&buf, &mut pos, n)?;
        let lc = read_f64s(&buf, &mut pos, m)?;
        let uc = read_f64s(&buf, &mut pos, m)?;
        let row_ptr = read_u32s(&buf, &mut pos, m + 1)?;
        let col_idx = read_u32s(&buf, &mut pos, nnz)?;
        let row_val = read_f64s(&buf, &mut pos, nnz)?;
        let mut triplets = Vec::with_capacity(nnz);
        for i in 0..m {
            for k in row_ptr[i]..row_ptr[i + 1] {
                triplets.push((i, col_idx[k], row_val[k]));
            }
        }
        let lp = kortral::lp::LinearProgram::from_triplets(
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
        let gpu = kortral_metal::rpdhg::GpuLpBackend::new()?;
        let gsol = gpu.solve_lp(
            &lp,
            tol,
            200_000,
            Some(Instant::now() + Duration::from_secs_f64(secs)),
        )?;
        let status_code: u64 = match gsol.status {
            kortral::lp::LpStatus::Optimal => 1,
            kortral::lp::LpStatus::Infeasible => 2,
            _ => 0,
        };
        let mut out = Vec::with_capacity(16 + (n + m) * 8);
        out.extend_from_slice(&status_code.to_le_bytes());
        out.extend_from_slice(&(gsol.iterations as u64).to_le_bytes());
        for &v in &gsol.x {
            out.extend_from_slice(&v.to_le_bytes());
        }
        for &v in &gsol.y {
            out.extend_from_slice(&v.to_le_bytes());
        }
        std::io::stdout()
            .write_all(&out)
            .map_err(|e| e.to_string())?;
        return Ok(());
    }
    if first == "lp" {
        let path = args
            .next()
            .ok_or("usage: kortral-metal lp MODEL.mps [TOL] [SECONDS]")?;
        let tol: f64 = args
            .next()
            .map_or(Ok(1e-4), |v| v.parse().map_err(|_| "invalid tol"))?;
        let secs: f64 = args
            .next()
            .map_or(Ok(30.0), |v| v.parse().map_err(|_| "invalid seconds"))?;
        let src = fs::read_to_string(&path).map_err(|e| format!("{path}: {e}"))?;
        let parsed = mps::parse(&src)?;
        let t_init = Instant::now();
        let gpu = kortral_metal::rpdhg::GpuLpBackend::new()?;
        let init_ms = t_init.elapsed().as_secs_f64() * 1e3;

        let t_gpu = Instant::now();
        let gsol = gpu.solve_lp(
            &parsed.lp,
            tol,
            200_000,
            Some(Instant::now() + Duration::from_secs_f64(secs)),
        )?;
        let gpu_ms = t_gpu.elapsed().as_secs_f64() * 1e3;

        let t_cpu = Instant::now();
        let csol = parsed.lp.solve_rpdhg(
            None,
            None,
            None,
            tol,
            200_000,
            Some(Instant::now() + Duration::from_secs_f64(secs)),
        );
        let cpu_ms = t_cpu.elapsed().as_secs_f64() * 1e3;

        let sign = if parsed.maximize { -1.0 } else { 1.0 };
        println!(
            "{{\"vars\":{},\"cons\":{},\"nnz\":{},\"init_ms\":{:.2},\"gpu_ms\":{:.2},\"gpu_iters\":{},\"gpu_status\":\"{:?}\",\"gpu_obj\":{:.6},\"gpu_safe_dual\":{:.6},\"cpu_ms\":{:.2},\"cpu_iters\":{},\"cpu_status\":\"{:?}\",\"cpu_obj\":{:.6},\"cpu_safe_dual\":{:.6},\"gpu_speedup\":{:.2}}}",
            parsed.lp.num_vars,
            parsed.lp.num_cons,
            parsed.lp.row_val.len(),
            init_ms,
            gpu_ms,
            gsol.iterations,
            gsol.status,
            sign * gsol.primal_obj,
            sign * gsol.safe_dual_bound,
            cpu_ms,
            csol.iterations,
            csol.status,
            sign * csol.primal_obj,
            sign * csol.safe_dual_bound,
            cpu_ms / gpu_ms.max(1e-6),
        );
        return Ok(());
    }
    let input = fs::read_to_string(&first).map_err(|e| e.to_string())?;
    let repeats: usize = args
        .next()
        .map_or(Ok(1), |v| v.parse().map_err(|_| "invalid repeat count"))?;
    let t = Instant::now();
    let gpu = kortral_metal::Backend::new()?;
    eprintln!("initialization_ms {:.4}", t.elapsed().as_secs_f64() * 1e3);
    eprintln!("trial,cpu_setup_ms,gpu_setup_ms,cpu_search_ms,gpu_graph_search_ms,cost");
    for trial in 0..repeats {
        let measure = |metal: bool| -> Result<_, String> {
            let t = Instant::now();
            let graph = if metal {
                gpu.parse(&input)?
            } else {
                Graph::parse(&input)?
            };
            let setup = t.elapsed().as_secs_f64() * 1e3;
            let t = Instant::now();
            let solution = graph.solve(0, 1)?;
            let search = t.elapsed().as_secs_f64() * 1e3;
            Ok((
                setup,
                search,
                serde_json::to_string(&solution).unwrap(),
                solution.cost,
            ))
        };
        let (cpu, acc) = if trial % 2 == 0 {
            (measure(false)?, measure(true)?)
        } else {
            let acc = measure(true)?;
            (measure(false)?, acc)
        };
        if cpu.2 != acc.2 {
            return Err("CPU/GPU result mismatch".into());
        }
        eprintln!(
            "{trial},{:.4},{:.4},{:.4},{:.4},{}",
            cpu.0, acc.0, cpu.1, acc.1, cpu.3
        );
        if trial == 0 {
            println!("{}", acc.2)
        }
    }
    Ok(())
}
#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("Metal requires macOS");
    std::process::exit(1)
}
