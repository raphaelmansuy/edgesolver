//! Feasibility certificates for a dominant continuous cost and
//! disjunctions of linear inequalities. Omitted rows weaken the test.
use super::{LinearProgram, MipResult};
use crate::time::Instant;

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
    fn active_gate(&self, group: &[usize], b: &Bounds) -> Option<usize> {
        group.iter().copied().find(|&j| {
            self.rows[j]
                .iter()
                .all(|q| q.terms.iter().map(|&(k, w)| w * b[k].0).sum::<f64>() >= q.lower)
        })
    }
    // Pair coordinates that participate in precisely the same
    // disjunctions. Sweep possible placements in objective order.
    fn place(&self, lp: &LinearProgram, r: &mut MipResult, end: Option<Instant>) -> Option<()> {
        use crate::Rng;
        let mut signature = vec![0u128; self.index.len()];
        for (g, options) in self.groups.iter().enumerate() {
            for &j in options {
                for row in &self.rows[j] {
                    for &(k, _) in &row.terms {
                        signature[k] |= 1 << g;
                    }
                }
            }
        }
        let mut objects = vec![];
        for (k, &sig) in signature.iter().enumerate() {
            if sig == 0 || signature[..k].contains(&sig) {
                continue;
            }
            let other = signature.iter().rposition(|&s| s == sig)?;
            if other == k {
                return None;
            }
            let (a, b) = if lp.c[self.index[k]] >= lp.c[self.index[other]] {
                (k, other)
            } else {
                (other, k)
            };
            objects.push((a, b, sig));
        }
        if !(2..=16).contains(&objects.len()) {
            return None;
        }
        let mut rng = Rng(23);
        let obj = self.index[self.main];
        let lower = (r.dual_bound - lp.c0) / lp.c[obj];
        if !lower.is_finite() || lower <= 0. {
            return None;
        }
        let mut ceiling = lower * 2.;
        let tick = 10_f64.powf(lower.log10().floor() - 1.);
        for _ in 0..3000 {
            if end.is_some_and(|d| Instant::now() >= d) {
                break;
            }
            let mut b: Vec<_> = self.index.iter().map(|&j| (lp.lx[j], lp.ux[j])).collect();
            b[self.main].1 = ceiling;
            for row in &self.plain {
                row.propagate(&mut b)?;
            }
            let mut x = lp.lx.clone();
            let mut active = 0u128;
            let mut ok = true;
            rng.shuffle(&mut objects);
            for &(a, c, sig) in &objects {
                let mask = active & sig;
                active |= sig;
                let mut found = false;
                let (left, right) = b[a];
                let (bottom, top) = b[c];
                if !right.is_finite() || !top.is_finite() {
                    return None;
                }
                'grid: for u in 0..=32 {
                    let x0 = left + u as f64 * tick;
                    if x0 > right + 1e-7 {
                        break;
                    }
                    b[a] = (x0, x0);
                    for v in 0..=32 {
                        let y0 = bottom + v as f64 * tick;
                        if y0 > top + 1e-7 {
                            break;
                        }
                        b[c] = (y0, y0);
                        let mut todo = mask;
                        while todo != 0 {
                            let g = todo.trailing_zeros() as usize;
                            if self.active_gate(&self.groups[g], &b).is_none() {
                                break;
                            }
                            todo &= todo - 1;
                        }
                        if todo == 0 {
                            x[self.index[a]] = x0;
                            x[self.index[c]] = y0;
                            found = true;
                            break 'grid;
                        }
                    }
                }
                if !found {
                    ok = false;
                    break;
                }
            }
            if !ok {
                continue;
            }
            for g in &self.groups {
                let j = self.active_gate(g, &b)?;
                x[j] = 1.;
            }
            for q in &self.plain {
                let mut lo = q.lower;
                let mut coeff = 0.;
                for &(k, w) in &q.terms {
                    if k == self.main {
                        coeff = w;
                    } else {
                        lo -= w * x[self.index[k]];
                    }
                }
                if coeff > 0. {
                    x[obj] = x[obj].max((lo / coeff).ceil());
                }
            }
            let height = x[obj];
            let old = r.primal_obj;
            r.offer(lp, x);
            if r.primal_obj < old {
                ceiling = ceiling.min(height);
            }
        }
        Some(())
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
        self.place(lp, r, end);
    }
}
