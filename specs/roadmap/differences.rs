//! In-process CPU benchmark. For x[i+1]>=x[i]+1 with x[0]>=0,
//! induction gives x[n-1]>=n-1, attained by x[i]=i.
use edgesolver::{
    Status,
    cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_portfolio},
};
use std::time::Instant;
fn main() {
    for n in [5, 32, 128] {
        for reverse in [false, true] {
            let mut constraints: Vec<_> =
                (1..n).map(|i| CpConstraint::DiffLe(i - 1, i, -1)).collect();
            if reverse {
                constraints.reverse();
            }
            let m = CpModel {
                names: (0..n).map(|i| format!("x{i}")).collect(),
                lo: vec![0; n],
                hi: vec![1000; n],
                constraints,
                objective: CpObjective::MinimizeVar(n - 1),
            };
            for rep in 0..6 {
                let start = Instant::now();
                let times = 20;
                for _ in 0..times {
                    let sol = solve_cp_portfolio(&m, None, 1);
                    assert_eq!(sol.status, Status::Optimal);
                    assert_eq!(sol.objective, Some(n as i64 - 1));
                    assert_eq!(sol.values.len(), n);
                    assert!(sol.values.iter().enumerate().all(|(i, v)| i as i64 == *v));
                }
                println!(
                    "{n},{reverse},{rep},{}",
                    start.elapsed().as_secs_f64() / times as f64
                );
            }
        }
    }
}
