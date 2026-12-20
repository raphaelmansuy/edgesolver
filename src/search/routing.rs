//! A giant tour plus optimal capacity-respecting cuts. A split is an acyclic
//! shortest path on prefix lengths with lexicographic (vehicles, cost) labels.
use super::*;

pub(super) struct Metric<'a> {
    pub(super) demands: &'a [f64],
    pub(super) depot: &'a [f64],
    pub(super) arcs: &'a [f64],
    pub(super) cap: f64,
}
impl<'a> Metric<'a> {
    fn infer(m: &'a Model, n: usize) -> Option<Self> {
        let mut weight = None;
        for &id in &m.constraints {
            let e = &m.nodes[id];
            if !matches!(&e.op,Op::Call(op) if op=="<=") {
                continue;
            }
            let Op::Constant(cap) = m.nodes[e.args[1]].op else {
                continue;
            };
            if let Op::ListSumTable(_, k) = m.nodes[e.args[0]].op {
                weight = Some((k, cap));
                break;
            }
            let terms = &m.nodes[e.args[0]].args;
            if terms.len() != n {
                continue;
            }
            let term = &m.nodes[terms[0]];
            if !matches!(&term.op,Op::Call(s) if s=="?") {
                continue;
            }
            if let Op::Table(k) = m.nodes[term.args[1]].op {
                weight = Some((k, cap));
                break;
            }
        }
        let (k, cap) = weight?;
        let demands = &m.tables[k].1;
        let depot = &m
            .tables
            .iter()
            .enumerate()
            .find(|(i, (w, d))| *i != k && *w == 1 && d.len() == n)?
            .1
            .1;
        let arcs = &m
            .tables
            .iter()
            .find(|(w, d)| *w == n && d.len() == n * n)?
            .1;
        if demands.len() != n || demands.iter().any(|&x| x < 0. || x > cap) {
            return None;
        }
        Some(Self {
            demands,
            depot,
            arcs,
            cap,
        })
    }
    fn split(
        &self,
        order: &[usize],
        labels: &mut [(usize, f64)],
        pred: &mut [usize],
    ) -> (usize, f64) {
        let n = order.len();
        labels.fill((usize::MAX, f64::INFINITY));
        labels[0] = (0, 0.);
        for i in 0..n {
            let mut load = 0.;
            let mut path = self.depot[order[i]];
            let (vehicles, cost) = labels[i];
            for j in i..n {
                let v = order[j];
                load += self.demands[v];
                if load > self.cap {
                    break;
                }
                if j > i {
                    path += self.arcs[order[j - 1] * n + v]
                }
                let candidate = (vehicles + 1, cost + path + self.depot[v]);
                if candidate < labels[j + 1] {
                    labels[j + 1] = candidate;
                    pred[j + 1] = i
                }
            }
        }
        labels[n]
    }
}
pub(super) fn materialize(m: &Model, order: &[usize], cuts: &[usize]) -> Vec<f64> {
    let mut x: Vec<_> = m.vars.iter().map(|v| v.lo).collect();
    let mut start = 0;
    let mut used = vec![false; order.len()];
    for (idx, &(l, c)) in m.routes[0].iter().enumerate() {
        let end = cuts.get(idx).copied().unwrap_or(order.len());
        let route = &order[start..end];
        x[c] = route.len() as f64;
        used.fill(false);
        for &j in route {
            used[j] = true
        }
        let rest = (0..order.len()).filter(|&i| !used[i]);
        for (&p, v) in m.lists[l].iter().zip(route.iter().copied().chain(rest)) {
            x[p] = v as f64
        }
        start = end;
    }
    x
}
pub(super) fn search(run: &mut Run<'_>) -> Result<()> {
    let m = run.m;
    let group = &m.routes[0];
    if m.routes.len() != 1
        || group.len() != m.lists.len()
        || m.vars.len() != group.len() * (m.lists[group[0].0].len() + 1)
    {
        return Err("route search currently requires one partition covering all decisions".into());
    }
    let n = m.lists[group[0].0].len();
    let metric = Metric::infer(m, n);
    if let Some(d) = &metric
        && !run.opt.generic
        && routes_local::search(run, d)?
    {
        return Ok(());
    }
    let mut labels = vec![(0, 0.); n + 1];
    let mut pred = vec![0; n + 1];
    let mut rng = Rng(run.opt.seed);
    let mut order: Vec<_> = (0..n).collect();
    let mut best = order.clone();
    let mut candidate = Vec::with_capacity(n);
    let mut cuts = Vec::with_capacity(n);
    for start in 0..run.opt.starts {
        if run.done() {
            break;
        }
        run.starts += 1;
        if start % 3 == 0 {
            rng.shuffle(&mut order)
        } else {
            order.clone_from(&best)
        }
        let mut local = (usize::MAX, f64::INFINITY);
        let mut since = 0;
        let rounds = if metric.is_some() {
            (run.opt.iterations as usize / run.opt.starts).clamp(1, 25000)
        } else {
            128
        };
        for step in 0..rounds {
            if run.done() {
                break;
            }
            candidate.clone_from(&order);
            if step > 0 {
                let shake = since >= 180;
                for _ in 0..if shake { 3 + rng.index(4) } else { 1 } {
                    let i = rng.index(n);
                    let j = rng.index(n);
                    match rng.index(3) {
                        0 => candidate.swap(i, j),
                        1 => candidate[i.min(j)..=i.max(j)].reverse(),
                        _ => {
                            let v = candidate.remove(i);
                            candidate.insert(j, v)
                        }
                    }
                }
                if shake {
                    local = (usize::MAX, f64::INFINITY);
                    since = 0
                }
            }
            cuts.clear();
            if let Some(ref d) = metric {
                let score = d.split(&candidate, &mut labels, &mut pred);
                since += 1;
                if score > local {
                    run.probes += 1;
                    continue;
                }
                if score < local {
                    since = 0
                }
                order.clone_from(&candidate);
                let equal = score == local;
                local = score;
                if equal {
                    run.probes += 1;
                    continue;
                }
                let mut j = n;
                while j > 0 {
                    cuts.push(j);
                    j = pred[j]
                }
                cuts.reverse();
                cuts.truncate(group.len().saturating_sub(1));
            } else {
                cuts.extend((1..group.len()).map(|_| rng.index(n + 1)));
                cuts.sort_unstable();
            }
            let x = materialize(m, &candidate, &cuts);
            let score = m.score(&m.full(&x)?)?;
            if run.best.is_empty() || score < run.best {
                best.clone_from(&candidate)
            }
            run.observe(&score, &x);
        }
    }
    Ok(())
}
