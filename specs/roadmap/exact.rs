//! Small in-process timing adapter, identical for both libraries.
use edgesolver::vrp_cg::cvrp_bpc_exact_bound;
use std::{
    io::Read,
    time::{Duration, Instant},
};
fn main() {
    let mut line = String::new();
    std::io::stdin().read_to_string(&mut line).unwrap();
    let mut values = line.split_whitespace().map(|x| x.parse::<i32>().unwrap());
    let n = values.next().unwrap() as usize;
    let cap = values.next().unwrap();
    let dem: Vec<_> = values.by_ref().take(n).collect();
    let costs: Vec<_> = values.collect();
    let ub = (0..n)
        .map(|i| costs[n * (n + 1) + i] + costs[i * (n + 1) + n])
        .sum::<i32>() as u32;
    let start = Instant::now();
    let (lb, ub, nodes) =
        cvrp_bpc_exact_bound(n, &costs, &dem, cap, ub, &[], Duration::from_secs(1)).unwrap();
    println!("{lb},{ub},{nodes},{}", start.elapsed().as_secs_f64());
}
