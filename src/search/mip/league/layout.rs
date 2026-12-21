//! Recover a proposed order from incidences alone. No inference here is
//! trusted for bounds. The ordinary detector checks the reordered equations.
use super::LinearProgram;

/// A slot equation has one bye (appears in one slot) and the two
/// orientations of each fixture (each appears in two slots).
pub(super) fn recover(lp: &LinearProgram) -> Option<Vec<usize>> {
    let m = lp.num_vars;
    if !(100..=10000).contains(&m) || lp.num_cons > 20000 || lp.row_val.len() > 500_000 {
        return None;
    }
    let aux: Vec<_> = (0..m).filter(|&j| !lp.is_int[j]).collect();
    if aux.len() != 3 {
        return None;
    }
    let range = |i: usize| lp.row_ptr[i]..lp.row_ptr[i + 1];
    let unit = |i: usize| lp.row_val[range(i)].iter().all(|&v| v == 1.);
    let exact = |i: usize| lp.lc[i] == 1. && lp.uc[i] == 1. && unit(i);
    let n = (4..=16).step_by(4).find(|&n| {
        let d = (m - 3) / (n * n);
        d * n * n == m - 3
            && (6.max(n)..=30).contains(&d)
            && (0..lp.num_cons)
                .filter(|&i| range(i).len() == 2 * n - 1 && exact(i))
                .count()
                == n * d
    })?;
    let days = (m - 3) / (n * n);
    let mut slots = vec![Vec::new(); m];
    let mut links = vec![Vec::new(); m];
    let mut windows = vec![Vec::new(); m];
    let mut within = vec![false; m];
    for i in 0..lp.num_cons {
        let js = &lp.col_idx[range(i)];
        if js.len() == 2 * n - 1 && exact(i) {
            for &j in js {
                slots[j].push(i);
            }
        } else if js.len() == days && exact(i) {
            for &j in js {
                within[j] = true;
            }
        } else if js.len() == 2 && lp.uc[i] == 1. && unit(i) {
            links[js[0]].push(js[1]);
            links[js[1]].push(js[0]);
        } else if js.len() == 5 * (n - 1) && lp.uc[i] == 3. && unit(i) {
            for &j in js {
                windows[j].push(i);
            }
        }
    }
    // Consecutive-bye exclusions give one path per team. Prefix covers
    // distinguish the start from the end by its higher incidence degree.
    let degree = |j: usize| lp.col_ptr[j + 1] - lp.col_ptr[j];
    let mut seen = vec![false; m];
    let mut teams = Vec::new();
    for first in 0..m {
        if slots[first].len() != 1 || links[first].len() != 1 || seen[first] {
            continue;
        }
        let mut path = vec![];
        let mut j = first;
        loop {
            if slots[j].len() != 1 || seen[j] || links[j].len() > 2 {
                return None;
            }
            seen[j] = true;
            path.push(j);
            let Some(&next) = links[j].iter().find(|&&k| !seen[k]) else {
                break;
            };
            j = next;
        }
        if path.len() != days {
            return None;
        }
        if degree(first) < degree(j) {
            path.reverse();
        }
        teams.push(path);
    }
    if teams.len() != n {
        return None;
    }
    // Both endpoints of a game are now identified by their slot rows.
    let mut owner = vec![None; lp.num_cons];
    for (a, path) in teams.iter().enumerate() {
        for (t, &j) in path.iter().enumerate() {
            if owner[slots[j][0]].replace((a, t)).is_some() {
                return None;
            }
        }
    }
    let index = |a: usize, b: usize, t: usize| (a * n + b) * days + t;
    let mut games = vec![Vec::new(); m - 3];
    for (j, pair) in slots.iter().enumerate() {
        if let &[i, k] = pair.as_slice() {
            let (a, t) = owner[i]?;
            let (b, s) = owner[k]?;
            if t != s || a == b {
                return None;
            }
            games[index(a, b, t)].push(j);
            games[index(b, a, t)].push(j);
        }
    }
    // A window contains only one venue for its team. Follow one arbitrary
    // orientation along the first team's calendar, then use the opponent's
    // opposite orientation as its own home reference on that date.
    let same = |x: usize, y: usize| {
        windows[x]
            .iter()
            .any(|w| windows[y].binary_search(w).is_ok())
    };
    let mut home = vec![0; m - 3];
    for t in 0..days {
        for a in 0..n {
            let b = usize::from(a == 0);
            let &[x, y] = games[index(a, b, t)].as_slice() else {
                return None;
            };
            let anchor = if a > 0 {
                if home[index(0, a, t)] == x { y } else { x }
            } else if t == 0 || same(x, home[index(0, b, t - 1)]) {
                x
            } else {
                y
            };
            for k in 0..n {
                if k == a {
                    continue;
                }
                let &[p, q] = games[index(a, k, t)].as_slice() else {
                    return None;
                };
                home[index(a, k, t)] = if same(anchor, p) { p } else { q };
            }
        }
    }
    // Intra-division requirements have one equation per orientation.
    let mut order: Vec<_> = (0..n).collect();
    order.sort_by_key(|&a| a != 0 && !within[home[index(0, a, 0)]]);
    let mut map = aux;
    for &a in &order {
        for &b in &order {
            if a != b {
                map.extend_from_slice(&home[index(a, b, 0)..index(a, b, 0) + days]);
            }
        }
        map.extend_from_slice(&teams[a]);
    }
    Some(map)
}

/// A bijective change of coordinates preserves the complete LP, including
/// costs and bounds. Keep original names and witnesses in the caller.
pub(super) fn reorder(lp: &LinearProgram, map: &[usize]) -> Option<LinearProgram> {
    let n = lp.num_vars;
    if map.len() != n {
        return None;
    }
    let mut inv = vec![None; n];
    for (k, &j) in map.iter().enumerate() {
        if inv.get_mut(j)?.replace(k).is_some() {
            return None;
        }
    }
    let mut terms = Vec::with_capacity(lp.row_val.len());
    for i in 0..lp.num_cons {
        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
            terms.push((i, inv[lp.col_idx[k]]?, lp.row_val[k]));
        }
    }
    let perm = |v: &[f64]| map.iter().map(|&j| v[j]).collect();
    Some(LinearProgram::from_triplets(
        n,
        lp.num_cons,
        lp.c0,
        perm(&lp.c),
        perm(&lp.lx),
        perm(&lp.ux),
        lp.lc.clone(),
        lp.uc.clone(),
        map.iter().map(|&j| lp.is_int[j]).collect(),
        vec![],
        terms,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovering_a_scrambled_calendar_requires_a_bijection() {
        let (n, d) = (4, 8);
        let m = 3 + n * n * d;
        let mut rows = vec![];
        let mut terms = vec![];
        let mut add = |lo, hi, cols: Vec<usize>| {
            let i = rows.len();
            rows.push((lo, hi));
            terms.extend(cols.into_iter().map(|j| (i, j, 1.)));
        };
        let col = |a, b, t| 3 + (a * n + b) * d + t;
        for a in 0..n {
            for t in 0..d {
                let mut slot = vec![col(a, a, t)];
                for b in 0..n {
                    if a != b {
                        slot.extend([col(a, b, t), col(b, a, t)]);
                    }
                }
                add(1., 1., slot);
                if t > 0 {
                    add(0., 1., vec![col(a, a, t - 1), col(a, a, t)]);
                }
            }
            add(0., 2., vec![col(a, a, 0)]);
            for b in 0..n {
                if a != b && a / 2 == b / 2 {
                    add(1., 1., (0..d).map(|t| col(a, b, t)).collect());
                }
            }
            for t in 0..=d - 5 {
                for away in [false, true] {
                    let mut w = vec![];
                    for b in 0..n {
                        if a != b {
                            w.extend(
                                (t..t + 5).map(|s| if away { col(b, a, s) } else { col(a, b, s) }),
                            );
                        }
                    }
                    add(0., 3., w);
                }
            }
        }
        let (lo, hi) = rows.into_iter().unzip();
        let lp = LinearProgram::from_triplets(
            m,
            terms.last().unwrap().0 + 1,
            0.,
            vec![0.; m],
            vec![0.; m],
            vec![1.; m],
            lo,
            hi,
            (0..m).map(|j| j >= 3).collect(),
            vec![],
            terms,
        );
        let map: Vec<_> = (0..m).map(|j| j * 37 % m).collect();
        let input = reorder(&lp, &map).unwrap();
        let mut order = recover(&input).unwrap();
        let out = reorder(&input, &order).unwrap();
        assert_eq!(out.is_int, lp.is_int);
        for block in order[3..].chunks_exact(d) {
            assert!(block.windows(2).all(|p| map[p[0]] + 1 == map[p[1]]));
        }
        order[1] = order[0];
        assert!(reorder(&input, &order).is_none());
    }
}
