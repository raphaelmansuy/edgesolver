//! Directed quadratic assignment. A transposition changes only two rows and
//! two columns, with their four intersections counted exactly once.
use super::{
    kernels::{call, number},
    *,
};

struct Assignment<'a> {
    a: Vec<f64>,
    b: &'a [f64],
    n: usize,
}
impl<'a> Assignment<'a> {
    fn recognize(m: &'a Model) -> Option<Self> {
        let [list] = m.lists.as_slice() else {
            return None;
        };
        let n = list.len();
        if n < 3
            || n != m.vars.len()
            || !m.hints.is_empty()
            || m.constraints.iter().any(|&i| number(m, i) != Some(1.))
        {
            return None;
        }
        let &[(id, false)] = m.objectives.as_slice() else {
            return None;
        };
        let terms = call(m, id, "sum")?;
        if terms.len() != n * n {
            return None;
        }
        let mut table = None;
        let mut a = Vec::with_capacity(n * n);
        for (i, &term) in terms.iter().enumerate() {
            let &[coef, lookup] = call(m, term, "*")? else {
                return None;
            };
            a.push(number(m, coef)?);
            let node = &m.nodes[lookup];
            let Op::Table(t) = node.op else { return None };
            if table.replace(t).is_some_and(|old| old != t)
                || node.args != [m.vars[list[i / n]].node, m.vars[list[i % n]].node]
            {
                return None;
            }
        }
        let (width, b) = &m.tables[table?];
        if *width != n || b.len() != n * n || a.iter().chain(b.iter()).any(|x| !x.is_finite()) {
            return None;
        }
        Some(Self { a, b, n })
    }
    fn delta(&self, p: &[usize], i: usize, j: usize) -> f64 {
        let (a, b, n) = (&self.a, self.b, self.n);
        let (u, v) = (p[i], p[j]);
        let mut d = (a[i * n + i] - a[j * n + j]) * (b[v * n + v] - b[u * n + u])
            + (a[i * n + j] - a[j * n + i]) * (b[v * n + u] - b[u * n + v]);
        for (k, &w) in p.iter().enumerate() {
            if k != i && k != j {
                d += (a[i * n + k] - a[j * n + k]) * (b[v * n + w] - b[u * n + w])
                    + (a[k * n + i] - a[k * n + j]) * (b[w * n + v] - b[w * n + u]);
            }
        }
        d
    }
}
pub(super) fn search(run: &mut Run<'_>) -> Result<bool> {
    let Some(q) = Assignment::recognize(run.m) else {
        return Ok(false);
    };
    let n = q.n;
    let mut rng = Rng(run.opt.seed);
    let mut p: Vec<_> = (0..n).collect();
    let mut tabu = vec![0; n * n];
    let mut x = vec![0.; n];
    for _ in 0..run.opt.starts {
        if run.done() {
            break;
        }
        run.starts += 1;
        rng.shuffle(&mut p);
        tabu.fill(0);
        for step in 0..(10 * n) {
            for (v, &i) in x.iter_mut().zip(&p) {
                *v = i as f64
            }
            // Rebuild after each accepted move to avoid accumulating roundoff.
            let score = run.m.score(&run.m.full(&x)?)?;
            run.observe(&score, &x);
            if run.done() {
                break;
            }
            let mut best = f64::INFINITY;
            let mut mv = None;
            let mut ties = 0;
            'pairs: for i in 0..n {
                for j in i + 1..n {
                    // Reserve the last probe for verifying the selected move.
                    if run.probes + 1 >= run.opt.iterations || run.done() {
                        break 'pairs;
                    }
                    let delta = q.delta(&p, i, j);
                    run.probes += 1;
                    if (tabu[i * n + p[j]] > step || tabu[j * n + p[i]] > step)
                        && score[1] + delta >= run.best[1]
                    {
                        continue;
                    }
                    if delta < best {
                        best = delta;
                        ties = 0
                    }
                    if delta == best {
                        ties += 1;
                        if rng.index(ties) == 0 {
                            mv = Some((i, j))
                        }
                    }
                }
            }
            let Some((i, j)) = mv else { break };
            for idx in [i, j] {
                tabu[idx * n + p[idx]] = step + 2 + rng.index(n);
            }
            p.swap(i, j);
        }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn swap_changes_directed_edges_and_diagonal_once() {
        let n = 7;
        let b: Vec<_> = (0..n * n).map(|i| ((i * 7 + i * i) % 19) as f64).collect();
        let q = Assignment {
            a: (0..n * n).map(|i| ((i * 3 + i * i) % 13) as f64).collect(),
            b: &b,
            n,
        };
        let cost = |p: &[usize]| {
            q.a.iter()
                .enumerate()
                .map(|(k, w)| w * b[p[k / n] * n + p[k % n]])
                .sum::<f64>()
        };
        let mut p = vec![1, 3, 0, 4, 5, 2, 6];
        for i in 0..n {
            for j in i + 1..n {
                let after = cost(&p) + q.delta(&p, i, j);
                p.swap(i, j);
                assert_eq!(after, cost(&p));
            }
        }
    }
}
