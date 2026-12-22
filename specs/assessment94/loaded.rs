// Measure the default MILP dispatch after input parsing, before solution formatting.
use edgesolver::{mip, mps};
use std::{
    env, fs,
    time::{Duration, Instant},
};
fn main() {
    let args: Vec<_> = env::args().collect();
    let parsed = mps::parse(&fs::read_to_string(&args[1]).unwrap()).unwrap();
    assert!(!parsed.maximize);
    let cap = Duration::from_secs(args[2].parse().unwrap());
    let seed = args[3].parse().unwrap();
    let start = Instant::now();
    let res = mip::solve_mip(
        &parsed.lp,
        parsed.integer_obj,
        seed,
        Some(start + cap),
        2_000_000,
    );
    let seconds = start.elapsed().as_secs_f64();
    let sol = mps::format_result(&parsed, res);
    println!(
        "{seconds} {:?} {} {} {}",
        sol.status,
        sol.objective.unwrap_or(f64::NAN),
        sol.dual_bound.unwrap_or(f64::NAN),
        sol.nodes
    );
    if sol.objective.is_some() {
        for (j, x) in sol.decisions {
            if x != 0. {
                println!("{j} {x}");
            }
        }
    }
}
