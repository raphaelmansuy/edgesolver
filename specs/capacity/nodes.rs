//! Diagnostic example for matched node budgets without wall-time stopping.
use edgesolver::{mip::solve_mip, mps};
fn main() {
    let args: Vec<_> = std::env::args().collect();
    let model = mps::parse(&std::fs::read_to_string(&args[1]).unwrap()).unwrap();
    let result = solve_mip(
        &model.lp,
        model.integer_obj,
        args[2].parse().unwrap(),
        None,
        args[3].parse().unwrap(),
    );
    println!(
        "{}",
        serde_json::to_string(&mps::format_result(&model, result)).unwrap()
    );
}
