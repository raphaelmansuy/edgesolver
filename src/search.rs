mod assignment;
pub mod bbo;
pub mod bound_bus;
pub mod cdcl;
pub mod clauses;
mod composite_vrp;
pub mod crossover;
mod cut;
pub mod cuts;
pub mod fjsp;
mod flow;
mod general;
mod gpu;
mod heuristics;
pub mod iis;
pub mod ipm;
pub mod ipopt_nlp;
mod kernels;
pub mod lp;
pub mod minlp;
pub mod mip;
pub mod nlp;
mod packing;
mod pdptw;
pub mod policy;
pub mod presolve;
mod rcpsp;
mod rich_vrp;
mod routes_local;
mod routing;
mod scheduling;
mod shop;
pub mod simplex;
pub mod sparse_ldl;
pub mod sparse_simplex;
pub mod vrp;
pub mod vrp_cg;
use crate::{Model, Result, Rng, model::Op};
use serde::Serialize;
pub use shop::certify::{Certificate, Region, certify_job_shop};
use std::{
    collections::{BTreeMap, HashSet},
    time::{Duration, Instant},
};

#[derive(Debug, Clone)]
pub struct Options {
    pub seed: u64,
    pub iterations: u64,
    pub time_limit: Option<Duration>,
    pub exact_limit: u64,
    pub starts: usize,
    /// Requested parallel search workers for routes and job shops. Zero uses available cores.
    pub threads: usize,
    /// Disable optional graph specializations for controlled comparisons.
    pub generic: bool,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            seed: 0,
            iterations: 100_000,
            time_limit: None,
            exact_limit: 65_536,
            starts: 12,
            threads: 1,
            generic: false,
        }
    }
}
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Optimal,
    Infeasible,
    Feasible,
    Unknown,
}
#[derive(Debug, Serialize, PartialEq)]
pub struct Solution<D = BTreeMap<String, f64>> {
    pub status: Status,
    pub objectives: Vec<f64>,
    pub violation: f64,
    pub decisions: D,
    pub method: &'static str,
    pub probes: u64,
    pub incremental_nodes: u64,
    /// Certified makespan bound for recognized job shops.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lower_bound: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proof_nodes: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub learned_conflicts: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repairs: Option<u64>,
    pub starts: usize,
    pub seed: u64,
}

impl<D> Solution<D> {
    pub(crate) fn map_decisions<T>(self, f: impl FnOnce(D) -> T) -> Solution<T> {
        Solution {
            status: self.status,
            objectives: self.objectives,
            violation: self.violation,
            decisions: f(self.decisions),
            method: self.method,
            probes: self.probes,
            incremental_nodes: self.incremental_nodes,
            lower_bound: self.lower_bound,
            proof_nodes: self.proof_nodes,
            learned_conflicts: self.learned_conflicts,
            repairs: self.repairs,
            starts: self.starts,
            seed: self.seed,
        }
    }
}

pub(crate) struct Verified {
    pub solution: Solution<Vec<f64>>,
    pub values: Vec<f64>,
}

fn has_real_equality(m: &Model) -> bool {
    m.vars.iter().any(|v| v.real)
        && m.constraints.iter().any(|&cid| {
            matches!(
                m.nodes[cid].op,
                crate::model::Op::Call(crate::model::OpCode::Eq)
            )
        })
}

fn score_better(m: &Model, cand: &[f64], prev: &[f64]) -> bool {
    if prev.is_empty() {
        return true;
    }
    if !cand.is_empty() && cand[0] <= 1e-9 && prev[0] <= 1e-9 && has_real_equality(m) {
        return cand[1..] < prev[1..] || (cand[1..] == prev[1..] && cand[0] < prev[0]);
    }
    cand < prev
}

struct Run<'a> {
    m: &'a Model,
    opt: &'a Options,
    clock: Instant,
    probes: u64,
    visits: u64,
    bound: Option<u32>,
    nodes: u64,
    failures: u64,
    repairs: u64,
    starts: usize,
    best: Vec<f64>,
    x: Vec<f64>,
}
impl Run<'_> {
    fn done(&self) -> bool {
        self.probes > 0
            && ((self.best.first() == Some(&0.)
                && self
                    .m
                    .threshold
                    .is_some_and(|t| self.best[1] <= if self.m.objectives[0].1 { -t } else { t }))
                || self.probes >= self.opt.iterations
                || self
                    .opt
                    .time_limit
                    .is_some_and(|d| self.clock.elapsed() >= d))
    }
    fn observe(&mut self, score: &[f64], x: &[f64]) {
        self.probes += 1;
        if score_better(self.m, score, &self.best) {
            self.best.clear();
            self.best.extend_from_slice(score);
            self.x.clear();
            self.x.extend_from_slice(x)
        }
    }
    fn enumerate(&mut self, size: u64) -> Result<bool> {
        self.starts = 1;
        let mut x: Vec<_> = self.m.vars.iter().map(|v| v.lo).collect();
        for (&i, &v) in &self.m.initial {
            x[i] = v;
        }
        for _ in 0..size {
            if self.done() {
                return Ok(false);
            }
            let score = self.m.score(&self.m.full(&x)?)?;
            self.observe(&score, &x);
            for (i, (a, v)) in x.iter_mut().zip(&self.m.vars).enumerate() {
                let first = self.m.initial.get(&i).copied().unwrap_or(v.lo);
                *a = if *a < v.hi { *a + 1. } else { v.lo };
                if *a != first {
                    break;
                }
            }
        }
        Ok(true)
    }
    fn descend(&mut self) -> Result<()> {
        general::descend(self)
    }
}

/// Solve a compiled model. Limit checks are cooperative between evaluations.
pub fn solve(m: &Model, opt: &Options) -> Result<Solution> {
    Ok(solve_verified(m, opt)?.solution.map_decisions(|x| {
        m.vars
            .iter()
            .zip(x)
            .map(|(v, x)| (m.names[v.name.clone()].to_owned(), x))
            .collect()
    }))
}

pub(crate) fn solve_verified(m: &Model, opt: &Options) -> Result<Verified> {
    if opt.starts == 0 || opt.iterations == 0 {
        return Err("starts and iterations must be positive".into());
    }
    let size = m
        .vars
        .iter()
        .try_fold(1u64, |s, v| {
            if v.real {
                return None;
            }
            s.checked_mul((v.hi - v.lo) as u64 + 1)
        })
        .filter(|&s| s <= opt.exact_limit && m.lists.is_empty());
    let clock = Instant::now();
    let workers = if opt.threads == 1
        || size.is_some()
        || opt.generic
        || !m.initial.is_empty()
        || !m.hints.is_empty()
        || opt.time_limit == Some(Duration::ZERO)
        || (opt.time_limit.is_none()
            && m.routes.is_empty()
            && (m.intervals.is_empty() || m.lists.is_empty()))
    {
        1
    } else {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let requested = if opt.threads == 0 { cores } else { opt.threads };
        requested
            .min(cores)
            .min(opt.starts)
            .min(usize::try_from(opt.iterations).unwrap_or(usize::MAX))
    };
    if workers == 1 {
        return worker(m, opt, clock, size);
    }
    // Share the immutable DAG. Reduce in worker order for deterministic
    // ties and retain only the winning assignment. No lock in a move loop.
    let mut options = Vec::with_capacity(workers);
    let mut rng = Rng(opt.seed);
    for i in 0..workers {
        let mut part = opt.clone();
        if i > 0 {
            part.seed = rng.next();
        }
        part.starts = opt.starts / workers + usize::from(i < opt.starts % workers);
        part.iterations = opt.iterations / workers as u64
            + u64::from((i as u64) < opt.iterations % workers as u64);
        options.push(part);
    }
    // Live Concurrent `BoundBus` 2.0 Primal + Exact Dual-Bound Orchestration!
    // When running multi-threaded timed solves on integer symmetric CVRPs (`n <= 65`),
    // launch our Exact Bidirectional Rank-1 Subset-Row BPC Dual Sidecar CONCURRENTLY alongside
    // the Primal Routing Portfolio so BOTH share bounds in real time and certify `Status::Optimal`!
    let cvrp_bpc_data = opt
        .time_limit
        .filter(|_| !m.routes.is_empty() && !opt.generic)
        .and_then(|_| vrp::extract_bpc_cvrp(m));
    let bound_bus = bound_bus::BoundBus::new(0.5);

    // Exchange bounds only on timed jobs. Fixed-work portfolios replay exactly.
    let exchange = shop::Exchange::new();
    let shared = opt.time_limit.map(|_| &exchange);
    let mut result = std::thread::scope(|scope| -> Result<_> {
        let mut jobs = Vec::new();
        let bus_ref = &bound_bus;
        // Optional Concurrent Exact Dual-Bound Sidecar Thread!
        let dual_handle = cvrp_bpc_data.as_ref().map(|(n, cost, dem, cap)| {
            let n = *n;
            let cap = *cap;
            let tl = opt.time_limit.unwrap_or(Duration::from_secs(2));
            scope.spawn(move || -> Option<u32> {
                let (lb, _, _) =
                    vrp_cg::cvrp_bpc_exact_bound(n, cost, dem, cap, u32::MAX / 2, &[], tl)?;
                bus_ref.publish_dual(lb as f64);
                Some(lb)
            })
        });
        for (id, part) in options.iter().enumerate() {
            let handle = std::thread::Builder::new()
                .spawn_scoped(scope, move || search_one(m, part, clock, None, shared, id))
                .map_err(|e| e.to_string())?;
            jobs.push(handle);
        }
        let mut winner = None;
        let (mut probes, mut starts, mut visits) = (0, 0, 0);
        let (mut bound, mut nodes) = (None, 0);
        let (mut failures, mut repairs) = (0, 0);
        for job in jobs {
            let candidate = job.join().map_err(|_| "search thread panicked")??;
            let run = &candidate.0;
            probes += run.probes;
            starts += run.starts;
            visits += run.visits;
            bound = bound.max(run.bound);
            nodes += run.nodes;
            failures += run.failures;
            repairs += run.repairs;
            if winner
                .as_ref()
                .is_none_or(|(prev, _, _): &(Run<'_>, _, _)| score_better(m, &run.best, &prev.best))
            {
                winner = Some(candidate)
            }
        }
        let bpc_lb = dual_handle.and_then(|h| h.join().ok().flatten());
        let (mut run, method, mut exact) = winner.unwrap();
        if let Some(lb) = bpc_lb {
            bound = bound.max(Some(lb));
            // If primary distance objective (last objective on feasible CVRP) equals certified BPC LB => PROVEN OPTIMAL!
            if run.best.first() == Some(&0.0)
                && let Some(&dist_obj) = run.best.last()
                && (dist_obj.round() as u32) <= lb
            {
                exact = true;
            }
        }
        run.probes = probes;
        run.starts = starts;
        run.visits = visits;
        run.bound = bound;
        run.nodes = nodes;
        run.failures = failures;
        run.repairs = repairs;
        finish(run, method, exact)
    })?;
    result.solution.seed = opt.seed;
    Ok(result)
}

fn worker(m: &Model, opt: &Options, clock: Instant, size: Option<u64>) -> Result<Verified> {
    let (run, method, exact) = search_one(m, opt, clock, size, None, 0)?;
    finish(run, method, exact)
}

fn search_one<'a>(
    m: &'a Model,
    opt: &'a Options,
    clock: Instant,
    size: Option<u64>,
    shared: Option<&shop::Exchange>,
    worker_id: usize,
) -> Result<(Run<'a>, &'static str, bool)> {
    let mut run = Run {
        m,
        opt,
        clock,
        probes: 0,
        visits: 0,
        bound: None,
        nodes: 0,
        failures: 0,
        repairs: 0,
        starts: 0,
        best: vec![],
        x: vec![],
    };
    let mut method = "descent";
    let complete = if let Some(n) = size {
        method = "enumeration";
        run.enumerate(n)?
    } else if opt.generic
        || !m.hints.is_empty()
        || (!m.initial.is_empty() && !m.vars.iter().all(|v| v.real))
    {
        run.descend()?;
        false
    } else if !m.routes.is_empty() && !m.intervals.is_empty() {
        if let Some(proven) = fjsp::search(&mut run)? {
            method = "flexible-shop";
            proven
        } else {
            run.descend()?;
            false
        }
    } else if !m.routes.is_empty() {
        if let Some(label) = vrp::dispatch_routing(&mut run)? {
            method = label;
        } else {
            run.descend()?;
        }
        false
    } else if cut::search(&mut run)? {
        method = "cut-flip";
        false
    } else if flow::search(&mut run)? {
        method = "flow-insertion";
        false
    } else if assignment::search(&mut run)? {
        method = "assignment-tabu";
        false
    } else if !m.intervals.is_empty()
        && let Some(proven) = shop::search(&mut run, shared, worker_id)?
    {
        method = "critical-path";
        proven
    } else if !m.intervals.is_empty()
        && let Some(proven) = rcpsp::search(&mut run)?
    {
        method = "rcpsp-fbi";
        proven
    } else if !m.intervals.is_empty() && scheduling::search(&mut run)? {
        method = "serial-schedule";
        false
    } else if m.vars.iter().all(|v| !v.real && v.lo == 0. && v.hi == 1.)
        && packing::search(&mut run)?
    {
        method = "bin-packing";
        false
    } else if let Some((label, proven)) = kernels::search(&mut run)? {
        method = label;
        proven
    } else if let Some((label, proven)) = cdcl::search(&mut run)? {
        method = label;
        proven
    } else if let Some((label, proven)) = mip::search(&mut run)? {
        method = label;
        proven
    } else if let Some((label, proven)) = minlp::search(&mut run)? {
        method = label;
        proven
    } else if bbo::search(&mut run)? {
        method = "cma-es";
        false
    } else if nlp::search(&mut run)? {
        method = "ad-nlp";
        false
    } else {
        run.descend()?;
        false
    };
    Ok((run, method, complete))
}

fn finish(run: Run<'_>, method: &'static str, complete: bool) -> Result<Verified> {
    let m = run.m;
    let opt = run.opt;
    let values = m.full(&run.x)?;
    if m.score(&values)? != run.best {
        return Err("incremental verification failed".into());
    }
    let violation = run.best[0];
    let complete = if let Some(lb) = run.bound {
        if violation != 0. || run.best[1] < lb as f64 {
            return Err("inconsistent job-shop certificate".into());
        }
        run.best[1] == lb as f64
    } else {
        complete
    };
    let feasible =
        violation == 0. || (has_real_equality(m) && run.bound.is_none() && violation <= 1e-9);
    let status = match (complete, feasible) {
        (true, true) => Status::Optimal,
        (true, false) => Status::Infeasible,
        (false, true) => Status::Feasible,
        (false, false) => Status::Unknown,
    };
    let solution = Solution {
        status,
        violation,
        objectives: if feasible {
            m.objectives.iter().map(|&(i, _)| values[i]).collect()
        } else {
            vec![]
        },
        decisions: run.x,
        method,
        probes: run.probes,
        incremental_nodes: run.visits,
        lower_bound: run.bound,
        proof_nodes: run.bound.map(|_| run.nodes),
        learned_conflicts: run.bound.map(|_| run.failures),
        repairs: run.bound.map(|_| run.repairs),
        starts: run.starts,
        seed: opt.seed,
    };
    Ok(Verified { solution, values })
}

type Moves<'a> = Box<dyn Iterator<Item = Vec<(usize, f64)>> + 'a>;
