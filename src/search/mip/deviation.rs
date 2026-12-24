//! Proportional load balancing. Condition on the total assigned weight
//! to separate the absolute deviations, then join small subsets by exact
//! cover. The grid and subset limits affect primal discovery only.
use super::{LinearProgram, MipResult};
use crate::time::Instant;

struct Bin {
    columns: Vec<usize>,
    plus: usize,
    minus: usize,
    row: usize,
    share: i32,
    limit: usize,
}

pub(super) struct Balance {
    bins: Vec<Bin>,
    weight: Vec<usize>,
}
impl Balance {
    pub(super) fn detect(lp: &LinearProgram) -> Option<Self> {
        if lp.num_cons > 1024
            || lp.num_vars > 512
            || lp.c0 != 0.
            || lp
                .is_int
                .iter()
                .zip(&lp.c)
                .any(|(&b, &c)| c != if b { 0. } else { 1. })
        {
            return None;
        }
        let row =
            |i: usize| (lp.row_ptr[i]..lp.row_ptr[i + 1]).map(|k| (lp.col_idx[k], lp.row_val[k]));
        let mut task = vec![None; lp.num_vars];
        let mut n = 0;
        let mut caps = vec![];
        let mut deviations = vec![];
        let mut weight = vec![0; lp.num_vars];
        for i in 0..lp.num_cons {
            if lp.lc[i] == 1. && lp.uc[i] == 1. && row(i).all(|(j, v)| lp.is_int[j] && v == 1.) {
                for (j, _) in row(i) {
                    task[j] = Some(n);
                }
                n += 1;
            } else if lp.uc[i].is_finite()
                && lp.uc[i] >= 1.
                && row(i).all(|(j, v)| lp.is_int[j] && v == 1.)
            {
                caps.push(i);
            } else if lp.lc[i] == 0. && lp.uc[i] == 0. {
                deviations.push(i);
            } else if lp.lc[i] == 0. && row(i).all(|(j, v)| lp.is_int[j] && (0.0..=1.).contains(&v))
            {
                for (j, v) in row(i) {
                    weight[j] = (v * 100.).round() as usize;
                }
            }
        }
        let m = caps.len();
        if !(2..=22).contains(&n)
            || !(2..=16).contains(&m)
            || deviations.len() != m
            || n * m + 2 * m != lp.num_vars
        {
            return None;
        }
        let mut bins = vec![];
        for i in caps {
            let mut columns = vec![None; n];
            for (j, _) in row(i) {
                columns[task[j]?] = Some(j);
            }
            let columns: Vec<_> = columns.into_iter().collect::<Option<_>>()?;
            let d = *deviations
                .iter()
                .find(|&&d| row(d).any(|(j, v)| v < 0. && columns.contains(&j)))?;
            let slack = |sign| {
                row(d)
                    .find(|&(j, v)| !lp.is_int[j] && v == sign)
                    .map(|(j, _)| j)
            };
            let (j, v) = row(d).find(|&(j, v)| lp.is_int[j] && v > 0. && weight[j] > 0)?;
            let share = (10000. * v / weight[j] as f64).round() as i32;
            if !(1..100).contains(&share) {
                return None;
            }
            bins.push(Bin {
                columns,
                plus: slack(1.)?,
                minus: slack(-1.)?,
                row: d,
                share,
                limit: (lp.uc[i] as usize).min(4),
            });
        }
        (bins.iter().map(|b| b.share).sum::<i32>() == 100).then_some(Self { bins, weight })
    }

    pub(super) fn improve(&self, lp: &LinearProgram, result: &mut MipResult, end: Option<Instant>) {
        let n = self.bins[0].columns.len();
        let mut tables = vec![];
        for b in &self.bins {
            if end.is_some_and(|d| Instant::now() >= d) {
                return;
            }
            let mut table = vec![vec![]; 401];
            table[0].push(0u32);
            for (k, &j) in b.columns.iter().enumerate() {
                let w = self.weight[j];
                for a in (0..=400 - w).rev() {
                    for r in 0..table[a].len() {
                        let mask = table[a][r];
                        if mask.count_ones() < b.limit as u32 {
                            table[a + w].push(mask | 1 << k);
                        }
                    }
                }
            }
            tables.push(table);
        }
        // Weights are in hundredths and target shares are percentages.
        // Positive and negative residual totals must be equal. Initially
        // search within 1.5 weight ticks on each side of zero.
        let mut search = Join {
            end,
            work: 0,
            pick: vec![0; self.bins.len()],
            best: vec![],
            limit: 150,
        };
        let mut order = vec![];
        for total in 0..=100 * n as i32 {
            if total % 128 == 0 && end.is_some_and(|d| Instant::now() >= d) {
                return;
            }
            let mut loss = 0;
            let mut entries = vec![];
            for (i, b) in self.bins.iter().enumerate() {
                let target = b.share * total;
                let mut opts = vec![];
                for load in (target / 100 - 1).max(0)..=(target / 100 + 2).min(400) {
                    let delta = load * 100 - target;
                    let masks = &tables[i][load as usize];
                    if delta.abs() < search.limit && !masks.is_empty() {
                        opts.push((delta, masks.as_slice()));
                    }
                }
                if opts.is_empty() {
                    break;
                }
                opts.sort_by_key(|a| a.0.abs());
                loss += opts[0].0.abs();
                entries.push((i, opts));
            }
            if entries.len() == self.bins.len() && loss < search.limit * 2 {
                entries.sort_by_key(|e| e.1.iter().map(|a| a.1.len()).sum::<usize>());
                order.push((loss, entries));
            }
        }
        order.sort_by_key(|a| a.0);
        for (loss, entries) in order {
            if loss >= 2 * search.limit || !search.visit(&entries, (1 << n) - 1, 0, 0, loss) {
                break;
            }
        }
        if search.best.is_empty() {
            return;
        }
        let mut x = vec![0.; lp.num_vars];
        for (b, mask) in self.bins.iter().zip(search.best) {
            for (k, &j) in b.columns.iter().enumerate() {
                if mask & (1 << k) != 0 {
                    x[j] = 1.;
                }
            }
        }
        for b in &self.bins {
            let v: f64 = (lp.row_ptr[b.row]..lp.row_ptr[b.row + 1])
                .map(|a| x[lp.col_idx[a]] * lp.row_val[a])
                .sum();
            x[b.plus] = (-v).max(0.);
            x[b.minus] = v.max(0.);
        }
        result.offer(lp, x);
    }
}

type Entry<'a> = (usize, Vec<(i32, &'a [u32])>);
struct Join {
    end: Option<Instant>,
    work: usize,
    pick: Vec<u32>,
    best: Vec<u32>,
    limit: i32,
}
impl Join {
    fn visit(&mut self, entries: &[Entry], free: u32, pos: i32, neg: i32, loss: i32) -> bool {
        let Some(((i, opts), tail)) = entries.split_first() else {
            if free == 0 && pos == neg && pos < self.limit {
                self.limit = pos;
                self.best.clone_from(&self.pick);
            }
            return true;
        };
        let rest = loss - opts[0].0.abs();
        for &(d, masks) in opts {
            let p = pos + d.max(0);
            let q = neg + (-d).max(0);
            if p >= self.limit || q >= self.limit || p + q + rest >= self.limit * 2 {
                continue;
            }
            for &mask in masks {
                self.work += 1;
                if self.work.is_multiple_of(65536)
                    && (self.work > 200_000_000 || self.end.is_some_and(|d| Instant::now() >= d))
                {
                    return false;
                }
                if free & mask != mask {
                    continue;
                }
                self.pick[*i] = mask;
                if !self.visit(tail, free ^ mask, p, q, rest) {
                    return false;
                }
            }
        }
        true
    }
}
