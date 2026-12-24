//! Independent finite-domain and direct search, with a small HXM front end.
//!
//! ```
//! use kortral::{hxm, solve, Status};
//! let source = "function model() { x <- int(1, 8); maximize x; }";
//! let (model, options) = hxm::compile(source, &Default::default(), None)?;
//! let solution = solve(&model, &options)?;
//! assert_eq!(solution.status, Status::Optimal);
//! assert_eq!(solution.objectives, [8.0]);
//! # Ok::<(), String>(())
//! ```
#![forbid(unsafe_code)]
pub mod agent;
pub mod cert;
pub mod cluster;
pub mod fzn_fmt;
pub mod hxm;
pub mod ir;
pub mod lp_fmt;
pub mod lsp;
pub mod mcp;
#[cfg(not(target_arch = "wasm32"))]
pub mod mcp_http;
pub mod mcp_tasks;
pub mod median;
mod model;
pub mod mps;
pub mod nl_fmt;
pub mod parallel;
mod search;
pub mod time;

pub use model::Model;
pub use search::{
    Certificate, Options, Region, Solution, Status,
    bbo::{BlackBoxSolution, minimize_blackbox},
    benders,
    bound_bus::BoundBus,
    cdcl, certify_job_shop, clauses, crossover, cuts, fjsp, hsd, iis, ipm, ipopt_nlp, lp, minlp,
    mip,
    nlp::certify_nlp_global_bound,
    policy::BanditSelector,
    presolve, solve, sparse_ldl, sparse_simplex, vrp, vrp_cg,
};
pub use time::Instant;
pub type Result<T> = std::result::Result<T, String>;

/// SplitMix64 for reproducible, independent local search trajectories.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut x = self.0;
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        x = (x ^ (x >> 27)).wrapping_mul(0x94d049bb133111eb);
        x ^ (x >> 31)
    }
    fn unit(&mut self) -> f64 {
        (self.next() >> 11) as f64 / (1u64 << 53) as f64
    }
    fn index(&mut self, n: usize) -> usize {
        ((self.next() as u128 * n as u128) >> 64) as usize
    }
    fn shuffle<T>(&mut self, x: &mut [T]) {
        for i in (1..x.len()).rev() {
            x.swap(i, self.index(i + 1));
        }
    }
}
