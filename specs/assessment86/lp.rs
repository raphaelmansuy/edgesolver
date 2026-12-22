// Time the same dispatch as mps::solve, excluding text conversion and result formatting.
use edgesolver::{mip, mps};
use std::{
    env, fs,
    time::{Duration, Instant},
};
fn main() {
    let path = env::args().nth(1).unwrap();
    let model = mps::parse(&fs::read_to_string(path).unwrap()).unwrap();
    assert!(!model.maximize && !model.lp.is_int.iter().any(|v| *v));
    let t = Instant::now();
    let r = mip::solve_mip(
        &model.lp,
        model.integer_obj,
        0,
        Some(t + Duration::from_secs(2)),
        2_000_000,
    );
    let seconds = t.elapsed().as_secs_f64();
    let sol = mps::format_result(&model, r);
    println!(
        "{seconds} {:?} {} {}",
        sol.status,
        sol.objective.unwrap_or(f64::NAN),
        sol.dual_bound.unwrap_or(f64::NAN)
    );
    for (j, x) in sol.decisions {
        if x != 0. {
            println!("{j} {x}");
        }
    }
}
