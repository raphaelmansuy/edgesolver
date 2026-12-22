//! Enumerate budgeted binary inputs of an acyclic affine circuit. For
//! either value of an input, two opposite inequalities pin the output.
//! Equalities outside the circuit are priced backwards once. Only a
//! complete enumeration can contribute a global lower bound.
use super::super::{MipResult, Status};
use super::{Instant, LinearProgram, row, unique_columns, valid};
use std::collections::BTreeMap;

#[derive(Default)]
struct Definition {
    control: Option<usize>,
    mix: Option<[(usize, f64); 2]>,
    copy: Option<usize>,
    sides: u8,
}

impl Definition {
    fn record(&mut self, switch: usize, terms: &[(usize, f64)], side: u8) -> Option<()> {
        valid(*self.control.get_or_insert(switch) == switch && self.sides & side == 0)?;
        match *terms {
            [(j, -1.)] if side >= 4 => valid(*self.copy.get_or_insert(j) == j)?,
            [a, b] if side < 4 && a.1 < 0. && b.1 < 0. && a.1 >= -1. && b.1 >= -1. => {
                let pair = [(a.0, -a.1), (b.0, -b.1)];
                valid(*self.mix.get_or_insert(pair) == pair)?;
            }
            _ => return None,
        }
        self.sides |= side;
        Some(())
    }
}

struct Gate {
    dst: usize,
    input: usize,
    mix: [(usize, f64); 2],
    copy: usize,
}

struct Circuit<'a> {
    lp: &'a LinearProgram,
    inputs: Vec<(usize, u64)>,
    limit: u64,
    // A gate executes as soon as its last binary dependency is known.
    stages: Vec<Vec<Gate>>,
    ranges: Vec<(f64, f64)>,
    tail: Vec<(usize, usize, f64)>,
    cost: Vec<(usize, f64)>,
    offset: f64,
    result: MipResult,
    lower: f64,
    end: Instant,
    budget: u64,
}

impl<'a> Circuit<'a> {
    fn compile(lp: &'a LinearProgram, end: Instant, budget: u64) -> Option<Self> {
        let n = lp.num_vars;
        let count = lp.is_int.iter().filter(|&&b| b).count();
        valid(
            (1..=48).contains(&count)
                && count < n
                && n <= 50000
                && lp.row_val.len() <= 500000
                && lp.lx.iter().all(|&x| x == 0.)
                && lp.ux.iter().all(|&x| x == 1.)
                && unique_columns(lp),
        )?;
        let mut inputs = vec![];
        let mut limit = 0;
        let mut defs = BTreeMap::<usize, Definition>::new();
        let mut eqs = vec![];
        let mut known = lp.is_int.clone();
        let mut ranges = vec![(0., 1.); n];
        for i in 0..lp.num_cons {
            let (l, u) = (lp.lc[i], lp.uc[i]);
            if l == u {
                valid(l.is_finite())?;
                if lp.row_ptr[i + 1] - lp.row_ptr[i] == 1 {
                    let (j, a) = row(lp, i).next()?;
                    valid(!known[j] && a == 1. && (0. ..=1.).contains(&l))?;
                    known[j] = true;
                    ranges[j] = (l, l);
                } else {
                    eqs.push(i)
                }
                continue;
            }
            if row(lp, i).all(|(j, _)| lp.is_int[j]) {
                valid(inputs.is_empty() && u.fract() == 0. && (0. ..=1e12).contains(&u))?;
                limit = u as u64;
                for (j, a) in row(lp, i) {
                    valid(a.fract() == 0. && (1. ..=1e12).contains(&a))?;
                    inputs.push((j, a as u64));
                }
                valid(inputs.len() == count)?;
                continue;
            }
            let mut out = None;
            let mut switch = None;
            let mut terms = vec![];
            for (j, a) in row(lp, i) {
                if lp.is_int[j] {
                    valid(switch.replace((j, a)).is_none())?
                } else if a == 1. {
                    valid(out.replace(j).is_none())?
                } else {
                    terms.push((j, a))
                }
            }
            terms.sort_unstable_by_key(|p| p.0);
            let (j, a) = switch?;
            let side = match (a, l, u) {
                (-1., _, 0.) => 1,
                (1., 0., _) => 2,
                (1., _, 1.) => 4,
                (-1., -1., _) => 8,
                _ => return None,
            };
            defs.entry(out?).or_default().record(j, &terms, side)?;
        }
        valid(!defs.is_empty() && inputs.len() == count && eqs.len() <= 512)?;
        inputs.sort_by_key(|&(j, _)| std::cmp::Reverse(lp.col_ptr[j + 1] - lp.col_ptr[j]));
        let mut depth = vec![0; n];
        for (k, &(j, _)) in inputs.iter().enumerate() {
            depth[j] = k
        }
        let mut stages: Vec<Vec<Gate>> = (0..count).map(|_| vec![]).collect();
        let mut pending = vec![];
        for (dst, d) in defs {
            valid(!known[dst] && d.sides == 15)?;
            pending.push(Gate {
                dst,
                input: d.control?,
                mix: d.mix?,
                copy: d.copy?,
            });
        }
        while !pending.is_empty() {
            valid(Instant::now() < end)?;
            let old = pending.len();
            let mut later = vec![];
            for g in pending.drain(..) {
                let [(a, _), (b, _)] = g.mix;
                if known[a] && known[b] && known[g.copy] {
                    let k = depth[g.input]
                        .max(depth[g.copy])
                        .max(depth[a])
                        .max(depth[b]);
                    depth[g.dst] = k;
                    known[g.dst] = true;
                    stages[k].push(g)
                } else {
                    later.push(g)
                }
            }
            valid(later.len() < old)?;
            pending = later;
        }
        let mut tail = vec![];
        while !eqs.is_empty() {
            let old = eqs.len();
            eqs.retain(|&i| {
                let mut unknown = row(lp, i).filter(|&(j, _)| !known[j]);
                let Some((j, a)) = unknown.next() else {
                    return false;
                };
                if unknown.next().is_some() || a.abs() != 1. {
                    return true;
                }
                tail.push((i, j, a));
                known[j] = true;
                false
            });
            valid(eqs.len() < old)?;
        }
        valid(known.iter().all(|&b| b))?;
        // Lagrangian pricing of the triangular equality system. Even
        // inexact prices are valid when all residuals are included.
        let mut y = vec![0.; lp.num_cons];
        let mut offset = lp.c0;
        for &(i, j, a) in tail.iter().rev() {
            y[i] = lp.reduced_interval(j, &y).0 / a;
            offset = y[i].mul_add(lp.lc[i], offset).next_down();
        }
        let mut cost = vec![];
        for j in 0..n {
            let c = lp.reduced_interval(j, &y).0;
            valid(c.is_finite())?;
            if c != 0. {
                cost.push((j, c))
            }
        }
        valid(offset.is_finite())?;
        Some(Self {
            lp,
            inputs,
            limit,
            stages,
            ranges,
            tail,
            cost,
            offset,
            result: MipResult::unknown(n),
            lower: f64::INFINITY,
            end,
            budget,
        })
    }

    fn leaf(&mut self) {
        self.result.nodes += 1;
        let mut value = self.offset;
        for &(j, c) in &self.cost {
            let (l, h) = self.ranges[j];
            value = c.mul_add(if c < 0. { h } else { l }, value).next_down();
        }
        self.lower = self.lower.min(value);
        if value >= self.result.primal_obj {
            return;
        }
        // Interval endpoints protect the lower bound. Re-evaluate only
        // improving witnesses at round-to-nearest so exact zeros stay zero.
        let mut x: Vec<_> = self.ranges.iter().map(|&(lo, _)| lo).collect();
        for g in self.stages.iter().flatten() {
            let [(a, p), (b, q)] = g.mix;
            x[g.dst] = if x[g.input] == 1. {
                x[g.copy]
            } else {
                p.mul_add(x[a], q * x[b])
            };
        }
        for &(i, j, a) in &self.tail {
            let r = row(self.lp, i)
                .filter(|&(k, _)| k != j)
                .fold(self.lp.lc[i], |r, (k, b)| r - b * x[k]);
            x[j] = (r / a).clamp(0., 1.);
        }
        self.result.offer(self.lp, x);
    }

    fn visit(&mut self, k: usize, remaining: u64) -> bool {
        if k == self.inputs.len() {
            self.leaf();
            return true;
        }
        let (j, w) = self.inputs[k];
        for v in 0..=u64::from(w <= remaining) {
            if self.result.nodes >= self.budget || Instant::now() >= self.end {
                return false;
            }
            let r = &mut self.ranges;
            r[j] = (v as f64, v as f64);
            for g in &self.stages[k] {
                r[g.dst] = if r[g.input].0 == 1. {
                    r[g.copy]
                } else {
                    let [(a, p), (b, q)] = g.mix;
                    let lo = p.mul_add(r[a].0, (q * r[b].0).next_down()).next_down();
                    let hi = p.mul_add(r[a].1, (q * r[b].1).next_up()).next_up();
                    (lo.max(0.), hi.min(1.))
                };
            }
            if !self.visit(k + 1, remaining - v * w) {
                return false;
            }
        }
        true
    }
}

pub(in crate::search::mip) fn solve(
    lp: &LinearProgram,
    deadline: Option<Instant>,
    budget: u64,
) -> Option<MipResult> {
    let end = deadline.unwrap_or_else(|| Instant::now() + std::time::Duration::from_secs(5));
    let mut c = Circuit::compile(lp, end, budget)?;
    let done = c.visit(0, c.limit);
    let mut r = c.result;

    if done && c.lower.is_finite() && c.lower <= r.primal_obj {
        r.retain_bound(c.lower);
        if r.status == Status::Feasible && r.primal_obj - c.lower <= 1e-8 {
            r.status = Status::Optimal
        }
    }
    Some(r)
}

#[test]
fn guarded_affine_graph_requires_both_sides_and_complete_search() {
    let text = "Min w
Subject To
 2 b <= 2
 u = 0
 v = 1
 y - 0.25 u - 0.75 v - b <= 0
 y - 0.25 u - 0.75 v + b >= 0
 y - v + b <= 1
 y - v - b >= -1
 w + y = 1
Bounds
 u <= 1
 v <= 1
 y <= 1
 w <= 1
Binary b
End";
    let lp = crate::lp_fmt::parse(text).unwrap().lp;
    let partial = solve(&lp, None, 1).unwrap();
    assert_eq!(partial.status, Status::Feasible);
    assert_eq!(partial.nodes, 1);
    assert!(partial.dual_bound <= 0.);
    let full = solve(&lp, None, 2).unwrap();
    assert_eq!(full.status, Status::Optimal);
    assert!(full.dual_bound <= 0. && full.primal_obj == 0.);
    let small = crate::lp_fmt::parse(&text.replace("b <= 2", "b <= 1"))
        .unwrap()
        .lp;
    let one = solve(&small, None, 2).unwrap();
    assert_eq!(one.nodes, 1);
    assert!(one.dual_bound <= 0.25 && (one.primal_obj - 0.25).abs() < 1e-12);
    for damaged in [
        text.replace("0.25 u", "0.25 y"),
        text.replace("0.75 v +", "0.7 v +"),
        text.replace("b >= -1", "b >= -2"),
    ] {
        assert!(solve(&crate::lp_fmt::parse(&damaged).unwrap().lp, None, 2).is_none());
    }
}
