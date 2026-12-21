//! In-process CPU and Metal comparison. Reuse compiled pipelines across solves.
//! A 3-diagonal matrix A has row sum 4. With positive p and c = -A' p,
//! x = 1 and y = -p certify the minimum -4 sum(p) under 0 <= Ax <= 4.
#[cfg(target_os = "macos")]
fn main() -> edgesolver::Result<()> {
    use edgesolver::{ipm::solve_ipm, lp::LinearProgram};
    use edgesolver_metal::rpdhg::GpuLpBackend;
    use std::time::Instant;
    let start = Instant::now();
    let gpu = GpuLpBackend::new()?;
    eprintln!("pipeline_init_s,{}", start.elapsed().as_secs_f64());
    println!(
        "shape,n,rep,engine,seconds,status,iterations,objective,bound,reference,violation,accepted"
    );
    for n in [512usize, 4096, 16384] {
        for shape in ["uniform", "varying"] {
            let price: Vec<_> = (0..n)
                .map(|i| {
                    if shape == "uniform" {
                        0.25
                    } else {
                        0.25 + ((i * 17) % 13) as f64 / 64.
                    }
                })
                .collect();
            let mut terms = Vec::with_capacity(3 * n);
            let mut c = vec![0.; n];
            for (i, &p) in price.iter().enumerate() {
                for (j, v) in [(i, 2.), ((i + 1) % n, 1.), ((i + 11) % n, 1.)] {
                    terms.push((i, j, v));
                    c[j] -= v * p;
                }
            }
            let optimum = -4. * price.iter().sum::<f64>();
            let lp = LinearProgram::from_triplets(
                n,
                n,
                0.,
                c,
                vec![0.; n],
                vec![2.; n],
                vec![0.; n],
                vec![4.; n],
                vec![false; n],
                vec![],
                terms,
            );
            for rep in 0..6 {
                for k in 0..3 {
                    let engine = ["ipm", "rpdhg", "metal"][(rep + k) % 3];
                    let start = Instant::now();
                    let s = match engine {
                        "ipm" => solve_ipm(&lp, None, None, 1e-8, 80, None).ok_or("IPM failed")?,
                        "rpdhg" => lp.solve_rpdhg(None, None, None, 1e-6, 4000, None),
                        _ => gpu.solve_lp(&lp, 1e-6, 4000, None)?,
                    };
                    let seconds = start.elapsed().as_secs_f64();
                    let (x, y) = (&s.x, &s.y);
                    let (mut error, mut upper, mut lower) = (0f64, 0., 0.);
                    for i in 0..n {
                        assert!(x[i].is_finite() && y[i].is_finite());
                        let activity = 2. * x[i] + x[(i + 1) % n] + x[(i + 11) % n];
                        error = error
                            .max(-x[i])
                            .max(x[i] - 2.)
                            .max(activity - 4.)
                            .max(-activity);
                        upper += lp.c[i] * x[i];
                        let rc = lp.c[i] - 2. * y[i] - y[(i + n - 1) % n] - y[(i + n - 11) % n];
                        lower += 4. * y[i].min(0.) + 2. * rc.min(0.);
                    }
                    let accepted = error <= 1e-6
                        && (upper - optimum).abs().max((lower - optimum).abs())
                            <= 1e-6 * optimum.abs();
                    assert!(lower <= optimum + 1e-7);
                    println!(
                        "{shape},{n},{rep},{engine},{seconds},{:?},{},{upper},{lower},{optimum},{error},{accepted}",
                        s.status, s.iterations
                    );
                }
            }
        }
    }
    Ok(())
}

#[cfg(not(target_os = "macos"))]
fn main() {
    eprintln!("The Metal benchmark requires macOS.");
}
