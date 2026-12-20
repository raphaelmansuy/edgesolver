//! CPU counterpart to gpu.py, solving the same cyclic three-diagonal LP.
use edgesolver::{ipm::solve_ipm, lp::LinearProgram};
use std::time::Instant;
fn main() {
    for n in [512, 4096] {
        let mut a = Vec::new();
        for i in 0..n {
            a.extend([(i, i, 2.), (i, (i + 1) % n, 1.), (i, (i + 11) % n, 1.)]);
        }
        let lp = LinearProgram::from_triplets(
            n,
            n,
            0.,
            vec![-1.; n],
            vec![0.; n],
            vec![2.; n],
            vec![0.; n],
            vec![4.; n],
            vec![false; n],
            vec![],
            a,
        );
        for rep in 0..6 {
            let t = Instant::now();
            let s = solve_ipm(&lp, None, None, 1e-8, 80, None).unwrap();
            let elapsed = t.elapsed().as_secs_f64();
            let (x, y) = (s.x, s.y);
            let mut violation = 0f64;
            let mut bound = 0.;
            let obj = -x.iter().sum::<f64>();
            for i in 0..n {
                assert!(x[i].is_finite() && y[i].is_finite());
                let row = 2. * x[i] + x[(i + 1) % n] + x[(i + 11) % n];
                violation = violation.max(-x[i]).max(x[i] - 2.).max(row - 4.).max(-row);
                let rc = -1. - 2. * y[i] - y[(i + n - 1) % n] - y[(i + n - 11) % n];
                bound += 4. * y[i].min(0.) + 2. * rc.min(0.);
            }
            assert!(
                violation <= 1e-6
                    && (obj + n as f64).abs() <= 1e-6 * n as f64
                    && (bound + n as f64).abs() <= 1e-6 * n as f64
            );
            println!(
                "{n},{rep},{elapsed},{},{obj},{bound},{violation}",
                s.iterations
            );
        }
    }
}
