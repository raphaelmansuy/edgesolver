//! Feasibility certificates for a dominant continuous cost and
//! disjunctions of linear inequalities. Omitted rows weaken the test.
use super::{LinearProgram, MipResult};
use std::time::Instant;

struct Row {
    terms: Vec<(usize, f64)>,
    lower: f64,
}
type Bounds = Vec<(f64, f64)>;
impl Row {
    fn possible(&self, b: &Bounds) -> bool {
        self.terms.iter().fold(0., |t, &(j, a)| {
            a.mul_add(if a > 0. { b[j].1 } else { b[j].0 }, t).next_up()
        }) >= self.lower
    }
    fn propagate(&self, b: &mut Bounds) -> Option<bool> {
        let mut changed = false;
        for &(j, a) in &self.terms {
            let mut rem = self.lower;
            for &(k, v) in &self.terms {
                if k != j {
                    rem = (-v)
                        .mul_add(if v > 0. { b[k].1 } else { b[k].0 }, rem)
                        .next_down();
                }
            }
            let (lo, hi) = &mut b[j];
            if a > 0. {
                let l = (rem / a).next_down();
                if l > *lo {
                    *lo = l;
                    changed = true;
                }
            } else {
                let h = (rem / a).next_up();
                if h < *hi {
                    *hi = h;
                    changed = true;
                }
            }
            if *lo > *hi {
                return None;
            }
        }
        Some(changed)
    }
}

pub(super) struct Test {
    groups: Vec<Vec<usize>>,
    rows: Vec<Vec<Row>>,
    plain: Vec<Row>,
    index: Vec<usize>,
    main: usize,
}

impl Test {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        if lp.num_vars > 2000
            || lp.num_cons > 2000
            || lp.lx.iter().any(|&v| v < 0.)
            || lp.c.iter().any(|&v| v < 0.)
        {
            return None;
        }
        let index: Vec<_> = (0..lp.num_vars).filter(|&j| !lp.is_int[j]).collect();
        if !(2..=48).contains(&index.len()) {
            return None;
        }
        let main = (0..index.len()).max_by(|&a, &b| lp.c[index[a]].total_cmp(&lp.c[index[b]]))?;
        if lp.c[index[main]] < 1e4 {
            return None;
        }
        let mut groups = vec![];
        let mut rows: Vec<Vec<Row>> = (0..lp.num_vars).map(|_| vec![]).collect();
        let mut plain = vec![];
        for i in 0..lp.num_cons {
            let r = lp.row_ptr[i]..lp.row_ptr[i + 1];
            if !(1..=20).contains(&r.len()) {
                continue;
            }
            if lp.lc[i] == 1.
                && r.clone().all(|k| {
                    lp.is_int[lp.col_idx[k]] && lp.row_val[k] == 1. && lp.ux[lp.col_idx[k]] == 1.
                })
            {
                groups.push(lp.col_idx[r].to_vec());
                continue;
            }
            let mut gates = r.clone().filter(|&k| lp.is_int[lp.col_idx[k]]);
            let gate = gates.next();
            if gates.next().is_some() {
                continue;
            }
            for (lower, sign) in [(lp.lc[i], 1.), (-lp.uc[i], -1.)] {
                if !lower.is_finite() {
                    continue;
                }
                let terms = r
                    .clone()
                    .filter(|&k| Some(k) != gate)
                    .map(|k| {
                        (
                            index.binary_search(&lp.col_idx[k]).unwrap(),
                            sign * lp.row_val[k],
                        )
                    })
                    .collect();
                if let Some(k) = gate {
                    rows[lp.col_idx[k]].push(Row {
                        terms,
                        lower: (lower - sign * lp.row_val[k]).next_down(),
                    });
                } else {
                    plain.push(Row { terms, lower });
                }
            }
        }
        groups.retain(|g| g.iter().all(|&j| !rows[j].is_empty()));
        if !(2..=96).contains(&groups.len()) {
            return None;
        }
        Some(Self {
            groups,
            rows,
            plain,
            index,
            main,
        })
    }
    fn impossible(
        &self,
        mut b: Bounds,
        mut chosen: Vec<usize>,
        budget: &mut u64,
        end: Option<Instant>,
    ) -> bool {
        if *budget == 0 || end.is_some_and(|d| Instant::now() >= d) {
            return false;
        }
        *budget -= 1;
        for _ in 0..64 {
            let mut changed = false;
            for r in self
                .plain
                .iter()
                .chain(chosen.iter().flat_map(|&j| &self.rows[j]))
            {
                let Some(update) = r.propagate(&mut b) else {
                    return true;
                };
                changed |= update;
            }
            if !changed {
                break;
            }
        }
        let mut best = vec![];
        for g in &self.groups {
            if g.iter().any(|j| chosen.contains(j)) {
                continue;
            }
            let possible: Vec<_> = g
                .iter()
                .copied()
                .filter(|&j| self.rows[j].iter().all(|r| r.possible(&b)))
                .collect();
            if possible.is_empty() {
                return true;
            }
            if best.is_empty() || possible.len() < best.len() {
                best = possible;
            }
        }
        if best.is_empty() {
            return false;
        }
        for j in best {
            chosen.push(j);
            if !self.impossible(b.clone(), chosen.clone(), budget, end) {
                return false;
            }
            chosen.pop();
        }
        true
    }
    pub(super) fn improve(
        self,
        lp: &LinearProgram,
        r: &mut MipResult,
        end: Option<Instant>,
        limit: u64,
    ) {
        let mut b: Vec<_> = self.index.iter().map(|&j| (lp.lx[j], lp.ux[j])).collect();
        let j = self.index[self.main];
        let mut budget = limit.saturating_sub(r.nodes).min(8192);
        let initial = budget;
        // If the dominant variable cannot stay below u, nonnegative
        // remaining costs certify c0+c_j*u. Never use a partial tree.
        for _ in 0..4 {
            let u = (r.dual_bound - lp.c0) * 1.1 / lp.c[j];
            if !u.is_finite() || u <= 0. {
                break;
            }
            b[self.main].1 = lp.ux[j].min(u);
            if !self.impossible(b.clone(), vec![], &mut budget, end) {
                break;
            }
            r.retain_bound(lp.c[j].mul_add(u, lp.c0).next_down());
        }
        r.nodes += initial - budget;
    }
}
