//! Exact-one selections with interchangeable activation columns. Project
//! replicated packing rows to a conflict graph. At an articulation vertex
//! only one label crosses the separator, so block palettes can be renamed.
use super::{Instant, LinearProgram, Proposal, row, unique_columns, valid};

struct Palette {
    labels: Vec<usize>,
    choices: Vec<Vec<usize>>,
    adj: Vec<Vec<usize>>,
}

fn read(lp: &LinearProgram) -> Option<Palette> {
    let labels: Vec<_> = (0..lp.num_vars).filter(|&j| lp.c[j] != 0.).collect();
    let k = labels.len();
    valid(
        (2..=16).contains(&k)
            && lp.c0 == 0.
            && labels.iter().all(|&j| lp.c[j] == 1.)
            && lp.num_vars.is_multiple_of(k)
            && lp.is_int.iter().all(|&b| b)
            && (0..lp.num_vars).all(|j| lp.lx[j] == 0. && lp.ux[j] == 1.)
            && unique_columns(lp),
    )?;
    let mut group = vec![usize::MAX; lp.num_vars];
    let mut n = 0;
    for i in 0..lp.num_cons {
        if lp.lc[i] == 1. && lp.uc[i] == 1. {
            valid(lp.row_ptr[i + 1] - lp.row_ptr[i] == k)?;
            for (j, a) in row(lp, i) {
                valid(a == 1. && lp.c[j] == 0. && group[j] == usize::MAX)?;
                group[j] = n;
            }
            n += 1;
        }
    }
    valid((n + 1) * k == lp.num_vars && n > 0)?;
    let mut slots = vec![vec![usize::MAX; k]; n];
    let mut packs = vec![vec![]; k];
    for i in 0..lp.num_cons {
        if lp.lc[i] == 1. && lp.uc[i] == 1. {
            continue;
        }
        valid(lp.uc[i] == 0. && lp.row_ptr[i + 1] - lp.row_ptr[i] <= 65)?;
        let mut label = None;
        for (j, a) in row(lp, i) {
            if lp.c[j] != 0. {
                valid(a == -1. && label.is_none())?;
                label = labels.binary_search(&j).ok();
            } else {
                valid(a == 1.)?;
            }
        }
        let color = label?;
        let mut vertices = vec![];
        for (j, _) in row(lp, i).filter(|&(j, _)| lp.c[j] == 0.) {
            let v = group[j];
            let slot = &mut slots[v][color];
            valid(*slot == usize::MAX || *slot == j)?;
            *slot = j;
            vertices.push(v);
        }
        vertices.sort_unstable();
        packs[color].push(vertices);
    }
    // Every vertex has a bijection between choices and paid columns.
    for (v, slots) in slots.iter().enumerate() {
        let mut copy = slots.clone();
        copy.sort_unstable();
        copy.dedup();
        valid(copy.len() == k && copy.iter().all(|&j| group.get(j) == Some(&v)))?;
    }
    for set in &mut packs {
        set.sort_unstable();
    }
    valid(packs.windows(2).all(|pair| pair[0] == pair[1]))?;
    let mut adj = vec![vec![]; n];
    for vertices in &packs[0] {
        for &v in vertices {
            adj[v].extend(vertices.iter().copied().filter(|&u| u != v));
        }
    }
    for neighbors in &mut adj {
        neighbors.sort_unstable();
        neighbors.dedup();
    }
    Some(Palette {
        labels,
        choices: slots,
        adj,
    })
}

// Iterative Tarjan traversal. Reverse finishing order places a parent block
// before every child, even for paths longer than the process stack.
fn blocks(adj: &[Vec<usize>]) -> Option<Vec<Vec<usize>>> {
    let mut time = 0;
    let mut rank = vec![0; adj.len()];
    let mut low = rank.clone();
    let mut edges = vec![];
    let mut out = vec![];
    for root in 0..adj.len() {
        if rank[root] != 0 {
            continue;
        }
        time += 1;
        rank[root] = time;
        low[root] = time;
        let mut stack = vec![(root, usize::MAX, 0)];
        while let Some((v, parent, p)) = stack.pop() {
            if let Some(&u) = adj[v].get(p) {
                stack.push((v, parent, p + 1));
                if rank[u] == 0 {
                    edges.push((v, u));
                    time += 1;
                    rank[u] = time;
                    low[u] = time;
                    stack.push((u, v, 0));
                } else if u != parent && rank[u] < rank[v] {
                    edges.push((v, u));
                    low[v] = low[v].min(rank[u]);
                }
            } else if v != root {
                low[parent] = low[parent].min(low[v]);
                if low[v] >= rank[parent] {
                    let mut vertices = vec![];
                    loop {
                        let e = edges.pop()?;
                        vertices.extend([e.0, e.1]);
                        if e == (parent, v) {
                            break;
                        }
                    }
                    vertices.sort_unstable();
                    vertices.dedup();
                    valid(vertices.len() <= 96)?;
                    out.push(vertices);
                }
            }
        }
    }
    out.reverse();
    Some(out)
}

// None is interruption. Only a fully explored contradiction proves a bound.
fn paint(
    adj: &[Vec<usize>],
    colors: &mut [u32],
    palette: u32,
    used: u32,
    end: Instant,
) -> Option<bool> {
    valid(Instant::now() < end)?;
    let mut best = None;
    for (j, list) in adj.iter().enumerate() {
        if colors[j] != 0 {
            continue;
        }
        let available = palette & !list.iter().fold(0, |m, &v| m | colors[v]);
        if available == 0 {
            return Some(false);
        }
        let key = (
            available.count_ones(),
            std::cmp::Reverse(list.len()),
            j,
            available,
        );
        best = Some(best.map_or(key, |prev| key.min(prev)));
    }
    let Some((_, _, j, available)) = best else {
        return Some(true);
    };
    // Unused colors are symmetric until first appearance.
    let unused = palette & !used;
    let mut mask = available & (used | (unused & unused.wrapping_neg()));
    while mask != 0 {
        let bit = mask & mask.wrapping_neg();
        colors[j] = bit;
        if paint(adj, colors, palette, used | bit, end)? {
            return Some(true);
        }
        mask -= bit;
    }
    colors[j] = 0;
    Some(false)
}

pub(super) fn build(lp: &LinearProgram, end: Instant) -> Option<Proposal> {
    let graph = read(lp)?;
    let mut assigned = vec![0u32; graph.adj.len()];
    let mut price = 1;
    for block in blocks(&graph.adj)? {
        let adj: Vec<Vec<_>> = block
            .iter()
            .map(|&v| {
                graph.adj[v]
                    .iter()
                    .filter_map(|j| block.binary_search(j).ok())
                    .collect()
            })
            .collect();
        let mut colors = vec![0; block.len()];
        while !paint(&adj, &mut colors, (1 << price) - 1, 0, end)? {
            price += 1;
            valid(price <= graph.labels.len())?;
        }
        let shared = block
            .iter()
            .enumerate()
            .filter(|&(_, &v)| assigned[v] != 0)
            .collect::<Vec<_>>();
        valid(shared.len() <= 1)?;
        if let Some(&(j, &v)) = shared.first() {
            let (a, b) = (colors[j], assigned[v]);
            for color in &mut colors {
                if *color == a {
                    *color = b
                } else if *color == b {
                    *color = a
                }
            }
        }
        for (&v, bit) in block.iter().zip(colors) {
            assigned[v] = bit;
        }
    }
    let mut x = vec![0.; lp.num_vars];
    for (&bit, choices) in assigned.iter().zip(&graph.choices) {
        let k = bit.max(1).trailing_zeros() as usize;
        x[choices[k]] = 1.;
        x[graph.labels[k]] = 1.;
    }
    Some(Proposal {
        point: Some(x),
        bound: price as f64,
        iters: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn all_five_vertex_graphs_match_enumeration() {
        let end = Instant::now() + Duration::from_secs(30);
        let pairs: Vec<_> = (0..5).flat_map(|u| (0..u).map(move |v| (u, v))).collect();
        for mask in 0..1024 {
            let edges: Vec<_> = pairs
                .iter()
                .enumerate()
                .filter_map(|(i, &e)| (mask & (1 << i) != 0).then_some(e))
                .collect();
            let exact = (1usize..=5)
                .find(|&k| {
                    (0..k.pow(5)).any(|code| {
                        edges
                            .iter()
                            .all(|&(u, v)| code / k.pow(u as u32) % k != code / k.pow(v as u32) % k)
                    })
                })
                .unwrap();
            let mut t = vec![];
            let mut m = 5;
            for color in 0..5 {
                let slot = |v: usize| 5 + 5 * v + color;
                for v in 0..5 {
                    t.extend([(v, slot(v), 1.), (m, slot(v), 1.), (m, color, -1.)]);
                    m += 1;
                }
                for &(a, b) in &edges {
                    t.extend([(m, slot(a), 1.), (m, slot(b), 1.), (m, color, -1.)]);
                    m += 1;
                }
            }
            let mut c = vec![0.; 30];
            c[..5].fill(1.);
            let mut lo = vec![f64::NEG_INFINITY; m];
            let mut hi = vec![0.; m];
            lo[..5].fill(1.);
            hi[..5].fill(1.);
            let mut lp = LinearProgram::from_triplets(
                30,
                m,
                0.,
                c,
                vec![0.; 30],
                vec![1.; 30],
                lo,
                hi,
                vec![true; 30],
                vec![],
                t,
            );
            let result = build(&lp, end).unwrap();
            assert_eq!(result.bound, exact as f64);
            let x = result.point.unwrap();
            assert_eq!(x[..5].iter().sum::<f64>(), result.bound);
            for i in 0..m {
                let activity = row(&lp, i).map(|(j, a)| a * x[j]).sum::<f64>();
                assert!((lp.lc[i]..=lp.uc[i]).contains(&activity));
            }
            if mask == 1023 {
                assert!(build(&lp, Instant::now()).is_none());
                lp.uc[m - 1] = 1.;
                assert!(build(&lp, end).is_none());
            }
        }
    }
}
