// Compare the bound with the published cutoff and a computable singleton tour cutoff.
// Input follows the same EUC_2D layout and last-index depot as tests/phase25*.
use edgesolver::vrp_cg::cvrp_bpc_exact_bound;
use std::time::{Duration, Instant};

fn main() {
    println!("instance,cutoff,input_ub,lb,returned_ub,nodes,seconds");
    for (name, best, seconds) in [("X-n106-k14", 26362, 2), ("X-n115-k10", 12747, 3)] {
        let s = std::fs::read_to_string(format!("tmp/market-data/{name}.vrp")).unwrap();
        let cap: i32 = s
            .lines()
            .find(|l| l.starts_with("CAPACITY"))
            .unwrap()
            .split_once(':')
            .unwrap()
            .1
            .trim()
            .parse()
            .unwrap();
        let rows = |section: &str, end: &str| {
            s.split_once(section)
                .unwrap()
                .1
                .split_once(end)
                .unwrap()
                .0
                .lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| {
                    l.split_whitespace()
                        .map(|v| v.parse::<i32>().unwrap())
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>()
        };
        let mut xy = rows("NODE_COORD_SECTION", "DEMAND_SECTION");
        let n = xy.len() - 1;
        xy.rotate_left(1);
        let demand: Vec<_> = rows("DEMAND_SECTION", "DEPOT_SECTION")
            .iter()
            .skip(1)
            .map(|r| r[1])
            .collect();
        assert!(demand.len() == n && demand.iter().all(|&v| v <= cap));
        let mut cost = vec![];
        for a in &xy {
            for b in &xy {
                cost.push(((a[1] - b[1]) as f64).hypot((a[2] - b[2]) as f64).round() as i32);
            }
        }
        let singleton = 2 * (0..n).map(|i| cost[i * (n + 1) + n] as u32).sum::<u32>();
        for (kind, ub) in [("singleton", singleton), ("published", best)] {
            let start = Instant::now();
            let (lb, u, nodes) = cvrp_bpc_exact_bound(
                n,
                &cost,
                &demand,
                cap,
                ub,
                &[],
                Duration::from_secs(seconds),
            )
            .unwrap();
            println!(
                "{name},{kind},{ub},{lb},{u},{nodes},{:.3}",
                start.elapsed().as_secs_f64()
            );
        }
    }
}
