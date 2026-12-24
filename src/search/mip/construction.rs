//! Build feasible original-space points by eliminating dependent decisions.
//! A failed recognizer or an invalid reconstruction cannot prune any node.
use super::LinearProgram;
use crate::Rng;
use crate::time::{Duration, Instant};

pub(super) mod blocks;
mod bundles;
mod calendar;
mod chains;
pub(super) mod channel;
mod choices;
pub(super) mod circuit;
mod circulation;
mod closure;
mod coloring;
mod controls;
mod cover;
mod cumulative;
mod cut_packing;
pub(super) mod cycle_cover;
mod elastic;
mod group_path;
pub(super) mod guards;
pub(super) mod hop_design;
mod hydraulic;
mod intervals;
mod logic;
mod patterns;
mod penalty;
mod placement;
mod routes;
pub(super) mod segments;
mod supply;
pub(super) mod survivable;
pub(super) mod ternary;
mod timetable;
mod unit_cover;
mod windows;

fn valid(ok: bool) -> Option<()> {
    ok.then_some(())
}

fn positive(x: f64) -> Option<i32> {
    valid(x.fract() == 0. && (1.0..=10000.).contains(&x))?;
    Some(x as i32)
}

fn row(lp: &LinearProgram, i: usize) -> impl Iterator<Item = (usize, f64)> + '_ {
    (lp.row_ptr[i]..lp.row_ptr[i + 1]).map(|k| (lp.col_idx[k], lp.row_val[k]))
}

fn incident(lp: &LinearProgram, j: usize) -> impl Iterator<Item = usize> + '_ {
    lp.row_idx[lp.col_ptr[j]..lp.col_ptr[j + 1]].iter().copied()
}

// Reject repeated terms before treating rows as sets.
fn unique_columns(lp: &LinearProgram) -> bool {
    let mut seen = vec![usize::MAX; lp.num_vars];
    (0..lp.num_cons).all(|i| row(lp, i).all(|(j, _)| std::mem::replace(&mut seen[j], i) != i))
}

fn matches_row(lp: &LinearProgram, i: usize, terms: &[(usize, f64)]) -> bool {
    lp.row_ptr[i + 1] - lp.row_ptr[i] == terms.len() && row(lp, i).all(|t| terms.contains(&t))
}

pub(super) struct Proposal {
    pub point: Option<Vec<f64>>,
    pub bound: f64,
    pub iters: u64,
}

// Keep the last verified point across interrupted passes. Only the
// outer solver may supply a dual bound or declare optimality.
struct Incumbent {
    start: Instant,
    cost: f64,
    point: Option<Vec<f64>>,
}
impl Incumbent {
    fn new() -> Self {
        Self {
            start: Instant::now(),
            cost: f64::INFINITY,
            point: None,
        }
    }
    fn improve(&mut self, p: &LinearProgram, x: &[f64]) -> bool {
        let (error, cost) = super::eval_primal(p, x);
        if error > 1e-7 || !cost.is_finite() || cost >= self.cost {
            return false;
        }
        if self.point.is_none() && std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
            eprintln!(
                "mip first construction obj={cost} elapsed_us={}",
                self.start.elapsed().as_micros()
            );
        }
        self.cost = cost;
        self.point
            .get_or_insert_with(|| vec![0.; p.num_vars])
            .copy_from_slice(x);
        true
    }
}

pub(super) fn propose(
    lp: &LinearProgram,
    seed: u64,
    deadline: Option<Instant>,
    remaining: &mut u64,
) -> Option<Proposal> {
    if lp.num_vars < 40 || deadline.is_some_and(|d| Instant::now() >= d) {
        return None;
    }
    let now = Instant::now();
    let end = now
        + deadline
            .map_or(Duration::from_secs(1), |d| {
                d.saturating_duration_since(now) / 5
            })
            .min(Duration::from_secs(2));
    if lp.num_vars <= 100_000
        && lp.row_val.len() <= 800_000
        && lp.is_int.contains(&true)
        && let Some(x) = supply::build(lp, end).or_else(|| windows::build(lp, end))
    {
        if std::env::var_os("EDGESOLVER_TRACE_MIP").is_some() {
            eprintln!(
                "mip constructed obj={} elapsed_us={}",
                super::eval_primal(lp, &x).1,
                now.elapsed().as_micros()
            );
        }
        return Some(Proposal {
            point: Some(x),
            bound: f64::NEG_INFINITY,
            iters: 0,
        });
    }
    let mut rng = Rng(seed ^ 0xaffe);
    let extended = now
        + deadline
            .map_or(Duration::from_secs(2), |d| {
                d.saturating_duration_since(now) * 3 / 5
            })
            .min(Duration::from_secs(6));
    if let Some(proposal) = choices::build(lp, extended)
        .or_else(|| circulation::build(lp, end))
        .or_else(|| cut_packing::build(lp, extended))
        .or_else(|| closure::build(lp, end, remaining))
        .or_else(|| logic::build(lp, extended))
        .or_else(|| intervals::build(lp, &mut rng, extended))
        .or_else(|| coloring::build(lp, extended))
        .or_else(|| hydraulic::build(lp, end))
        .or_else(|| group_path::build(lp, extended))
        .or_else(|| unit_cover::build(lp, &mut rng, extended))
        .or_else(|| cover::build(lp, &mut rng, end))
        .or_else(|| patterns::build(lp, &mut rng, extended))
        .or_else(|| penalty::build(lp, &mut rng, extended))
        .or_else(|| calendar::build(lp, &mut rng, extended))
        .or_else(|| elastic::build(lp, &mut rng, end, extended))
        .or_else(|| chains::build(lp, &mut rng, end, extended))
        .or_else(|| cumulative::build(lp, &mut rng, end, extended))
    {
        return Some(proposal);
    }
    // On short runs, leave time for the first global relaxation
    // after finding a point with repeated propagation.
    let propagation_end = if end.duration_since(now) < Duration::from_secs(1) {
        now + end.duration_since(now) / 3
    } else {
        end
    };
    bundles::build(lp, &mut rng, extended)
        .or_else(|| placement::build(lp, &mut rng, end))
        .or_else(|| timetable::build(lp, &mut rng, propagation_end))
        .or_else(|| routes::build(lp, end))
        .or_else(|| controls::build(lp, &mut rng, propagation_end))
        .map(|x| Proposal {
            point: Some(x),
            bound: f64::NEG_INFINITY,
            iters: 0,
        })
}
