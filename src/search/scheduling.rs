//! Recognize fixed durations and chains of precedences. Generate machine
//! sequences by dispatching eligible tasks and scheduling at first availability.
use super::*;

pub(super) fn search(run: &mut Run<'_>) -> Result<bool> {
    let m = run.m;
    let tasks = m.intervals.len();
    let mut begin = BTreeMap::new();
    let mut end = BTreeMap::new();
    for (i, &(a, z)) in m.intervals.iter().enumerate() {
        begin.insert(a, i);
        end.insert(z, i);
    }
    let nodes: BTreeMap<_, _> = m
        .vars
        .iter()
        .enumerate()
        .map(|(i, v)| (v.node, i))
        .collect();
    let mut dur = vec![None; tasks];
    let mut succ = vec![vec![]; tasks];
    let mut indegree = vec![0; tasks];
    let mut station = vec![None; tasks];
    let mut used = vec![false; m.lists.len()];
    for &id in &m.constraints {
        let n = &m.nodes[id];
        // The full shop recognizer may decline a different objective
        // or extra constraints. Still dispatch the native permutations
        // and check every original constraint before accepting a candidate.
        if let Op::Machine(l) = n.op {
            if used[l] {
                return Ok(false);
            }
            used[l] = true;
            for (j, pair) in n.args[m.lists[l].len()..]
                .as_chunks::<2>()
                .0
                .iter()
                .enumerate()
            {
                let Some(&i) = begin.get(&pair[0]) else {
                    return Ok(false);
                };
                if end.get(&pair[1]) != Some(&i) || station[i].is_some() {
                    return Ok(false);
                }
                station[i] = Some((l, j));
            }
            continue;
        }
        let Op::Call(op) = &n.op else { continue };
        if n.args.len() != 2 {
            continue;
        }
        let (a, b) = (n.args[0], n.args[1]);
        if op == "==" {
            for (lhs, rhs) in [(a, b), (b, a)] {
                let e = &m.nodes[lhs];
                if matches!(&e.op,Op::Call(f) if f=="-")
                    && let Op::Constant(c) = m.nodes[rhs].op
                    && let Some(&i) = end.get(&e.args[0])
                    && begin.get(&e.args[1]) == Some(&i)
                    && c >= 0.
                    && c.fract() == 0.
                {
                    dur[i] = Some(c)
                }
            }
        }
        if op != "<=" {
            continue;
        }
        if let (Some(&i), Some(&j)) = (end.get(&a), begin.get(&b)) {
            succ[i].push(j);
            indegree[j] += 1;
        }
        let e = &m.nodes[a];
        if let Op::At(_) = e.op
            && let Some(&idx) = nodes.get(&e.args[0])
            && let Some(l) = m.lists.iter().position(|ls| ls.contains(&idx))
        {
            if m.lists[l].len() + 1 != e.args.len() {
                return Ok(false);
            }
            used[l] = true;
            for (j, task) in e.args[1..].iter().enumerate() {
                let Some(&i) = end.get(task) else {
                    return Ok(false);
                };
                station[i] = Some((l, j));
            }
        }
    }
    if dur.iter().any(Option::is_none)
        || used.contains(&false)
        || m.vars.len() != tasks * 2 + m.lists.iter().map(Vec::len).sum::<usize>()
    {
        return Ok(false);
    }
    if !m.lists.is_empty() && station.iter().any(Option::is_none) {
        return Ok(false);
    }
    let mut rng = Rng(run.opt.seed);
    let mut x = vec![0.; m.vars.len()];
    let mut available = vec![0.; tasks];
    let mut ready = Vec::with_capacity(tasks);
    let mut seen = vec![0; tasks];
    let mut cursor = vec![0; m.lists.len()];
    let mut free = vec![0.; m.lists.len()];
    let mut best_priority = vec![0.; tasks];
    for _ in 0..run.opt.starts {
        if run.done() {
            break;
        }
        run.starts += 1;
        let mut incumbent = vec![f64::INFINITY];
        for round in 0..(run.opt.iterations as usize / run.opt.starts).clamp(1, 5000) {
            if run.done() {
                break;
            }
            let mut priority = best_priority.clone();
            if round == 0 || round % 30 == 0 {
                for v in &mut priority {
                    *v = rng.unit()
                }
            } else {
                for _ in 0..1 + rng.index(5) {
                    priority[rng.index(tasks)] = rng.unit()
                }
            }
            cursor.fill(0);
            free.fill(f64::NEG_INFINITY);
            seen.copy_from_slice(&indegree);
            ready.clear();
            for (i, &(a, _)) in m.intervals.iter().enumerate() {
                available[i] = m.vars[nodes[&a]].lo;
                if seen[i] == 0 {
                    ready.push(i)
                }
            }
            let mut valid = true;
            for _ in 0..tasks {
                if ready.is_empty() {
                    return Ok(false);
                }
                let release =
                    |i: usize| station[i].map_or(available[i], |(l, _)| available[i].max(free[l]));
                // Giffler-Thompson conflict set on the earliest finishing machine.
                let &first = ready
                    .iter()
                    .min_by(|&&i, &&j| {
                        (release(i) + dur[i].unwrap()).total_cmp(&(release(j) + dur[j].unwrap()))
                    })
                    .unwrap();
                let cut = release(first) + dur[first].unwrap();
                let which = station[first].map(|s| s.0);
                let pos = ready
                    .iter()
                    .enumerate()
                    .filter(|&(_, &i)| {
                        i == first || (station[i].map(|s| s.0) == which && release(i) < cut)
                    })
                    .min_by(|&(_, &i), &(_, &j)| priority[i].total_cmp(&priority[j]))
                    .unwrap()
                    .0;
                let i = ready.swap_remove(pos);
                let (a, z) = m.intervals[i];
                let t = release(i);
                let finish = t + dur[i].unwrap();
                if finish > m.vars[nodes[&z]].hi {
                    valid = false;
                    break;
                }
                x[nodes[&a]] = t;
                x[nodes[&z]] = finish;
                if let Some((l, j)) = station[i] {
                    if cursor[l] >= m.lists[l].len() {
                        return Ok(false);
                    }
                    x[m.lists[l][cursor[l]]] = j as f64;
                    cursor[l] += 1;
                    free[l] = finish;
                }
                for &j in &succ[i] {
                    available[j] = available[j].max(finish);
                    seen[j] -= 1;
                    if seen[j] == 0 {
                        ready.push(j)
                    }
                }
            }
            if !valid {
                if run.best.is_empty()
                    && (round >= 63 || run.opt.time_limit.is_some_and(|d| run.clock.elapsed() >= d))
                {
                    return Ok(false);
                }
                continue;
            }
            let score = m.score(&m.full(&x)?)?;
            if score <= incumbent || round == 0 {
                best_priority = priority;
                incumbent = score.clone()
            }
            run.observe(&score, &x);
        }
    }
    Ok(!run.best.is_empty())
}
