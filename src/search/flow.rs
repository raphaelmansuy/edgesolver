//! Permutation flow shop. Recover the completion-time grid from its bottom
//! right cell. Verify every edge before using the Taillard insertion formula.
use super::{
    kernels::{call, number},
    *,
};
fn grid(m: &Model) -> Option<Vec<&[f64]>> {
    let [order] = m.lists.as_slice() else {
        return None;
    };
    let n = order.len();
    if n != m.vars.len()
        || !m.hints.is_empty()
        || m.constraints.iter().any(|&i| number(m, i) != Some(1.))
    {
        return None;
    }
    let &[(last, false)] = m.objectives.as_slice() else {
        return None;
    };
    let mut row = vec![last; n];
    let mut machines = vec![];
    loop {
        let mut cell = row[n - 1];
        let mut above = Vec::with_capacity(n);
        let mut table = None;
        for i in (0..n).rev() {
            if !machines.is_empty() && cell != row[i] {
                return None;
            }
            let &[base, time] = call(m, cell, "+")? else {
                return None;
            };
            let Op::Table(t) = m.nodes[time].op else {
                return None;
            };
            if table.replace(t).is_some_and(|v| v != t)
                || m.nodes[time].args != [m.vars[order[i]].node]
            {
                return None;
            }
            if let Some(&[left, up]) = call(m, base, "max") {
                above.push(up);
                cell = left;
            } else {
                cell = base;
            }
        }
        if number(m, cell) != Some(0.) {
            return None;
        }
        let (width, times) = &m.tables[table?];
        if *width != 1
            || times.len() != n
            || times
                .iter()
                .any(|&x| !(0.0..=1e9).contains(&x) || x.fract() != 0.)
        {
            return None;
        }
        machines.push(times.as_slice());
        if above.is_empty() {
            break;
        }
        if above.len() != n {
            return None;
        }
        above.reverse();
        row = above;
    }
    machines.reverse();
    Some(machines)
}

struct Insertion<'a> {
    times: Vec<&'a [f64]>,
    early: Vec<f64>,
    tail: Vec<f64>,
}
impl<'a> Insertion<'a> {
    fn new(times: Vec<&'a [f64]>) -> Self {
        let size = (times[0].len() + 1) * times.len();
        Self {
            times,
            early: vec![0.; size],
            tail: vec![0.; size],
        }
    }
    // Prefix completion and remaining critical path describe all ways a
    // critical path can cross the inserted column, one per machine.
    fn costs(&mut self, order: &[usize], job: usize, costs: &mut [f64]) {
        let m = self.times.len();
        let n = order.len();
        for (i, &j) in order.iter().enumerate() {
            let mut t: f64 = 0.;
            for k in 0..m {
                t = t.max(self.early[i * m + k]) + self.times[k][j];
                self.early[(i + 1) * m + k] = t;
            }
        }
        self.tail[n * m..(n + 1) * m].fill(0.);
        for (i, &j) in order.iter().enumerate().rev() {
            let mut t: f64 = 0.;
            for k in (0..m).rev() {
                t = t.max(self.tail[(i + 1) * m + k]) + self.times[k][j];
                self.tail[i * m + k] = t;
            }
        }
        for (i, cost) in costs[..=n].iter_mut().enumerate() {
            let mut t: f64 = 0.;
            *cost = 0.;
            for k in 0..m {
                t = t.max(self.early[i * m + k]) + self.times[k][job];
                *cost = cost.max(t + self.tail[i * m + k]);
            }
        }
    }
}
pub(super) fn search(run: &mut Run<'_>) -> Result<bool> {
    let Some(times) = grid(run.m) else {
        return Ok(false);
    };
    let n = times[0].len();
    let mut jobs: Vec<_> = (0..n).collect();
    let mut rng = Rng(run.opt.seed);
    let total: Vec<f64> = jobs
        .iter()
        .map(|&j| times.iter().map(|t| t[j]).sum())
        .collect();
    jobs.sort_by(|&i, &j| total[j].total_cmp(&total[i]));
    // A small fraction of the mean processing time allows occasional
    // uphill moves without coupling acceptance to the instance scale.
    let temperature = total.iter().sum::<f64>() / (n * times.len()) as f64 * 0.15;
    let mut insertion = Insertion::new(times);
    let mut costs = vec![0.; n];
    let mut current = vec![];
    for start in 0..run.opt.starts {
        if run.done() {
            break;
        }
        run.starts += 1;
        current.clear();
        if start > 0 {
            rng.shuffle(&mut jobs)
        }
        for &j in &jobs {
            insertion.costs(&current, j, &mut costs);
            let pos = (0..=current.len())
                .min_by(|&i, &k| costs[i].total_cmp(&costs[k]))
                .unwrap();
            current.insert(pos, j);
        }
        let mut accept = f64::INFINITY;
        let mut local = current.clone();
        for step in 0..=1200 {
            if run.done() {
                break;
            }
            let x: Vec<_> = current.iter().map(|&j| j as f64).collect();
            let score = run.m.score(&run.m.full(&x)?)?;
            run.observe(&score, &x);
            if score[1] <= accept || rng.unit() < ((accept - score[1]) / temperature).exp() {
                local.clone_from(&current);
                accept = score[1]
            } else {
                current.clone_from(&local);
            }
            if run.done() || step == 1200 {
                break;
            }
            // Destroy and reinsert a small random subset. Randomize ties
            // to explore other orders on a makespan plateau.
            let count = (1 + rng.index(5)).min(n);
            jobs.clear();
            for _ in 0..count {
                jobs.push(current.remove(rng.index(current.len())))
            }
            for &j in &jobs {
                insertion.costs(&current, j, &mut costs);
                let offset = rng.index(current.len() + 1);
                let pos = (0..=current.len())
                    .map(|i| (i + offset) % (current.len() + 1))
                    .min_by(|&i, &k| costs[i].total_cmp(&costs[k]))
                    .unwrap();
                current.insert(pos, j);
            }
        }
        jobs.clone_from(&current);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn insertion_matches_complete_schedule() {
        let d = vec![
            &[1., 4., 3., 8., 6.][..],
            &[2., 9., 1., 6., 4.],
            &[4., 2., 8., 1., 3.],
        ];
        let mut ins = Insertion::new(d.clone());
        let mut costs = [0.; 5];
        for n in (0..5).rev() {
            let order: Vec<_> = (0..n).rev().collect();
            ins.costs(&order, 4, &mut costs);
            for (i, &expected) in costs[..=n].iter().enumerate() {
                let mut seq = order.clone();
                seq.insert(i, 4);
                let mut ends = [0_f64; 3];
                for j in seq {
                    let mut t: f64 = 0.;
                    for k in 0..3 {
                        t = t.max(ends[k]) + d[k][j];
                        ends[k] = t;
                    }
                }
                assert_eq!(expected, ends[2]);
            }
        }
    }
}
