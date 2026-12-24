//! Search signed coverage by closing a set of binary choices. The optional
//! lower bound uses separately validated implications.
mod bound;
use super::{LinearProgram, Proposal, incident, row, valid};
use crate::time::Instant;

struct Coverage {
    choices: Vec<usize>,
    outputs: Vec<usize>,
    blocks: Vec<Vec<u64>>,
    costs: Vec<f64>,
    aliases: Vec<usize>,
    // z = constant + sum coeff[i] * output[i].
    link: Option<(usize, f64, Vec<f64>)>,
}

impl Coverage {
    fn read(lp: &LinearProgram, end: Instant) -> Option<Self> {
        // Recognize direct prices and a scalar objective defined by an equality.
        valid(Instant::now() < end)?;
        let mut priced = lp.c.iter().enumerate().filter(|(_, c)| **c != 0.);
        let (z, &cz) = priced.next()?;
        let mut costs = lp.c.clone();
        let mut link = None;
        if priced.next().is_none() {
            let i = incident(lp, z).next()?;
            valid(lp.lc[i] == lp.uc[i] && lp.lc[i].is_finite())?;
            let a = row(lp, i).find(|&(j, _)| j == z)?.1;
            let mut coeff = vec![0.; lp.num_vars];
            for (j, v) in row(lp, i).filter(|&(j, _)| j != z) {
                coeff[j] = -v / a;
                costs[j] = cz * coeff[j];
            }
            costs[z] = 0.;
            link = Some((z, lp.lc[i] / a, coeff));
        }
        valid(costs.iter().any(|&c| c < 0.) && costs.iter().any(|&c| c > 0.))?;
        // Unpriced outputs occur when opposite contributions cancel.
        // Infer the decision side from incidence with known outputs.
        let mut neighbor = vec![false; lp.num_vars];
        for i in 0..lp.num_cons {
            if i % 256 == 0 && Instant::now() >= end {
                return None;
            }
            if (lp.lc[i] > 0. || lp.uc[i] < 0.)
                && row(lp, i).filter(|&(j, _)| costs[j] != 0.).take(2).count() == 1
            {
                for (j, _) in row(lp, i) {
                    neighbor[j] = true;
                }
            }
        }
        let mut choices = vec![];
        let mut outputs = vec![];
        let mut aliases = vec![];
        let mut index = vec![usize::MAX; lp.num_vars];
        for j in 0..lp.num_vars {
            if link.is_some() && j == z || lp.col_ptr[j] == lp.col_ptr[j + 1] {
                continue;
            }
            valid(lp.is_int[j] && lp.lx[j] == 0. && lp.ux[j] == 1.)?;
            if costs[j] == 0. && neighbor[j] {
                index[j] = choices.len();
                choices.push(j);
            } else if costs[j] == 0.
                && incident(lp, j)
                    .any(|i| lp.lc[i] == lp.uc[i] && lp.row_ptr[i + 1] - lp.row_ptr[i] == 2)
            {
                aliases.push(j);
            } else {
                outputs.push(j);
            }
        }
        valid(!choices.is_empty() && !outputs.is_empty() && aliases.len() <= 256)?;
        let words = outputs.len().div_ceil(64);
        // Cap scratch space at 16 MiB. Build transposed incidence from
        // covering rows with one output variable. Positive coefficients
        // at least the RHS imply a Boolean OR even after row scaling.
        valid(choices.len().checked_mul(words)? <= 2_097_152)?;
        let mut blocks = vec![vec![0u64; words]; choices.len()];
        for (k, &out) in outputs.iter().enumerate() {
            if k % 256 == 0 && Instant::now() >= end {
                return None;
            }
            let i = incident(lp, out).find(|&i| {
                let (rhs, sign) = if lp.lc[i] > 0. {
                    (lp.lc[i], 1.)
                } else if lp.uc[i] < 0. {
                    (-lp.uc[i], -1.)
                } else {
                    return false;
                };
                row(lp, i).all(|(j, a)| sign * a >= rhs && (j == out || index[j] != usize::MAX))
            })?;
            for (j, _) in row(lp, i).filter(|&(j, _)| j != out) {
                blocks[index[j]][k / 64] |= 1 << (k % 64);
            }
        }
        let costs = outputs.iter().map(|&j| costs[j]).collect();
        Some(Self {
            choices,
            aliases,
            outputs,
            blocks,
            costs,
            link,
        })
    }

    fn search(&self, end: Instant) -> Vec<u64> {
        // Start with every output active. Each additional choice removes
        // a union of outputs. Try each initial move to escape greedy traps.
        let mut best = vec![u64::MAX; self.blocks[0].len()];
        let full = self.costs.iter().sum::<f64>();
        let mut value = full;
        let mut active = best.clone();
        for start in 0..=self.blocks.len() {
            active.fill(u64::MAX);
            let mut cost = full;
            let mut forced = start.checked_sub(1);
            loop {
                if Instant::now() >= end {
                    return best;
                }
                let mut gain = 0.;
                let mut next = None;
                for (idx, mask) in self.blocks.iter().enumerate() {
                    if forced.is_some_and(|m| m != idx) {
                        continue;
                    }
                    if idx % 256 == 0 && Instant::now() >= end {
                        return best;
                    }
                    let mut saving = 0.;
                    for (w, (&a, &b)) in active.iter().zip(mask).enumerate() {
                        let mut bits = a & b;
                        while bits != 0 {
                            saving += self.costs[w * 64 + bits.trailing_zeros() as usize];
                            bits &= bits - 1;
                        }
                    }
                    if saving > gain || forced.is_some() {
                        gain = saving;
                        next = Some(mask);
                    }
                }
                forced = None;
                let Some(mask) = next else { break };
                for (a, &b) in active.iter_mut().zip(mask) {
                    *a &= !b;
                }
                cost -= gain;
                if cost < value {
                    best.copy_from_slice(&active);
                    value = cost;
                }
            }
        }
        best
    }

    fn close(&self, lp: &LinearProgram, active: &[u64]) -> Vec<f64> {
        let mut x = lp.lx.clone();
        let mut keep = vec![0u64; active.len()];
        for (i, &c) in self.costs.iter().enumerate() {
            if c < 0. {
                keep[i / 64] |= active[i / 64] & (1 << (i % 64));
            }
        }
        // Add every choice preserving the retained beneficial outputs.
        // Only costly outputs can disappear under this closure.
        let mut remaining = vec![u64::MAX; active.len()];
        for (&j, mask) in self.choices.iter().zip(&self.blocks) {
            if keep.iter().zip(mask).all(|(a, b)| a & b == 0) {
                x[j] = 1.;
                for (a, &b) in remaining.iter_mut().zip(mask) {
                    *a &= !b;
                }
            }
        }
        for (i, &j) in self.outputs.iter().enumerate() {
            x[j] = ((remaining[i / 64] >> (i % 64)) & 1) as f64;
        }
        // Recover binary copies and complements introduced by reformulation.
        for &j in &self.aliases {
            x[j] = f64::NAN;
        }
        let mut todo = self.aliases.clone();
        while !todo.is_empty() {
            let n = todo.len();
            todo.retain(|&j| {
                for i in incident(lp, j)
                    .filter(|&i| lp.lc[i] == lp.uc[i] && lp.row_ptr[i + 1] - lp.row_ptr[i] == 2)
                {
                    let mut terms = row(lp, i);
                    let (u, a) = terms.next().unwrap();
                    let (v, b) = terms.next().unwrap();
                    let val = if u == j {
                        (lp.lc[i] - b * x[v]) / a
                    } else {
                        (lp.lc[i] - a * x[u]) / b
                    };
                    if val.is_finite() {
                        x[j] = val;
                        return false;
                    }
                }
                true
            });
            if n == todo.len() {
                break;
            }
        }
        if let Some((z, rhs, coeff)) = &self.link {
            x[*z] = rhs + self.outputs.iter().map(|&j| coeff[j] * x[j]).sum::<f64>();
        }
        x
    }
}

pub(super) fn build(lp: &LinearProgram, end: Instant, remaining: &mut u64) -> Option<Proposal> {
    let system = Coverage::read(lp, end)?;
    let x = system.close(lp, &system.search(end));
    // A covering row alone cannot establish the converse implication.
    // Require a feasible lift before displacing any other construction.
    let (violation, cost) = super::super::eval_primal(lp, &x);
    valid(violation <= 1e-7)?;
    let bound = if violation == 0. {
        bound::prove(lp, &system, cost, end, remaining).unwrap_or(f64::NEG_INFINITY)
    } else {
        f64::NEG_INFINITY
    };
    Some(Proposal {
        point: Some(x),
        bound,
        iters: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    // Directly priced OR complements, without a score variable or
    // any reverse dependencies. Every input vector has a unique lift.
    fn sample(mut seed: u64, scaled: bool) -> (LinearProgram, f64) {
        let mut draw = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            seed >> 32
        };
        let mut costs = vec![0.; 6];
        let mut entries = Vec::new();
        let mut upper = Vec::new();
        let mut masks = Vec::new();
        for k in 0..13 {
            let mask = (draw() & 63) | (1 << (k % 6));
            masks.push(mask);
            let scale = if scaled { 2. + k as f64 } else { 1. };
            let size = mask.count_ones() as f64;
            costs.push((1. + (draw() % 7) as f64) * if k % 2 == 0 { -1. } else { 1. });
            let r = 2 * k;
            upper.extend([size * scale, -scale]);
            entries.extend([(r, 6 + k, size * scale), (r + 1, 6 + k, -scale)]);
            for j in 0..6 {
                if mask >> j & 1 != 0 {
                    entries.extend([(r, j, scale), (r + 1, j, -scale)]);
                }
            }
        }
        let oracle = (0u64..64)
            .map(|s| {
                masks
                    .iter()
                    .zip(&costs[6..])
                    .filter(|(m, _)| **m & s == 0)
                    .map(|(_, c)| *c)
                    .sum::<f64>()
            })
            .fold(f64::INFINITY, f64::min);
        if scaled {
            entries.reverse();
        }
        (
            LinearProgram::from_triplets(
                19,
                26,
                0.,
                costs,
                vec![0.; 19],
                vec![1.; 19],
                vec![f64::NEG_INFINITY; 26],
                upper,
                vec![true; 19],
                vec![],
                entries,
            ),
            oracle,
        )
    }

    #[test]
    fn projected_bounds_agree_with_exhaustive_binary_oracle() {
        let end = Instant::now() + Duration::from_secs(15);
        let mut solved = 0;
        for seed in 0..128 {
            for scaled in [false, true] {
                let (lp, opt) = sample(seed, scaled);
                let sys = Coverage::read(&lp, end).unwrap();
                let mut budget = 1_000;
                assert_eq!(bound::prove(&lp, &sys, opt, end, &mut budget), Some(opt));
                assert_eq!(bound::prove(&lp, &sys, opt + 1., end, &mut budget), None);
                let proposal = build(&lp, end, &mut budget).unwrap();
                let (err, cost) = super::super::super::eval_primal(&lp, &proposal.point.unwrap());
                assert_eq!(err, 0.);
                assert!(cost >= opt && proposal.bound <= opt);
                if proposal.bound.is_finite() {
                    assert_eq!(cost, opt);
                    solved += 1;
                }
            }
        }
        eprintln!("{} of 256 constructions certified", solved);
        assert!(solved > 0);
    }

    #[test]
    fn interrupted_search_and_missing_implications_leave_only_a_point() {
        let (mut lp, opt) = sample(22, false);
        let end = Instant::now() + Duration::from_secs(5);
        let sys = Coverage::read(&lp, end).unwrap();
        let mut one = 1;
        let candidate = build(&lp, end, &mut one).unwrap();
        assert!(candidate.point.is_some() && !candidate.bound.is_finite());
        assert_eq!(one, 1);
        let mut budget = 1000;
        assert_eq!(
            bound::prove(&lp, &sys, opt, Instant::now(), &mut budget),
            None
        );
        lp.uc[0] = f64::INFINITY;
        assert_eq!(bound::prove(&lp, &sys, opt, end, &mut budget), None);
        let mut invalid = lp.clone();
        invalid.c[6] = -0.5;
        let sys = Coverage::read(&invalid, end).unwrap();
        assert_eq!(bound::prove(&invalid, &sys, opt, end, &mut budget), None);
    }
}
