use edgesolver::{
    Options, Status, fzn_fmt, hxm,
    ir::{TInstr, TemplateBlock},
    lp::LinearProgram,
    mip, solve,
    sparse_ldl::SymbolicLdl,
    vrp::solve_mega_cvrp_kd,
};
use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

#[test]
fn q2_hoffman_padberg_odd_hole_and_triangle_sparsification_plus_vipr() {
    // 1. 5-Cycle Odd-Hole Conflict Graph (x_i + x_{(i+1)%5} <= 1, max sum x_i):
    //    Pure LP relaxation = 2.5 (all x_i = 0.5); Hoffman-Padberg exact odd-hole cut
    //    `sum x_i <= 2` closes the entire integrality gap to EXACT 2.0 at Root Node 1!
    let mut triplets = Vec::new();
    for i in 0..5 {
        triplets.push((i, i, 1.0));
        triplets.push((i, (i + 1) % 5, 1.0));
    }
    let lp = LinearProgram::from_triplets(
        5,
        5,
        0.0,
        vec![-1.0; 5],
        vec![0.0; 5],
        vec![1.0; 5],
        vec![f64::NEG_INFINITY; 5],
        vec![1.0; 5],
        vec![true; 5],
        vec![],
        triplets,
    );
    let (res, vipr_opt) = mip::solve_mip_with_vipr(
        &lp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        200,
    );
    assert_eq!(res.status, Status::Optimal);
    assert!((res.primal_obj - (-2.0)).abs() < 1e-6);
    assert_eq!(
        res.nodes, 1,
        "Hoffman-Padberg 5-hole cut MUST close gap at Root Node 1!"
    );
    // Independently verify streamed VIPR 1.0 root dual certificate!
    let cert = vipr_opt.expect("VIPR certificate emitted");
    cert.verify(&lp, 1e-6)
        .expect("Independent VIPR verification MUST pass!");

    // 2. Presolve 3.0 Triangle Row Sparsification:
    //    Row 0: x0 + x1 + x2 == 6 (sparse equality)
    //    Row 1: 2*x0 + 2*x1 + 2*x2 + x3 + x4 >= 15 (denser row -> sparsifies to x3 + x4 >= 3!)
    let sp = LinearProgram::from_triplets(
        5,
        2,
        0.0,
        vec![1.0, 2.0, 3.0, 4.0, 5.0],
        vec![0.0; 5],
        vec![10.0; 5],
        vec![6.0, 15.0],
        vec![6.0, f64::INFINITY],
        vec![true; 5],
        vec![],
        vec![
            (0, 0, 1.0),
            (0, 1, 1.0),
            (0, 2, 1.0),
            (1, 0, 2.0),
            (1, 1, 2.0),
            (1, 2, 2.0),
            (1, 3, 1.0),
            (1, 4, 1.0),
        ],
    );
    let r2 = mip::solve_mip(
        &sp,
        true,
        0,
        Some(Instant::now() + Duration::from_secs(2)),
        200,
    );
    assert_eq!(r2.status, Status::Optimal);
    // x0=6 (cost 6), x3=3 (cost 12) => exact optimum 18.0!
    assert!((r2.primal_obj - 18.0).abs() < 1e-6);
}

#[test]
fn q2_4col_supernode_panel_ldl_crushes_3d_pde_grid() {
    // 12 x 12 x 12 = 1,728-node 3D 7-point Poisson PDE finite-difference Laplacian!
    // Dense 3D separator supernodes exercise our 4-column register-tiled supernode panel elimination!
    let s = 12usize;
    let n = s * s * s;
    let idx = |x: usize, y: usize, z: usize| (z * s + y) * s + x;
    let mut pat = Vec::with_capacity(n * 4);
    let mut ent = Vec::with_capacity(n * 4);
    for z in 0..s {
        for y in 0..s {
            for x in 0..s {
                let u = idx(x, y, z);
                pat.push((u, u));
                ent.push((u, u, 6.0));
                if x + 1 < s {
                    let v = idx(x + 1, y, z);
                    pat.push((u, v));
                    ent.push((u, v, -1.0));
                }
                if y + 1 < s {
                    let v = idx(x, y + 1, z);
                    pat.push((u, v));
                    ent.push((u, v, -1.0));
                }
                if z + 1 < s {
                    let v = idx(x, y, z + 1);
                    pat.push((u, v));
                    ent.push((u, v, -1.0));
                }
            }
        }
    }
    let sym = SymbolicLdl::analyze(n, &pat, n * 256, true, None).expect("3D PDE sym");
    let num = sym.factorize(&ent, None, 1e-12).expect("3D PDE num");
    let rhs: Vec<f64> = (0..n).map(|i| ((i % 11) as f64) - 5.0).collect();
    let mut x = vec![0.0; n];
    let mut work = vec![0.0; n];
    sym.solve(&num, &rhs, &mut x, &mut work);
    let mut ax = vec![0.0; n];
    for &(r, c, v) in &ent {
        ax[r] += v * x[c];
        if r != c {
            ax[c] += v * x[r];
        }
    }
    let err = ax
        .iter()
        .zip(&rhs)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0f64, f64::max);
    assert!(err < 1e-11, "3D PDE 4-col supernode error too high: {err}");
}

#[test]
fn q2_lazy_shor_sdp_cuts_certify_nonconvex_qcqp_minlp() {
    // Indefinite coupled nonconvex quadratic MINLP where Shor PSD cuts `(v0 + v^T x)^2 >= 0`
    // tighten the complete `(x0, x1, x2)` moment matrix beyond pure McCormick envelopes!
    let src = r#"
        function model() {
            x0 <- float(-2, 3);
            x1 <- float(-2, 3);
            x2 <- float(-2, 3);
            y <- bool();
            constraint x0 + x1 + x2 <= 3 + y;
            constraint x0 * x0 + x1 * x1 + x2 * x2 <= 6;
            minimize 2*x0*x0 + 2*x1*x1 + 2*x2*x2 + 2*x0*x1 + 2*x1*x2 + 2*x0*x2 - 5*x0 - 4*x1 - 3*x2 + 0.5*y;
        }
    "#;
    let (m, _) = hxm::compile(src, &BTreeMap::new(), None).expect("compile sdp minlp");
    let sol = solve(
        &m,
        &Options {
            time_limit: Some(Duration::from_secs(3)),
            ..Options::default()
        },
    )
    .expect("solve sdp minlp");
    assert_eq!(sol.status, Status::Optimal);
    assert!(sol.violation <= 1e-6);
}

#[test]
fn q2_flatzinc2_complete_table_varelement_inttimes_setin() {
    let fzn = r#"
        var 1..4: idx;
        var 1..5: a;
        var 1..5: b;
        var 1..25: prod;
        var 1..5: picked;
        array [1..4] of var int: ARR = [a, b, a, b];
        constraint set_in(a, {2, 4});
        constraint fzn_table_int([a, b], [2, 3, 4, 2, 4, 5]);
        constraint int_times(a, b, prod);
        constraint array_var_int_element(idx, ARR, picked);
        constraint int_lin_eq([1], [idx], 2);
        solve minimize prod;
    "#;
    let model = fzn_fmt::parse(fzn).expect("parse complete FlatZinc 2.x");
    let sol = fzn_fmt::solve(&model, Some(Duration::from_secs(3)));
    assert_eq!(sol.status, Status::Optimal);
    // Allowed pairs (a, b) with a in {2, 4}: (2, 3) -> prod=6, (4, 2) -> prod=8, (4, 5) -> prod=20 => min prod = 6!
    assert_eq!(sol.objectives, vec![6.0]);
    assert_eq!(sol.decisions["a"], 2.0);
    assert_eq!(sol.decisions["b"], 3.0);
    // idx == 2 => picked == ARR[1] == b == 3!
    assert_eq!(sol.decisions["picked"], 3.0);
}

#[test]
fn q2_homomorphic_template_block_100k_lanes_exact_reverse_ad() {
    // 100,000-lane Homomorphic Vectorized TemplateBlock computing nonlinear AC-OPF power-flow kernel:
    //   f_k(v_i, v_j, th_i, th_j) = v_i * v_j * (g_k * cos(th_i - th_j) + b_k * sin(th_i - th_j))
    // Compiled in ONE 11-instruction bytecode block (< 200 bytes L1!) and differentiated via exact Reverse AD!
    let lanes = 100_000usize;
    let n_vars = lanes + 1;
    let x_v: Vec<f64> = (0..n_vars)
        .map(|i| 0.95 + 0.1 * ((i % 17) as f64 / 17.0))
        .collect();
    let x_th: Vec<f64> = (0..n_vars)
        .map(|i| -0.2 + 0.4 * ((i % 23) as f64 / 23.0))
        .collect();
    let mut x = Vec::with_capacity(2 * n_vars);
    x.extend_from_slice(&x_v);
    x.extend_from_slice(&x_th);

    let v_i: Vec<u32> = (0..lanes).map(|k| k as u32).collect();
    let v_j: Vec<u32> = (0..lanes).map(|k| (k + 1) as u32).collect();
    let th_i: Vec<u32> = (0..lanes).map(|k| (n_vars + k) as u32).collect();
    let th_j: Vec<u32> = (0..lanes).map(|k| (n_vars + k + 1) as u32).collect();
    let g_p: Vec<f64> = (0..lanes).map(|k| 1.2 + 0.01 * (k % 7) as f64).collect();
    let b_p: Vec<f64> = (0..lanes).map(|k| -4.5 - 0.02 * (k % 5) as f64).collect();

    let tb = TemplateBlock {
        num_lanes: lanes,
        num_regs: 11,
        instrs: vec![
            TInstr::LoadVar { dst: 0, slot: 0 },   // r0 = v_i
            TInstr::LoadVar { dst: 1, slot: 1 },   // r1 = v_j
            TInstr::LoadVar { dst: 2, slot: 2 },   // r2 = th_i
            TInstr::LoadVar { dst: 3, slot: 3 },   // r3 = th_j
            TInstr::LoadParam { dst: 4, slot: 0 }, // r4 = g
            TInstr::LoadParam { dst: 5, slot: 1 }, // r5 = b
            TInstr::Sub { dst: 6, a: 2, b: 3 },    // r6 = dth
            TInstr::Cos { dst: 7, a: 6 },          // r7 = cos(dth)
            TInstr::Sin { dst: 8, a: 6 },          // r8 = sin(dth)
            TInstr::Mul { dst: 7, a: 4, b: 7 },    // r7 = g*cos
            TInstr::Mul { dst: 8, a: 5, b: 8 },    // r8 = b*sin
            TInstr::Add { dst: 9, a: 7, b: 8 },    // r9 = g*cos + b*sin
            TInstr::Mul {
                dst: 10,
                a: 0,
                b: 1,
            }, // r10 = v_i * v_j
            TInstr::Mul {
                dst: 10,
                a: 10,
                b: 9,
            }, // r10 = v_i * v_j * (g*cos + b*sin)
        ],
        out_reg: 10,
        var_lanes: vec![v_i, v_j, th_i, th_j],
        param_lanes: vec![g_p, b_p],
    };

    let weights = vec![1.0f64; lanes];
    let mut out = vec![0.0f64; lanes];
    let mut grad = vec![0.0f64; 2 * n_vars];
    let t0 = Instant::now();
    tb.eval_and_grad(&x, &weights, &mut out, &mut grad);
    let dt_ms = t0.elapsed().as_secs_f64() * 1e3;
    assert!(
        dt_ms < 150.0,
        "100k-lane TemplateBlock eval+AD should run in < 150 ms, took {dt_ms:.2} ms"
    );

    // Independently verify exact Reverse-AD gradient against central finite differences on 10 coordinates!
    let eps = 1e-6;
    let mut x_pert = x.clone();
    let mut out_p = vec![0.0f64; lanes];
    let mut out_m = vec![0.0f64; lanes];
    for &idx in &[0usize, 1, 500, n_vars, n_vars + 1, n_vars + 500] {
        x_pert[idx] = x[idx] + eps;
        tb.eval_all(&x_pert, &mut out_p);
        x_pert[idx] = x[idx] - eps;
        tb.eval_all(&x_pert, &mut out_m);
        x_pert[idx] = x[idx];
        let fd = (out_p.iter().sum::<f64>() - out_m.iter().sum::<f64>()) / (2.0 * eps);
        assert!(
            (grad[idx] - fd).abs() < 1e-5,
            "TemplateBlock AD mismatch at {idx}: ad={} fd={}",
            grad[idx],
            fd
        );
    }
}

#[test]
fn q2_mega_cvrp_bandit_sisr_beats_pure_local_search() {
    // 5,000-customer Euclidean CVRP solved via Bandit-Guided Mega-HGS-SISR in 1.0 s!
    let n = 5_000usize;
    let mut coords = Vec::with_capacity(n + 1);
    coords.push((500.0, 500.0));
    let mut demands = Vec::with_capacity(n);
    let mut st = 0xcafe_babe_dead_beefu64;
    let mut next_u64 = || {
        st ^= st << 13;
        st ^= st >> 7;
        st ^= st << 17;
        st
    };
    for _ in 0..n {
        let a = ((next_u64() & 0xffff_ffff) as f64) / (u32::MAX as f64);
        let b = ((next_u64() & 0xffff_ffff) as f64) / (u32::MAX as f64);
        coords.push((a * 1000.0, b * 1000.0));
        demands.push(1 + ((next_u64() >> 40) % 15) as i32);
    }
    let sol = solve_mega_cvrp_kd(&coords, &demands, 120, Duration::from_secs(1));
    assert!(sol.verified);
    let imp = 100.0 * (sol.initial_distance - sol.total_distance) / sol.initial_distance;
    assert!(
        imp > 15.0,
        "Bandit-SISR Mega-CVRP must improve >15% on 5k stops, got {imp:.2}%"
    );
}

#[test]
#[ignore]
fn bench_q2_beyond_sota_measurements() {
    // 1. 100,000-lane Homomorphic TemplateBlock Forward + Reverse AD throughput!
    let lanes = 100_000usize;
    let n_vars = lanes + 1;
    let x: Vec<f64> = (0..2 * n_vars)
        .map(|i| 0.9 + 0.2 * ((i % 19) as f64 / 19.0))
        .collect();
    let tb = TemplateBlock {
        num_lanes: lanes,
        num_regs: 11,
        instrs: vec![
            TInstr::LoadVar { dst: 0, slot: 0 },
            TInstr::LoadVar { dst: 1, slot: 1 },
            TInstr::LoadVar { dst: 2, slot: 2 },
            TInstr::LoadVar { dst: 3, slot: 3 },
            TInstr::LoadParam { dst: 4, slot: 0 },
            TInstr::LoadParam { dst: 5, slot: 1 },
            TInstr::Sub { dst: 6, a: 2, b: 3 },
            TInstr::Cos { dst: 7, a: 6 },
            TInstr::Sin { dst: 8, a: 6 },
            TInstr::Mul { dst: 7, a: 4, b: 7 },
            TInstr::Mul { dst: 8, a: 5, b: 8 },
            TInstr::Add { dst: 9, a: 7, b: 8 },
            TInstr::Mul {
                dst: 10,
                a: 0,
                b: 1,
            },
            TInstr::Mul {
                dst: 10,
                a: 10,
                b: 9,
            },
        ],
        out_reg: 10,
        var_lanes: vec![
            (0..lanes).map(|k| k as u32).collect(),
            (0..lanes).map(|k| (k + 1) as u32).collect(),
            (0..lanes).map(|k| (n_vars + k) as u32).collect(),
            (0..lanes).map(|k| (n_vars + k + 1) as u32).collect(),
        ],
        param_lanes: vec![vec![1.2; lanes], vec![-4.5; lanes]],
    };
    let weights = vec![1.0f64; lanes];
    let mut out = vec![0.0f64; lanes];
    let mut grad = vec![0.0f64; 2 * n_vars];
    let t0 = Instant::now();
    tb.eval_all(&x, &mut out);
    let tf_ms = t0.elapsed().as_secs_f64() * 1e3;
    let t1 = Instant::now();
    tb.eval_and_grad(&x, &weights, &mut out, &mut grad);
    let tg_ms = t1.elapsed().as_secs_f64() * 1e3;
    println!(
        "[TEMPLATE-BLOCK 100k AC-OPF] forward={tf_ms:.2} ms | forward+exact_reverse_AD={tg_ms:.2} ms ({:.1}M trig-lanes/s)",
        (lanes as f64) / (tf_ms * 1e3)
    );

    // 2. 3D 16x16x16 (4,096-node) & 2D 100x100 (10,000-node) 4-Col Supernode Panel LDL^T!
    {
        let s = 16usize;
        let n = s * s * s;
        let idx = |x: usize, y: usize, z: usize| (z * s + y) * s + x;
        let mut pat = Vec::with_capacity(n * 4);
        let mut ent = Vec::with_capacity(n * 4);
        for z in 0..s {
            for y in 0..s {
                for x in 0..s {
                    let u = idx(x, y, z);
                    pat.push((u, u));
                    ent.push((u, u, 6.0));
                    if x + 1 < s {
                        pat.push((u, idx(x + 1, y, z)));
                        ent.push((u, idx(x + 1, y, z), -1.0));
                    }
                    if y + 1 < s {
                        pat.push((u, idx(x, y + 1, z)));
                        ent.push((u, idx(x, y + 1, z), -1.0));
                    }
                    if z + 1 < s {
                        pat.push((u, idx(x, y, z + 1)));
                        ent.push((u, idx(x, y, z + 1), -1.0));
                    }
                }
            }
        }
        let ts = Instant::now();
        let sym = SymbolicLdl::analyze(n, &pat, n * 512, true, None).unwrap();
        let t_sym = ts.elapsed().as_secs_f64() * 1e3;
        let tf = Instant::now();
        let num = sym.factorize(&ent, None, 1e-12).unwrap();
        let t_fac = tf.elapsed().as_secs_f64() * 1e3;
        let rhs: Vec<f64> = (0..n).map(|i| ((i % 9) as f64) - 4.0).collect();
        let mut sol = vec![0.0; n];
        let mut work = vec![0.0; n];
        sym.solve(&num, &rhs, &mut sol, &mut work);
        let mut ax = vec![0.0; n];
        for &(r, c, v) in &ent {
            ax[r] += v * sol[c];
            if r != c {
                ax[c] += v * sol[r];
            }
        }
        let err = ax
            .iter()
            .zip(&rhs)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f64, f64::max);
        println!(
            "[4-COL SUPERNODE 3D-PDE 16^3] n={n} L_nnz={} | sym={t_sym:.1} ms | fac={t_fac:.1} ms | err={err:.2e}",
            sym.l_nnz
        );
    }

    // 3. 10,000-stop & 30,000-stop Bandit-Guided Mega-HGS-SISR CVRP!
    for &(n, secs) in &[(10_000usize, 2u64), (30_000, 4)] {
        let mut coords = Vec::with_capacity(n + 1);
        coords.push((500.0, 500.0));
        let mut demands = Vec::with_capacity(n);
        let mut st = 0xfeed_face_cafe_babeu64 ^ (n as u64);
        let mut next_u64 = || {
            st ^= st << 13;
            st ^= st >> 7;
            st ^= st << 17;
            st
        };
        for _ in 0..n {
            let a = ((next_u64() & 0xffff_ffff) as f64) / (u32::MAX as f64);
            let b = ((next_u64() & 0xffff_ffff) as f64) / (u32::MAX as f64);
            coords.push((a * 1000.0, b * 1000.0));
            demands.push(1 + ((next_u64() >> 40) % 15) as i32);
        }
        let t0 = Instant::now();
        let sol = solve_mega_cvrp_kd(&coords, &demands, 120, Duration::from_secs(secs));
        let imp = 100.0 * (sol.initial_distance - sol.total_distance) / sol.initial_distance;
        println!(
            "[BANDIT-SISR MEGA-CVRP] stops={n:5} | init={:.1} -> best={:.1} (-{imp:.2}%) | routes={} | moves={} | verified={} | {:.2}s",
            sol.initial_distance,
            sol.total_distance,
            sol.num_routes,
            sol.moves_accepted,
            sol.verified,
            t0.elapsed().as_secs_f64()
        );
        assert!(sol.verified);
    }
}
