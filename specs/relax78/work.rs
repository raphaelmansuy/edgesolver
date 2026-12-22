//! Fixed-node diagnostic for the two serial median dual losses.
use edgesolver::{mip::solve_mip, mps::parse};
use std::time::Instant;

fn main() {
    let build = std::env::args().nth(1).unwrap();
    for (name, limit) in [("csched007", 96), ("dws008-01", 208)] {
        let src = std::fs::read_to_string(format!("tmp/78/{name}.mps")).unwrap();
        let problem = parse(&src).unwrap();
        let now = Instant::now();
        let r = solve_mip(&problem.lp, problem.integer_obj, 0, None, limit);
        println!(
            "{name},{build},{limit},{},{},{},{:?},{},{:.6}",
            r.nodes,
            r.lp_iters,
            r.fj_moves,
            r.status,
            r.dual_bound,
            now.elapsed().as_secs_f64()
        );
    }
}
