//! Diagnostic with a five-second internal budget and the same node cap in both builds.
use edgesolver::{mip::solve_mip, mps::parse};
use std::time::Instant;

fn main() {
    let build = std::env::args().nth(1).unwrap();
    for (dir, name, limit) in [
        ("78", "cost266-UUE", 24),
        ("71", "uct-subprob", 2),
        ("review69", "blp-ic98", 2),
        ("review69", "rocII-5-11", 2),
    ] {
        let src = std::fs::read_to_string(format!("tmp/{dir}/{name}.mps")).unwrap();
        let problem = parse(&src).unwrap();
        let now = Instant::now();
        let r = solve_mip(
            &problem.lp,
            problem.integer_obj,
            0,
            Some(now + std::time::Duration::from_secs(5)),
            limit,
        );
        println!(
            "{name},{build},{limit},{},{},{},{:?},{},{},{},{:.6}",
            r.nodes,
            r.lp_iters,
            r.fj_moves,
            r.status,
            r.primal_obj,
            r.dual_bound,
            r.violation,
            now.elapsed().as_secs_f64()
        );
    }
}
