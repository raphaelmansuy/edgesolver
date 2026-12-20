//! Graph recognition is deliberately conservative. Check operand identities,
//! variable domains and objective directions, then rescore on the original DAG.
use super::*;
use crate::model::Id;

pub(super) fn call<'a>(m: &'a Model, id: Id, name: &str) -> Option<&'a [Id]> {
    let node = &m.nodes[id];
    matches!(&node.op,Op::Call(op) if op==name).then_some(node.args.as_slice())
}
pub(super) fn number(m: &Model, i: Id) -> Option<f64> {
    if let Op::Constant(x) = m.nodes[i].op {
        Some(x)
    } else {
        None
    }
}
fn integer(m: &Model, i: Id) -> Option<usize> {
    let x = number(m, i)?;
    (x.fract() == 0. && (0.0..=1e9).contains(&x)).then_some(x as usize)
}
fn squared(m: &Model, id: Id) -> Option<(f64, Id)> {
    let &[diff, exp] = call(m, id, "pow")? else {
        return None;
    };
    if number(m, exp)? != 2. {
        return None;
    }
    let &[a, b] = call(m, diff, "-")? else {
        return None;
    };
    number(m, a)
        .map(|v| (v, b))
        .or_else(|| number(m, b).map(|v| (v, a)))
}
fn centers(m: &Model, rows: &[Id]) -> Option<(Vec<Vec<f64>>, usize)> {
    if !m.constraints.is_empty() || !m.vars.iter().all(|v| v.real) {
        return None;
    }
    let k = call(m, *rows.first()?, "min")?.len();
    if k == 0 || k > rows.len() || !m.vars.len().is_multiple_of(k) {
        return None;
    }
    let d = m.vars.len() / k;
    let mut data = Vec::with_capacity(rows.len());
    for &id in rows {
        let cols = call(m, id, "min")?;
        if cols.len() != k {
            return None;
        }
        let mut row = Vec::with_capacity(d);
        for (c, &col) in cols.iter().enumerate() {
            let terms = call(m, col, "sum")?;
            if terms.len() != d {
                return None;
            }
            for (j, &term) in terms.iter().enumerate() {
                let (v, node) = squared(m, term)?;
                let var = &m.vars[c * d + j];
                if var.node != node || v < var.lo || v > var.hi {
                    return None;
                }
                if c == 0 {
                    row.push(v)
                } else if row[j] != v {
                    return None;
                }
            }
        }
        data.push(row)
    }
    Some((data, k))
}
fn labels(m: &Model, clusters: &[Id]) -> Option<Vec<Vec<f64>>> {
    let k = clusters.len();
    let n = m.constraints.len();
    if k < 2 || k > n || k.checked_mul(n)? != m.vars.len() {
        return None;
    }
    let mut data = vec![vec![]; n];
    for (c, &cluster) in clusters.iter().enumerate() {
        let columns = call(m, cluster, "sum")?;
        if c > 0 && columns.len() != data[0].len() {
            return None;
        }
        for (d, &column) in columns.iter().enumerate() {
            let items = call(m, column, "sum")?;
            if items.len() != n {
                return None;
            }
            let mut center = None;
            for (i, &id) in items.iter().enumerate() {
                let &[bit, term, zero] = call(m, id, "?")? else {
                    return None;
                };
                if bit != m.vars[c * n + i].node || number(m, zero)? != 0. {
                    return None;
                }
                let (value, mu) = squared(m, term)?;
                if center.replace(mu).is_some_and(|old| old != mu) {
                    return None;
                }
                if c == 0 {
                    data[i].push(value)
                } else if value != data[i][d] {
                    return None;
                }
            }
            let &[empty, zero, ratio] = call(m, center?, "?")? else {
                return None;
            };
            let &[sum, count] = call(m, ratio, "/")? else {
                return None;
            };
            let &[size, z] = call(m, empty, "==")? else {
                return None;
            };
            if size != count || number(m, zero)? != 0. || number(m, z)? != 0. {
                return None;
            }
            let bits = call(m, count, "sum")?;
            let values = call(m, sum, "sum")?;
            if bits.len() != n || values.len() != n {
                return None;
            }
            for (i, &id) in values.iter().enumerate() {
                let &[bit, v, zero] = call(m, id, "?")? else {
                    return None;
                };
                if bit != m.vars[c * n + i].node
                    || bit != bits[i]
                    || number(m, v)? != data[i][d]
                    || number(m, zero)? != 0.
                {
                    return None;
                }
            }
        }
    }
    for (i, &constraint) in m.constraints.iter().enumerate() {
        let &[sum, rhs] = call(m, constraint, "==")? else {
            return None;
        };
        if number(m, rhs)? != 1.
            || !call(m, sum, "sum")?
                .iter()
                .copied()
                .eq((0..k).map(|c| m.vars[c * n + i].node))
        {
            return None;
        }
    }
    Some(data)
}
fn median(m: &Model, terms: &[Id]) -> Option<crate::median::Graph> {
    let &[c] = m.constraints.as_slice() else {
        return None;
    };
    let &[sum, rhs] = call(m, c, "==").or_else(|| call(m, c, "<="))? else {
        return None;
    };
    let p = integer(m, rhs)?;
    let n = m.vars.len();
    if p == 0
        || p > n
        || n != terms.len()
        || !call(m, sum, "sum")?
            .iter()
            .copied()
            .eq(m.vars.iter().map(|v| v.node))
    {
        return None;
    }
    let mut costs = vec![];
    let mut sentinel = f64::INFINITY;
    let mut largest = 0;
    for &id in terms {
        let row = call(m, id, "min")?;
        if row.len() != n {
            return None;
        }
        let mut d = Vec::with_capacity(n);
        for (&j, v) in row.iter().zip(&m.vars) {
            let &[bit, a, b] = call(m, j, "?")? else {
                return None;
            };
            if bit != v.node {
                return None;
            }
            let val = integer(m, a)? as i64;
            largest = largest.max(val);
            sentinel = sentinel.min(number(m, b)?);
            d.push(val);
        }
        costs.push(d)
    }
    if sentinel < largest as f64 {
        return None;
    }
    Some(crate::median::Graph { d: costs, p })
}
fn weights(m: &Model, root: Id) -> Option<Vec<usize>> {
    if let Op::Dot(coefficients) = &m.nodes[root].op {
        if !m.nodes[root]
            .args
            .iter()
            .copied()
            .eq(m.vars.iter().map(|v| v.node))
        {
            return None;
        }
        return coefficients
            .iter()
            .map(|&x| (x.fract() == 0. && (0.0..=1e9).contains(&x)).then_some(x as usize))
            .collect();
    }
    let terms = call(m, root, "sum")?;
    if terms.len() != m.vars.len() {
        return None;
    }
    terms
        .iter()
        .zip(&m.vars)
        .map(|(&term, var)| {
            let &[a, b] = call(m, term, "*")? else {
                return None;
            };
            if a == var.node {
                integer(m, b)
            } else if b == var.node {
                integer(m, a)
            } else {
                None
            }
        })
        .collect()
}
fn knapsack(run: &mut Run<'_>, root: Id) -> Option<(Vec<f64>, bool)> {
    let m = run.m;
    let &[constraint] = m.constraints.as_slice() else {
        return None;
    };
    let &[sum, rhs] = call(m, constraint, "<=")? else {
        return None;
    };
    let cap = integer(m, rhs)?;
    let mass = weights(m, sum)?;
    let price = weights(m, root)?;
    let n = mass.len();
    if [&price, &mass]
        .iter()
        .any(|a| a.iter().map(|&v| v as u64).sum::<u64>() > 9_007_199_254_740_991)
    {
        return None;
    }
    // Price the capacity at the first fractional item. All bounds below
    // are exact integers scaled by its weight, including ties in density.
    let mut order: Vec<_> = (0..n).filter(|&i| mass[i] > 0).collect();
    order.sort_unstable_by(|&i, &j| {
        let cross = |i: usize, j: usize| price[i] as u64 * mass[j] as u64;
        cross(j, i).cmp(&cross(i, j)).then(i.cmp(&j))
    });
    let mut greedy: Vec<_> = mass.iter().map(|&w| if w == 0 { 1. } else { 0. }).collect();
    let mut room = cap;
    let mut first = None;
    for &i in &order {
        if mass[i] <= room {
            room -= mass[i];
            greedy[i] = 1.;
        } else {
            first.get_or_insert(i);
        }
    }
    let Some(pivot) = first else {
        return Some((greedy, true));
    };
    let (num, den) = (price[pivot] as i128, mass[pivot] as i128);
    let profit = |i: usize| price[i] as i128 * den - mass[i] as i128 * num;
    let upper = cap as i128 * num + (0..n).map(|i| profit(i).max(0)).sum::<i128>();
    let lower = (0..n)
        .filter(|&i| greedy[i] == 1.)
        .map(|i| price[i] as i128)
        .sum::<i128>();
    let slack = upper - lower * den;
    if slack < den {
        return Some((greedy, true));
    }
    // First ask if we can ATTAIN the rounded dual bound. For this
    // narrower question only the fractional remainder can be lost. A
    // completed miss excludes this target. The second pass can then
    // concentrate on all strict improvements to the feasible incumbent.
    let mut target = upper / den;
    for _ in 0..4 {
        let budget = upper - den * target;
        if (0..n)
            .filter(|&i| profit(i).abs() <= budget)
            .take(513)
            .count()
            > 512
        {
            break;
        }
        let Some((x, value)) = residual(run, &mass, &price, cap, profit, budget) else {
            break;
        };
        if value == target {
            return Some((x, true));
        }
        target -= 1;
        if target == lower {
            return Some((greedy, true));
        }
        if value == target {
            return Some((x, true));
        }
    }
    let Some((x, value)) = residual(run, &mass, &price, cap, profit, slack - den) else {
        return Some((greedy, false));
    };
    Some((if value > lower { x } else { greedy }, true))
}

fn residual(
    run: &Run<'_>,
    mass: &[usize],
    price: &[usize],
    cap: usize,
    profit: impl Fn(usize) -> i128,
    slack: i128,
) -> Option<(Vec<f64>, i128)> {
    let n = mass.len();
    // Excluding a positive reduced profit (or including a negative one)
    // loses at least its magnitude. Fix only when the loss exceeds slack.
    let mut free = vec![];
    let mut x = vec![0.; n];
    let mut cap = cap;
    for i in 0..n {
        let d = profit(i);
        if d > slack {
            x[i] = 1.;
            cap = cap.checked_sub(mass[i])?;
        } else if d >= -slack {
            free.push(i);
        }
    }
    let width = cap + 1;
    let cells = width.checked_mul(free.len())?;
    if cells > 80_000_000 || cap > 2_000_000 {
        return None;
    }
    let mut best = vec![0u64; width];
    let mut trace = vec![0u64; cells.div_ceil(64)];
    for (k, &i) in free.iter().enumerate() {
        if run.opt.time_limit.is_some_and(|d| run.clock.elapsed() >= d) {
            return None;
        }
        for j in (mass[i]..=cap).rev() {
            let next = best[j - mass[i]] + price[i] as u64;
            if next > best[j] {
                best[j] = next;
                let idx = k * width + j;
                trace[idx / 64] |= 1 << (idx % 64);
            }
        }
    }
    let mut j = cap;
    for (k, &i) in free.iter().enumerate().rev() {
        let idx = k * width + j;
        if (trace[idx / 64] >> (idx % 64)) & 1 != 0 {
            x[i] = 1.;
            j -= mass[i];
        }
    }
    let value = x
        .iter()
        .zip(price)
        .filter(|(a, _)| **a == 1.)
        .map(|(_, p)| *p as i128)
        .sum();
    Some((x, value))
}
pub(super) fn search(run: &mut Run<'_>) -> Result<Option<(&'static str, bool)>> {
    let m = run.m;
    if !m.lists.is_empty()
        || !m.intervals.is_empty()
        || m.vars.is_empty()
        || run.opt.iterations < 2
        || run.opt.time_limit == Some(Duration::ZERO)
    {
        return Ok(None);
    }
    let &[(id, max)] = m.objectives.as_slice() else {
        return Ok(None);
    };
    let terms = call(m, id, "sum");
    let binary = m.vars.iter().all(|v| !v.real && v.lo == 0. && v.hi == 1.);
    let expired = || run.opt.time_limit.is_some_and(|d| run.clock.elapsed() >= d);
    let mut starts = run.opt.starts.min(run.opt.iterations as usize);
    let (name, x, proven) = if !max
        && let Some(terms) = terms
        && let Some((data, k)) = centers(m, terms)
    {
        let fit = crate::cluster::solve_until(&data, k, run.opt.seed, starts, expired)?;
        starts = fit.starts;
        let x = fit
            .centers
            .into_iter()
            .flatten()
            .zip(&m.vars)
            .map(|(a, v)| a.clamp(v.lo, v.hi))
            .collect();
        ("centroid-relocation", x, false)
    } else if binary
        && !max
        && let Some(terms) = terms
        && let Some(data) = labels(m, terms)
    {
        let fit = crate::cluster::solve_until(&data, terms.len(), run.opt.seed, starts, expired)?;
        starts = fit.starts;
        let mut x = vec![0.; m.vars.len()];
        for (i, &c) in fit.labels.iter().enumerate() {
            x[c * data.len() + i] = 1.
        }
        ("partition-relocation", x, false)
    } else if binary
        && !max
        && m.vars.len() > 16
        && let Some(terms) = terms
        && let Some(g) = median(m, terms)
    {
        let mut x = vec![0.; m.vars.len()];
        let fit = g.solve_until(run.opt.seed, starts, expired)?;
        starts = fit.starts;
        for j in fit.sites {
            x[j - 1] = 1.
        }
        ("median-exchange", x, false)
    } else if binary
        && max
        && let Some((x, exact)) = knapsack(run, id)
    {
        (
            if exact {
                "capacity-dp"
            } else {
                "density-packing"
            },
            x,
            exact,
        )
    } else {
        return Ok(None);
    };
    let score = m.score(&m.full(&x)?)?;
    if score[0] != 0. {
        return Ok(None);
    }
    run.starts = if max { 1 } else { starts };
    run.observe(&score, &x);
    run.probes = run.starts as u64;
    Ok(Some((name, proven)))
}
