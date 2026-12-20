//! Verify an externally supplied permutation, then try to refute a
//! strictly shorter makespan. Each prefix is a disjoint search region.
use super::*;
use proof::Outcome;
use serde::Serialize;
use std::sync::atomic::{AtomicBool, AtomicUsize};

/// Completed search under one assignment to the split pairs.
#[derive(Serialize, Debug)]
pub struct Region {
    pub id: usize,
    pub excluded: bool,
    pub conflicts: u64,
    /// Wall time since certification started, including the scout.
    pub finished_s: f64,
}

/// Solver evidence for a verified permutation. Replay the search to check
/// exclusions. A region count alone is not an independent proof trace.
#[derive(Serialize, Debug)]
pub struct Certificate {
    pub makespan: u32,
    pub lower_bound: u32,
    pub status: Status,
    pub regions: usize,
    pub excluded: usize,
    pub nodes: u64,
    pub conflicts: u64,
    pub elapsed: f64,
    /// (machine, earlier, later) in local list indices. Bit i of a region
    /// reverses split i. Empty if the scout finished the decision.
    pub splits: Vec<[usize; 3]>,
    pub scout_conflicts: u64,
    pub completed: Vec<Region>,
}

/// Recompute a job-shop incumbent from model-local machine orders, then
/// partition the search for any shorter schedule across proof workers.
/// The time and iteration limits are cooperative. The order is a guide only.
pub fn certify_job_shop(
    model: &Model,
    orders: &[Vec<usize>],
    options: &Options,
    depth: usize,
) -> Result<Certificate> {
    let clock = Instant::now();
    let shop = Shop::recognize(model).ok_or("unsupported job shop")?;
    if orders.len() != shop.by_machine.len() || depth > 16 || options.iterations == 0 {
        return Err("unsupported proof dimensions or budget".into());
    }
    let mut plan = Schedule::new(shop.tasks.len());
    for (order, ids) in orders.iter().zip(&shop.by_machine) {
        if order.len() != ids.len() {
            return Err("incorrect order length".into());
        }
        let mut seen = vec![false; ids.len()];
        let mut prev = NIL;
        for &k in order {
            if k >= ids.len() || seen[k] {
                return Err("invalid permutation".into());
            }
            seen[k] = true;
            plan.link(prev, ids[k]);
            prev = ids[k];
        }
        plan.link(prev, NIL);
    }
    let cost = plan.evaluate(&shop.tasks).ok_or("cyclic machine orders")?.0;
    let mut x = vec![0.; model.vars.len()];
    plan.export(model, &shop.tasks, &mut x);
    if model.score(&model.full(&x)?)? != [0., cost as f64] {
        return Err("invalid incumbent".into());
    }
    let mut lb = initial_bound(&shop).1;
    if lb > cost {
        return Err("inconsistent job-shop certificate".into());
    }
    let mut probes = 0;
    if lb < cost {
        lb = proof::Tree::root_bound(&shop, lb, || {
            if probes >= options.iterations
                || options.time_limit.is_some_and(|d| clock.elapsed() >= d)
            {
                return true;
            }
            probes += 1;
            false
        });
    }
    if lb > cost {
        return Err("inconsistent job-shop certificate".into());
    }
    // Static bounds are also valid outside the learning memory budget.
    if !learn::Engine::eligible(&shop)
        || (probes > 0 && (lb == cost || probes >= options.iterations))
    {
        return Ok(Certificate {
            makespan: cost,
            lower_bound: lb,
            status: if lb == cost {
                Status::Optimal
            } else {
                Status::Feasible
            },
            regions: 0,
            excluded: 0,
            nodes: probes,
            conflicts: 0,
            elapsed: clock.elapsed().as_secs_f64(),
            splits: Vec::new(),
            scout_conflicts: 0,
            completed: Vec::new(),
        });
    }
    let cap = cost - 1;
    let regions = 1usize << depth;
    let mut cuts = Vec::new();
    let mut scout = learn::Engine::new(&shop, cap, &plan);
    let mut nodes = probes;
    let expired = || {
        options
            .time_limit
            .is_some_and(|limit| clock.elapsed() >= limit)
    };
    let result = scout.solve(|| {
        if expired() || nodes >= options.iterations.min(probes + 3000) {
            return true;
        }
        nodes += 1;
        false
    });
    let mut conflicts = scout.failures;
    let mut completed = Vec::new();
    let mut excluded = 0;
    let mut better = false;
    match result {
        Outcome::Impossible => excluded = regions,
        Outcome::Witness => better = true,
        Outcome::Interrupted => {
            cuts.extend(scout.split(depth));
            if cuts.len() < depth && !expired() {
                return Err("insufficient split choices".into());
            }
        }
    }
    if excluded == 0 && !better && !expired() && nodes < options.iterations {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let workers = if options.threads == 0 {
            cores
        } else {
            options.threads.min(cores)
        }
        .min(regions);
        let next = AtomicUsize::new(0);
        let found = AtomicBool::new(false);
        let quota = (options.iterations - nodes) / workers as u64;
        let job = || {
            let mut count = 0;
            let mut failures = 0;
            let mut done = Vec::new();
            while !expired() && count < quota && !found.load(Relaxed) {
                let k = next.fetch_add(1, Relaxed);
                if k >= regions {
                    break;
                }
                let mut engine = learn::Engine::new(&shop, cap, &plan);
                engine.temporal = false;
                engine.start_region(&cuts, k, &scout);
                let result = engine.solve(|| {
                    if count >= quota || expired() || found.load(Relaxed) {
                        return true;
                    }
                    count += 1;
                    false
                });
                failures += engine.failures;
                match result {
                    Outcome::Impossible => {}
                    Outcome::Witness => found.store(true, Relaxed),
                    Outcome::Interrupted => break,
                }
                done.push(Region {
                    id: k,
                    excluded: matches!(result, Outcome::Impossible),
                    conflicts: engine.failures,
                    finished_s: clock.elapsed().as_secs_f64(),
                });
            }
            (count, failures, done)
        };
        std::thread::scope(|scope| -> Result<()> {
            let mut jobs = Vec::new();
            for _ in 0..workers {
                jobs.push(
                    std::thread::Builder::new()
                        .spawn_scoped(scope, job)
                        .map_err(|e| e.to_string())?,
                )
            }
            for j in jobs {
                let (n, c, e) = j.join().map_err(|_| "proof worker panicked")?;
                nodes += n;
                conflicts += c;
                excluded += e.iter().filter(|r| r.excluded).count();
                completed.extend(e);
            }
            Ok(())
        })?;
    }
    completed.sort_unstable_by_key(|r| r.id);
    let optimal = excluded == regions || lb == cost;
    Ok(Certificate {
        makespan: cost,
        lower_bound: if optimal { cost } else { lb },
        status: if optimal {
            Status::Optimal
        } else {
            Status::Feasible
        },
        regions,
        excluded,
        nodes,
        conflicts,
        elapsed: clock.elapsed().as_secs_f64(),
        splits: cuts.into_iter().map(|l| scout.describe(l)).collect(),
        scout_conflicts: scout.failures,
        completed,
    })
}
