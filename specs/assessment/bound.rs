// Standalone diagnostic for 934ea0a. With x in [0,1], all costs are
// negative, so x = 1 attains the exact minimum -8192.
use edgesolver::lp::LinearProgram;

fn main() {
    let n = 8193;
    let c0 = (1_u64 << 54) as f64;
    let mut c = vec![-1.0; n];
    c[n - 1] = -c0;
    let lp = LinearProgram::from_triplets(
        n,
        0,
        c0,
        c,
        vec![0.0; n],
        vec![1.0; n],
        vec![],
        vec![],
        vec![false; n],
        (0..n).map(|i| format!("x{i}")).collect(),
        vec![],
    );
    let bound = lp.safe_dual_bound(&[], &lp.lx, &lp.ux);
    println!("bound={bound}, optimum=-8192, excess={}", bound + 8192.0);
    assert!(bound <= -8192.0, "lower bound exceeds feasible value");
}
