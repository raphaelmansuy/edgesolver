//! Detect a partition of identical capacity bins. For tight triplet instances,
//! every bin must be a full compatible triple to attain the volume bound.
use super::{
    kernels::{call, number},
    *,
};

struct Packing {
    mass: Vec<f64>,
    capacity: f64,
    bins: usize,
    conflict: Vec<Vec<bool>>,
}
impl Packing {
    fn detect(m: &Model) -> Option<Self> {
        let mut rows = vec![];
        for &id in &m.constraints {
            let Some(&[sum, cap]) = call(m, id, "<=") else {
                continue;
            };
            let weights = call(m, sum, "sum")?;
            rows.push((weights, number(m, cap)?));
        }
        let bins = rows.len();
        let &(terms, capacity) = rows.first()?;
        let n = terms.len();
        if n == 0 || n * bins != m.vars.len() || n > 4096 || capacity <= 0. {
            return None;
        }
        let mut mass = vec![];
        for (b, (row, c)) in rows.into_iter().enumerate() {
            if c != capacity || row.len() != n {
                return None;
            }
            for (j, &term) in row.iter().enumerate() {
                let &[bit, value, zero] = call(m, term, "?")? else {
                    return None;
                };
                if bit != m.vars[b * n + j].node || number(m, zero)? != 0. {
                    return None;
                }
                let w = number(m, value)?;
                if w <= 0. || w > capacity {
                    return None;
                }
                if b == 0 {
                    mass.push(w)
                } else if mass[j] != w {
                    return None;
                }
            }
        }
        let mut conflict = vec![vec![false; n]; n];
        for &(i, j) in &m.conflicts {
            if i >= n || j >= n {
                return None;
            }
            conflict[i][j] = true;
            conflict[j][i] = true;
        }
        Some(Self {
            mass,
            capacity,
            bins,
            conflict,
        })
    }
    fn triples(&self, run: &Run<'_>) -> Option<Vec<usize>> {
        let n = self.mass.len();
        if n > 126
            || !n.is_multiple_of(3)
            || n / 3 > self.bins
            || self.mass.iter().sum::<f64>() != self.capacity * (n / 3) as f64
        {
            return None;
        }
        let mut choices = vec![vec![]; n];
        for i in 0..n {
            for j in i + 1..n {
                if self.conflict[i][j] {
                    continue;
                }
                for k in j + 1..n {
                    if self.mass[i] + self.mass[j] + self.mass[k] == self.capacity
                        && !self.conflict[i][k]
                        && !self.conflict[j][k]
                    {
                        let mask = (1u128 << i) | (1u128 << j) | (1u128 << k);
                        for item in [i, j, k] {
                            choices[item].push(mask)
                        }
                    }
                }
            }
        }
        fn cover(
            left: u128,
            choices: &[Vec<u128>],
            selected: &mut Vec<u128>,
            fuel: &mut usize,
            run: &Run<'_>,
        ) -> bool {
            if left == 0 {
                return true;
            }
            if *fuel == 0 || run.opt.time_limit.is_some_and(|t| run.clock.elapsed() >= t) {
                return false;
            }
            *fuel -= 1;
            let mut fewest = usize::MAX;
            let mut branch = 0;
            let mut bits = left;
            while bits != 0 {
                let i = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let n = choices[i].iter().filter(|&&t| left & t == t).count();
                if n == 0 {
                    return false;
                }
                if n < fewest {
                    fewest = n;
                    branch = i
                }
            }
            for &t in &choices[branch] {
                if t & left == t {
                    selected.push(t);
                    if cover(left ^ t, choices, selected, fuel, run) {
                        return true;
                    }
                    selected.pop();
                }
            }
            false
        }
        let mut selected = vec![];
        let mut fuel = 100_000;
        if !cover((1 << n) - 1, &choices, &mut selected, &mut fuel, run) {
            return None;
        }
        let mut assignment = vec![0; n];
        for (b, &mask) in selected.iter().enumerate() {
            for (i, v) in assignment.iter_mut().enumerate() {
                if mask & (1 << i) != 0 {
                    *v = b
                }
            }
        }
        Some(assignment)
    }
    fn greedy(&self, order: &[usize]) -> Option<Vec<usize>> {
        let mut loads = vec![0.; self.bins];
        let mut members = vec![Vec::new(); self.bins];
        let mut assignment = vec![0; order.len()];
        for &i in order {
            let b = (0..self.bins)
                .filter(|&b| {
                    loads[b] + self.mass[i] <= self.capacity
                        && members[b].iter().all(|&j: &usize| !self.conflict[i][j])
                })
                .max_by(|&a, &b| loads[a].total_cmp(&loads[b]))?;
            assignment[i] = b;
            members[b].push(i);
            loads[b] += self.mass[i]
        }
        Some(assignment)
    }
}

pub(super) fn search(run: &mut Run<'_>) -> Result<bool> {
    let Some(problem) = Packing::detect(run.m) else {
        return Ok(false);
    };
    let n = problem.mass.len();
    let mut rng = Rng(run.opt.seed);
    let mut order: Vec<_> = (0..n).collect();
    order.sort_by(|&a, &b| problem.mass[b].total_cmp(&problem.mass[a]));
    let mut exact_cover = problem.triples(run);
    for pass in 0..run.opt.starts {
        if run.done() {
            break;
        }
        if pass > 0 {
            rng.shuffle(&mut order)
        }
        let Some(assignment) = exact_cover.take().or_else(|| problem.greedy(&order)) else {
            continue;
        };
        let mut x = vec![0.; run.m.vars.len()];
        for (j, b) in assignment.into_iter().enumerate() {
            x[b * n + j] = 1.
        }
        let score = run.m.score(&run.m.full(&x)?)?;
        run.starts += 1;
        run.observe(&score, &x);
    }
    Ok(run.best.first() == Some(&0.))
}
