//! Small assignment models lifted to binary pair variables. Prove each
//! product from its two marginal rows, then branch on choices alone.
use super::{LinearProgram, MipResult, checked_optimum};
use crate::time::Instant;

struct Search {
    groups: Vec<Vec<usize>>,
    mask: Vec<u32>,
    cost: Vec<i64>,
    pair: Vec<Vec<i64>>,
    best: i64,
    solution: Vec<usize>,
    nodes: u64,
    limit: u64,
    end: Option<Instant>,
}
impl Search {
    fn visit(&mut self, chosen: &mut Vec<usize>, used: u32, total: i64) -> bool {
        if self.nodes == self.limit
            || (self.nodes.is_multiple_of(256) && self.end.is_some_and(|d| Instant::now() >= d))
        {
            return false;
        }
        self.nodes += 1;
        let depth = chosen.len();
        if depth == self.groups.len() {
            self.best = total;
            self.solution.clone_from(chosen);
            return true;
        }
        // Relax conflicts among future choices and drop their mutual
        // nonnegative pair costs. Each group still pays its cheapest
        // marginal cost against the already fixed prefix.
        let mut lower = total;
        let mut choices = [(0i64, 0usize); 10];
        let mut len = 0;
        for (i, g) in self.groups[depth..].iter().enumerate() {
            let mut min = i64::MAX;
            for &j in g {
                if self.mask[j] & used != 0 {
                    continue;
                }
                let delta = self.cost[j] + chosen.iter().map(|&k| self.pair[j][k]).sum::<i64>();
                min = min.min(delta);
                if i == 0 {
                    choices[len] = (delta, j);
                    len += 1;
                }
            }
            if min == i64::MAX {
                return true;
            }
            lower += min;
            if lower >= self.best {
                return true;
            }
        }
        choices[..len].sort_unstable();
        for &(delta, j) in &choices[..len] {
            if total + delta >= self.best {
                break;
            }
            chosen.push(j);
            if !self.visit(chosen, used | self.mask[j], total + delta) {
                return false;
            }
            chosen.pop();
        }
        true
    }
}

pub(super) fn solve(
    lp: &LinearProgram,
    end: Option<Instant>,
    budget: &mut u64,
) -> Option<MipResult> {
    let n = lp.num_vars;
    let integer = |v: f64| v.abs() <= 1e6 && v.fract() == 0.;
    if end.is_some_and(|d| Instant::now() >= d)
        || n > 6000
        || lp.num_cons > 3000
        || lp.lc != lp.uc
        || *budget < 2
        || !integer(lp.c0)
        || (0..n).any(|j| {
            !lp.is_int[j] || lp.lx[j] != 0. || lp.ux[j] != 1. || !integer(lp.c[j]) || lp.c[j] < 0.
        })
    {
        return None;
    }
    let mut mask = vec![0u32; n];
    let mut endpoints = vec![vec![]; n];
    let mut rows = vec![];
    let mut links = vec![];
    for i in 0..lp.num_cons {
        let mut cols = vec![];
        let mut parent = None;
        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
            let j = lp.col_idx[k];
            match lp.row_val[k] {
                1. => cols.push(j),
                -1. if parent.is_none() => parent = Some(j),
                _ => return None,
            }
        }
        if cols.is_empty() || cols.len() > 10 {
            return None;
        }
        match (parent, lp.lc[i]) {
            (None, 1.) if rows.len() < 20 => {
                for &j in &cols {
                    mask[j] |= 1 << rows.len();
                }
                rows.push(cols);
            }
            (Some(a), 0.) => {
                for &j in &cols {
                    if !endpoints[j].contains(&a) {
                        endpoints[j].push(a);
                    }
                }
                links.push((a, cols));
            }
            _ => return None,
        }
    }
    // Find a partition of the anchor columns into one-of groups.
    let anchors = (0..n).filter(|&j| mask[j] != 0).collect::<Vec<_>>();
    if anchors.len() > 100 || links.is_empty() {
        return None;
    }
    let mut index = vec![None; n];
    for (i, &a) in anchors.iter().enumerate() {
        index[a] = Some(i);
    }
    let mut covered = vec![false; n];
    let mut groups = vec![];
    for cols in rows {
        if cols.iter().all(|&j| !covered[j]) {
            for &j in &cols {
                covered[j] = true;
            }
            groups.push(cols.iter().map(|&a| index[a].unwrap()).collect::<Vec<_>>());
        }
    }
    if groups.len() > 10
        || anchors
            .iter()
            .any(|&a| !covered[a] || !endpoints[a].is_empty())
    {
        return None;
    }
    let mut pair = vec![vec![0; anchors.len()]; anchors.len()];
    for (j, e) in endpoints.iter().enumerate() {
        if covered[j] {
            continue;
        }
        let &[a, b] = e.as_slice() else { return None };
        pair[index[a]?][index[b]?] += lp.c[j] as i64;
        pair[index[b]?][index[a]?] += lp.c[j] as i64;
    }
    // Each child implies both parents. In a link sum y=a, the
    // opposite parents are distinct members of one exclusive row.
    // Hence a=b=1 forces the corresponding child to one as well.
    for (a, cols) in links {
        let mut common = u32::MAX;
        let mut other = vec![];
        for j in cols {
            let b = endpoints[j].iter().copied().find(|&b| b != a)?;
            if other.contains(&b) {
                return None;
            }
            other.push(b);
            common &= mask[b];
        }
        if common == 0 {
            return None;
        }
    }
    let now = Instant::now();
    let mut search = Search {
        groups,
        mask: anchors.iter().map(|&a| mask[a]).collect(),
        cost: anchors.iter().map(|&a| lp.c[a] as i64).collect(),
        pair,
        best: i64::MAX,
        solution: vec![],
        nodes: 0,
        limit: *budget / 2,
        end: end.map(|t| now + t.saturating_duration_since(now) / 3),
    };
    let done = search.visit(&mut vec![], 0, 0);
    *budget -= search.nodes;
    if !done || search.solution.is_empty() {
        return None;
    }
    let mut x = vec![0.; n];
    for i in search.solution {
        x[anchors[i]] = 1.;
    }
    for (j, e) in endpoints.iter().enumerate() {
        if let &[a, b] = e.as_slice() {
            x[j] = x[a] * x[b];
        }
    }
    let mut r = checked_optimum(lp, x, lp.c0 + search.best as f64)?;
    r.nodes = search.nodes;
    Some(r)
}
