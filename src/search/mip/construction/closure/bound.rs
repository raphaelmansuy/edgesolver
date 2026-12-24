//! Prove that no cheaper binary pattern exists in a relaxation obtained
//! from one necessary implication per priced variable.
use super::{Coverage, LinearProgram, incident, row, valid};
use crate::time::Instant;

type Mask = Vec<u64>;
struct Search {
    moves: Vec<Mask>,
    suffix: Vec<Mask>,
    prices: Vec<(i64, Mask)>,
    target: i64,
    end: Instant,
}

impl Search {
    // A negative cost can be earned only if no selected choice
    // excludes that output. A positive cost must be paid if every
    // alternative in a covering row is absent. The two directions
    // are checked independently of the heuristic's interpretation.
    fn project(lp: &LinearProgram, sys: &Coverage, target: f64, end: Instant) -> Option<Self> {
        valid(
            sys.choices.len() <= 512 && lp.c0 == 0. && target.fract() == 0. && target.abs() <= 1e15,
        )?;
        if let Some((z, rhs, _)) = &sys.link {
            let k = lp.col_ptr[*z];
            valid(*rhs == 0. && lp.c[*z].abs() == 1. && lp.col_val[k].abs() == 1.)?;
        }
        valid(
            lp.c.iter()
                .enumerate()
                .all(|(j, &c)| c == 0. || lp.col_ptr[j] < lp.col_ptr[j + 1]),
        )?;
        let mut index = vec![None; lp.num_vars];
        for (i, &j) in sys.choices.iter().enumerate() {
            index[j] = Some(i);
        }
        let mut moves = vec![vec![0; sys.outputs.len().div_ceil(64)]; sys.choices.len()];
        let mut prices: Vec<(i64, Mask)> = Vec::new();
        let mut total = 0i64;
        for (bit, (&j, &c)) in sys.outputs.iter().zip(&sys.costs).enumerate() {
            if c == 0. {
                continue;
            }
            if bit % 256 == 0 {
                valid(Instant::now() < end)?;
            }
            valid(c.fract() == 0. && c.abs() <= 1e15)?;
            total += (c as i64).abs();
            valid(total <= 1_000_000_000_000_000)?;
            let i = incident(lp, j).find(|&i| {
                let side = if c < 0. { lp.uc[i] } else { -lp.uc[i] };
                side.is_finite()
                    && side > 0.
                    && row(lp, i).all(|(v, a)| {
                        if v == j {
                            c > 0. || a == side
                        } else {
                            index[v].is_some() && (c > 0. || a > 0.)
                        }
                    })
            })?;
            for (v, _) in row(lp, i).filter(|&(v, _)| v != j) {
                moves[index[v]?][bit / 64] |= 1 << (bit % 64);
            }
            if !prices.iter().any(|&(w, _)| w == c as i64) {
                valid(prices.len() < 16)?;
                prices.push((c as i64, vec![0; moves[0].len()]));
            }
            prices.iter_mut().find(|(w, _)| *w == c as i64)?.1[bit / 64] |= 1 << (bit % 64);
        }
        // Branch first on choices removing many expensive obligations.
        moves.sort_by_cached_key(|mask| {
            -prices
                .iter()
                .filter(|(w, _)| *w > 0)
                .map(|(w, b)| w * overlap(mask, b))
                .sum::<i64>()
        });
        let mut suffix = vec![vec![0; moves[0].len()]; moves.len() + 1];
        for i in (0..moves.len()).rev() {
            for (k, b) in moves[i].iter().enumerate() {
                suffix[i][k] = suffix[i + 1][k] | b;
            }
        }
        Some(Self {
            moves,
            suffix,
            prices,
            target: target as i64,
            end,
        })
    }

    fn exclude(&self, i: usize, live: &[u64], budget: &mut u64) -> bool {
        if *budget == 0 || ((*budget).is_multiple_of(64) && Instant::now() >= self.end) {
            return false;
        }
        *budget -= 1;
        let mut bound = 0;
        for (w, mask) in &self.prices {
            let count = if *w < 0 {
                overlap(live, mask)
            } else {
                live.iter()
                    .zip(mask)
                    .zip(&self.suffix[i])
                    .map(|((&a, &b), &possible)| (a & b & !possible).count_ones() as i64)
                    .sum()
            };
            bound += w * count;
        }
        if bound >= self.target {
            return true;
        }
        let Some(action) = self.moves.get(i) else {
            return false;
        };
        // If this choice can remove no penalty, omitting it dominates.
        let useful = self.prices.iter().any(|(w, mask)| {
            *w > 0
                && live
                    .iter()
                    .zip(mask)
                    .zip(action)
                    .any(|((&a, &b), &c)| a & b & c != 0)
        });
        if useful {
            let child: Mask = live.iter().zip(action).map(|(a, b)| a & !b).collect();
            if !self.exclude(i + 1, &child, budget) {
                return false;
            }
        }
        self.exclude(i + 1, live, budget)
    }
}

fn overlap(a: &[u64], b: &[u64]) -> i64 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x & y).count_ones() as i64)
        .sum()
}

pub(super) fn prove(
    lp: &LinearProgram,
    sys: &Coverage,
    target: f64,
    end: Instant,
    remaining: &mut u64,
) -> Option<f64> {
    valid(Instant::now() < end)?;
    let search = Search::project(lp, sys, target, end)?;
    let start = remaining.saturating_sub(1).min(250_000);
    let mut budget = start;
    let ok = search.exclude(0, &vec![u64::MAX; search.moves[0].len()], &mut budget);
    *remaining -= start - budget;
    ok.then_some(target)
}
