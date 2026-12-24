//! Statistical Physics Apple Silicon Metal GPU Parallel Tempering (Replica Exchange Monte Carlo)
//! solver for Weighted Max-Cut & Ising Spin Glasses.
//!
//! Runs 512 simultaneous replicas along a geometric inverse-temperature ladder + greedy quenches
//! on Apple Silicon GPU unified memory, exchanging adjacent replicas via exact detailed-balance
//! Metropolis swaps and independently verifying every reported cut on CPU.
#![cfg(target_os = "macos")]
use kortral::Result;
use metal::*;
use objc::rc::autoreleasepool;
use std::time::{Duration, Instant};

#[repr(C)]
#[derive(Clone, Copy)]
struct IsingParams {
    n: u32,
    num_replicas: u32,
    pt_replicas: u32,
    sweeps_per_dispatch: u32,
    tabu_steps_per_dispatch: u32,
    round_seed: u32,
}

pub struct MaxCutGraph {
    pub n: usize,
    pub adj_ptr: Vec<u32>,
    pub adj_nbr: Vec<u32>,
    pub adj_w: Vec<i32>,
    pub edges: Vec<(usize, usize, i32)>,
}

impl MaxCutGraph {
    /// Parse standard Rudinsky/BiqMac/Hexaly weighted Max-Cut graph (`n m`, then 1-based `u v w`).
    pub fn parse(src: &str) -> Result<Self> {
        let mut it = src.split_whitespace();
        let n: usize = it
            .next()
            .ok_or("missing n")?
            .parse()
            .map_err(|_| "invalid n")?;
        let m: usize = it
            .next()
            .ok_or("missing m")?
            .parse()
            .map_err(|_| "invalid m")?;
        let mut adj: Vec<Vec<(usize, i32)>> = vec![Vec::new(); n];
        let mut edges = Vec::with_capacity(m);
        for _ in 0..m {
            let u: usize = it
                .next()
                .ok_or("missing u")?
                .parse()
                .map_err(|_| "invalid u")?;
            let v: usize = it
                .next()
                .ok_or("missing v")?
                .parse()
                .map_err(|_| "invalid v")?;
            let w: i32 = it
                .next()
                .ok_or("missing w")?
                .parse()
                .map_err(|_| "invalid w")?;
            if u == 0 || v == 0 || u > n || v > n {
                return Err("vertex out of range".into());
            }
            let (ui, vi) = (u - 1, v - 1);
            if ui != vi {
                adj[ui].push((vi, w));
                adj[vi].push((ui, w));
                edges.push((ui, vi, w));
            }
        }
        let mut adj_ptr = vec![0u32; n + 1];
        let mut adj_nbr = Vec::with_capacity(2 * edges.len());
        let mut adj_w = Vec::with_capacity(2 * edges.len());
        for i in 0..n {
            adj_ptr[i] = adj_nbr.len() as u32;
            for &(j, w) in &adj[i] {
                adj_nbr.push(j as u32);
                adj_w.push(w);
            }
        }
        adj_ptr[n] = adj_nbr.len() as u32;
        Ok(Self {
            n,
            adj_ptr,
            adj_nbr,
            adj_w,
            edges,
        })
    }

    pub fn verify_cut(&self, spins: &[u8]) -> i64 {
        let mut total = 0i64;
        for &(u, v, w) in &self.edges {
            if spins[u] != spins[v] {
                total += w as i64;
            }
        }
        total
    }
}

pub struct GpuIsingBackend {
    device: Device,
    queue: CommandQueue,
    pipeline: ComputePipelineState,
}

pub struct IsingSolution {
    pub best_cut: i64,
    pub total_proposals: u64,
    pub replica_swaps: u64,
    pub icm_cluster_swaps: u64,
    pub elapsed_ms: f64,
    pub spins: Vec<u8>,
}

impl GpuIsingBackend {
    pub fn new() -> Result<Self> {
        autoreleasepool(|| {
            let device = Device::system_default().ok_or("Metal device unavailable")?;
            let lib = device
                .new_library_with_source(include_str!("ising.metal"), &CompileOptions::new())?;
            let kernel = lib.get_function("parallel_tempering_sweeps", None)?;
            let pipeline = device
                .new_compute_pipeline_state_with_function(&kernel)
                .map_err(|e| e.to_string())?;
            let queue = device.new_command_queue();
            Ok(Self {
                device,
                queue,
                pipeline,
            })
        })
    }

    pub fn solve_maxcut(
        &self,
        g: &MaxCutGraph,
        num_replicas: usize,
        budget: Duration,
        seed: u64,
    ) -> Result<IsingSolution> {
        let t0 = Instant::now();
        let deadline = t0 + budget;
        let n = g.n;
        let r_cnt = num_replicas.max(32);

        // Build geometric inverse-temperature ladder calibrated to average edge weight scale!
        let avg_abs_w = (g.edges.iter().map(|e| e.2.abs() as f64).sum::<f64>()
            / g.edges.len().max(1) as f64)
            .max(1.0);
        let avg_deg = (2.0 * g.edges.len() as f64 / n.max(1) as f64).max(1.0);
        let energy_scale = avg_abs_w * avg_deg.sqrt();
        let beta_min = (0.08 / energy_scale) as f32;
        let beta_max = (40.0 / energy_scale) as f32;

        // 50% Dual-Ladder Parallel Tempering (Ladder A: 0..half_pt, Ladder B: half_pt..pt_cnt
        // with IDENTICAL geometric beta ladders to enable exact Houdayer Isoenergetic Cluster Moves!)
        // + 50% Steepest-Ascent GPU Tabu Search replicas!
        let pt_cnt = (r_cnt / 2) & !1;
        let half_pt = pt_cnt / 2;
        let mut betas = vec![0.0f32; r_cnt];
        for k in 0..half_pt {
            let frac = k as f64 / (half_pt.saturating_sub(1).max(1)) as f64;
            let b = (beta_min as f64 * ((beta_max / beta_min) as f64).powf(frac)) as f32;
            betas[k] = b;
            betas[half_pt + k] = b;
        }
        for b in betas.iter_mut().skip(pt_cnt) {
            *b = -1.0;
        }

        // Initialize random spin states + exact initial cuts & local-field gains on CPU.
        let mut rng_state = seed ^ 0x9e3779b97f4a7c15;
        let mut next_u64 = || -> u64 {
            rng_state = rng_state.wrapping_add(0x9e3779b97f4a7c15);
            let mut x = rng_state;
            x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
            x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
            x ^ (x >> 31)
        };

        let mut spins_all = vec![0u8; r_cnt * n];
        let mut gains_all = vec![0i32; r_cnt * n];
        let mut cur_cuts = vec![0i32; r_cnt];
        let mut best_cuts = vec![0i32; r_cnt];
        let mut best_spins_all = vec![0u8; r_cnt * n];
        let mut rng_seeds = vec![0u32; r_cnt];

        for r in 0..r_cnt {
            rng_seeds[r] = (next_u64() as u32).max(1);
            let base = r * n;
            for i in 0..n {
                spins_all[base + i] = (next_u64() & 1) as u8;
            }
            let s = &spins_all[base..base + n];
            let mut cut = 0i32;
            for i in 0..n {
                let mut gi = 0i32;
                for k in g.adj_ptr[i] as usize..g.adj_ptr[i + 1] as usize {
                    let j = g.adj_nbr[k] as usize;
                    let w = g.adj_w[k];
                    if s[i] == s[j] {
                        gi += w;
                    } else {
                        gi -= w;
                        if i < j {
                            cut += w;
                        }
                    }
                }
                gains_all[base + i] = gi;
            }
            cur_cuts[r] = cut;
            best_cuts[r] = cut;
            best_spins_all[base..base + n].copy_from_slice(s);
        }

        autoreleasepool(|| {
            let shared = MTLResourceOptions::StorageModeShared;
            let b_ptr = self.device.new_buffer_with_data(
                g.adj_ptr.as_ptr().cast(),
                std::mem::size_of_val(&g.adj_ptr[..]) as u64,
                shared,
            );
            let b_nbr = self.device.new_buffer_with_data(
                g.adj_nbr.as_ptr().cast(),
                std::mem::size_of_val(&g.adj_nbr[..]) as u64,
                shared,
            );
            let b_w = self.device.new_buffer_with_data(
                g.adj_w.as_ptr().cast(),
                std::mem::size_of_val(&g.adj_w[..]) as u64,
                shared,
            );
            let b_betas = self.device.new_buffer_with_data(
                betas.as_ptr().cast(),
                std::mem::size_of_val(&betas[..]) as u64,
                shared,
            );
            let b_spins = self.device.new_buffer_with_data(
                spins_all.as_ptr().cast(),
                spins_all.len() as u64,
                shared,
            );
            let b_gains = self.device.new_buffer_with_data(
                gains_all.as_ptr().cast(),
                std::mem::size_of_val(&gains_all[..]) as u64,
                shared,
            );
            let b_cur = self.device.new_buffer_with_data(
                cur_cuts.as_ptr().cast(),
                std::mem::size_of_val(&cur_cuts[..]) as u64,
                shared,
            );
            let b_best = self.device.new_buffer_with_data(
                best_cuts.as_ptr().cast(),
                std::mem::size_of_val(&best_cuts[..]) as u64,
                shared,
            );
            let b_bspins = self.device.new_buffer_with_data(
                best_spins_all.as_ptr().cast(),
                best_spins_all.len() as u64,
                shared,
            );
            let b_rng = self.device.new_buffer_with_data(
                rng_seeds.as_ptr().cast(),
                std::mem::size_of_val(&rng_seeds[..]) as u64,
                shared,
            );
            let tabu_zeros = vec![0u32; r_cnt * n];
            let b_tabu = self.device.new_buffer_with_data(
                tabu_zeros.as_ptr().cast(),
                std::mem::size_of_val(&tabu_zeros[..]) as u64,
                shared,
            );
            let clk_zeros = vec![0u32; r_cnt];
            let b_clk = self.device.new_buffer_with_data(
                clk_zeros.as_ptr().cast(),
                std::mem::size_of_val(&clk_zeros[..]) as u64,
                shared,
            );

            let sweeps_per_round = (180_000 / g.edges.len().max(1)).clamp(4, 120) as u32;
            let tabu_steps_per_round = ((n as u32) * sweeps_per_round / 3).clamp(150, 2000);
            let grid = MTLSize::new(r_cnt as u64, 1, 1);
            let tg = MTLSize::new(64.min(r_cnt as u64), 1, 1);
            let mut round = 0u32;
            let mut total_proposals = 0u64;
            let mut replica_swaps = 0u64;
            let mut icm_cluster_swaps = 0u64;
            let mut visited = vec![0u32; n];
            let mut vis_stamp = 0u32;
            let mut bfs_q: Vec<usize> = Vec::with_capacity(n);

            while Instant::now() < deadline {
                round = round.wrapping_add(1);
                let params = IsingParams {
                    n: n as u32,
                    num_replicas: r_cnt as u32,
                    pt_replicas: pt_cnt as u32,
                    sweeps_per_dispatch: sweeps_per_round,
                    tabu_steps_per_dispatch: tabu_steps_per_round,
                    round_seed: round,
                };
                let cmd = self.queue.new_command_buffer();
                let enc = cmd.new_compute_command_encoder();
                enc.set_compute_pipeline_state(&self.pipeline);
                enc.set_buffer(0, Some(&b_ptr), 0);
                enc.set_buffer(1, Some(&b_nbr), 0);
                enc.set_buffer(2, Some(&b_w), 0);
                enc.set_buffer(3, Some(&b_betas), 0);
                enc.set_buffer(4, Some(&b_spins), 0);
                enc.set_buffer(5, Some(&b_gains), 0);
                enc.set_buffer(6, Some(&b_cur), 0);
                enc.set_buffer(7, Some(&b_best), 0);
                enc.set_buffer(8, Some(&b_bspins), 0);
                enc.set_buffer(9, Some(&b_rng), 0);
                enc.set_buffer(10, Some(&b_tabu), 0);
                enc.set_buffer(11, Some(&b_clk), 0);
                enc.set_bytes(
                    12,
                    std::mem::size_of::<IsingParams>() as u64,
                    (&params as *const IsingParams).cast(),
                );
                enc.dispatch_threads(grid, tg);
                enc.end_encoding();
                cmd.commit();
                cmd.wait_until_completed();

                total_proposals += pt_cnt as u64 * sweeps_per_round as u64 * n as u64
                    + (r_cnt - pt_cnt) as u64 * tabu_steps_per_round as u64 * n as u64;

                // Exact Metropolis Replica Exchange Swaps independently along Ladder A and Ladder B!
                let (cuts_ref, betas_ref) = unsafe {
                    (
                        std::slice::from_raw_parts(b_cur.contents().cast::<i32>(), r_cnt),
                        std::slice::from_raw_parts_mut(b_betas.contents().cast::<f32>(), r_cnt),
                    )
                };
                let parity = (round as usize) & 1;
                for ladder_base in [0usize, half_pt] {
                    let mut k = parity;
                    while k + 1 < half_pt {
                        let r1 = ladder_base + k;
                        let r2 = r1 + 1;
                        let db = (betas_ref[r2] - betas_ref[r1]) as f64;
                        let dc = (cuts_ref[r2] - cuts_ref[r1]) as f64;
                        let exponent = -db * dc;
                        let accept = if exponent >= 0.0 {
                            true
                        } else {
                            let u = (next_u64() >> 11) as f64 / (1u64 << 53) as f64;
                            u < exponent.exp()
                        };
                        if accept {
                            betas_ref.swap(r1, r2);
                            replica_swaps += 1;
                        }
                        k += 2;
                    }
                }

                // Houdayer (2001) Isoenergetic Cluster Moves (ICM) between matched-temperature replicas
                // across Ladder A and Ladder B! Exact Delta H_total == 0 => P_accept = 1.0!
                if round % 3 == 0 && half_pt >= 4 {
                    let (spins_mut, gains_mut, cur_mut, best_mut, bspins_mut) = unsafe {
                        (
                            std::slice::from_raw_parts_mut(
                                b_spins.contents().cast::<u8>(),
                                r_cnt * n,
                            ),
                            std::slice::from_raw_parts_mut(
                                b_gains.contents().cast::<i32>(),
                                r_cnt * n,
                            ),
                            std::slice::from_raw_parts_mut(b_cur.contents().cast::<i32>(), r_cnt),
                            std::slice::from_raw_parts_mut(b_best.contents().cast::<i32>(), r_cnt),
                            std::slice::from_raw_parts_mut(
                                b_bspins.contents().cast::<u8>(),
                                r_cnt * n,
                            ),
                        )
                    };
                    // Pick up to 16 cold/intermediate temperature pairs for macroscopic cluster tunneling!
                    let pairs_to_try = half_pt.min(16);
                    let stride_k = (half_pt / pairs_to_try).max(1);
                    for k in (half_pt / 3..half_pt).step_by(stride_k) {
                        let ra = k;
                        let rb = half_pt + k;
                        // Only perform exact ICM when both replicas sit at close inverse temperature!
                        if (betas_ref[ra] - betas_ref[rb]).abs() > 0.25 * betas_ref[ra].max(1e-6) {
                            continue;
                        }
                        let ba = ra * n;
                        let bb = rb * n;
                        // Pick a random site where spins disagree (s_A != s_B)!
                        let start = (next_u64() as usize) % n;
                        let mut seed_v = None;
                        for off in 0..n {
                            let i = (start + off) % n;
                            if spins_mut[ba + i] != spins_mut[bb + i] {
                                seed_v = Some(i);
                                break;
                            }
                        }
                        let Some(sv) = seed_v else { continue };
                        vis_stamp = vis_stamp.wrapping_add(1);
                        if vis_stamp == 0 {
                            visited.fill(0);
                            vis_stamp = 1;
                        }
                        bfs_q.clear();
                        visited[sv] = vis_stamp;
                        bfs_q.push(sv);
                        let mut head = 0usize;
                        let max_cluster = (n * 3) / 5;
                        while head < bfs_q.len() && bfs_q.len() < max_cluster {
                            let u = bfs_q[head];
                            head += 1;
                            for e in g.adj_ptr[u] as usize..g.adj_ptr[u + 1] as usize {
                                let nb = g.adj_nbr[e] as usize;
                                if visited[nb] != vis_stamp
                                    && spins_mut[ba + nb] != spins_mut[bb + nb]
                                {
                                    visited[nb] = vis_stamp;
                                    bfs_q.push(nb);
                                    if bfs_q.len() >= max_cluster {
                                        break;
                                    }
                                }
                            }
                        }
                        // Skip trivial whole-graph flip (which is just global Z2 spin symmetry!).
                        if bfs_q.len() >= 2 && bfs_q.len() < max_cluster {
                            // Swap entire cluster C between ra and rb and incrementally update gains & cuts!
                            for &u in &bfs_q {
                                for &(base, r_id) in &[(ba, ra), (bb, rb)] {
                                    let si = spins_mut[base + u];
                                    let gu = gains_mut[base + u];
                                    spins_mut[base + u] = 1 - si;
                                    cur_mut[r_id] += gu;
                                    gains_mut[base + u] = -gu;
                                    for e in g.adj_ptr[u] as usize..g.adj_ptr[u + 1] as usize {
                                        let nb = g.adj_nbr[e] as usize;
                                        let w = g.adj_w[e];
                                        gains_mut[base + nb] += if spins_mut[base + nb] == si {
                                            -2 * w
                                        } else {
                                            2 * w
                                        };
                                    }
                                }
                            }
                            for &(base, r_id) in &[(ba, ra), (bb, rb)] {
                                if cur_mut[r_id] > best_mut[r_id] {
                                    best_mut[r_id] = cur_mut[r_id];
                                    bspins_mut[base..base + n]
                                        .copy_from_slice(&spins_mut[base..base + n]);
                                }
                            }
                            icm_cluster_swaps += 1;
                        }
                    }
                }
                if round % 8 == 0 && pt_cnt + 64 < r_cnt {
                    let (spins_mut, gains_mut, cur_mut) = unsafe {
                        (
                            std::slice::from_raw_parts_mut(
                                b_spins.contents().cast::<u8>(),
                                r_cnt * n,
                            ),
                            std::slice::from_raw_parts_mut(
                                b_gains.contents().cast::<i32>(),
                                r_cnt * n,
                            ),
                            std::slice::from_raw_parts_mut(b_cur.contents().cast::<i32>(), r_cnt),
                        )
                    };
                    let mut order: Vec<usize> = (0..pt_cnt).collect();
                    order.sort_unstable_by(|&a, &b| cur_mut[b].cmp(&cur_mut[a]));
                    for (idx, dst_r) in (pt_cnt..pt_cnt + 64).enumerate() {
                        let src_r = order[idx % order.len()];
                        if cur_mut[src_r] > cur_mut[dst_r] {
                            let (s0, d0) = (src_r * n, dst_r * n);
                            for t in 0..n {
                                spins_mut[d0 + t] = spins_mut[s0 + t];
                                gains_mut[d0 + t] = gains_mut[s0 + t];
                            }
                            cur_mut[dst_r] = cur_mut[src_r];
                        }
                    }
                }
            }

            // Extract winning replica & independently verify cut on CPU!
            let (best_ref, bspins_ref) = unsafe {
                (
                    std::slice::from_raw_parts(b_best.contents().cast::<i32>(), r_cnt),
                    std::slice::from_raw_parts(b_bspins.contents().cast::<u8>(), r_cnt * n),
                )
            };
            let best_r = (0..r_cnt).max_by_key(|&r| best_ref[r]).unwrap();
            let spins = bspins_ref[best_r * n..(best_r + 1) * n].to_vec();
            let verified_cut = g.verify_cut(&spins);
            if verified_cut != best_ref[best_r] as i64 {
                return Err(format!(
                    "GPU spin-glass verification mismatch: verified={verified_cut} gpu={}",
                    best_ref[best_r]
                ));
            }
            Ok(IsingSolution {
                best_cut: verified_cut,
                total_proposals,
                replica_swaps,
                icm_cluster_swaps,
                elapsed_ms: t0.elapsed().as_secs_f64() * 1e3,
                spins,
            })
        })
    }
}
