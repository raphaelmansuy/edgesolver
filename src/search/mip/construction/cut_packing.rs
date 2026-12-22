//! Pack nonempty, edge-disjoint cuts. Copies can be permuted, so search
//! by nondecreasing cut cardinality and erase the labels until lifting.
use super::{Instant, LinearProgram, Proposal, row, unique_columns, valid};
use std::collections::{BTreeMap, BTreeSet};

struct Copy {
    label: usize,
    edges: Vec<usize>,
    vertices: Vec<(u64, usize)>,
    anchor: usize,
}
struct Packing {
    copies: Vec<Copy>,
    slack: Vec<usize>,
}

impl Packing {
    fn read(lp: &LinearProgram) -> Option<Self> {
        let labels: Vec<_> = (0..lp.num_vars).filter(|&j| lp.c[j] != 0.).collect();
        valid(
            (2..=64).contains(&labels.len())
                && lp.c0 == 0.
                && labels.iter().all(|&j| lp.c[j] == -1.)
                && lp.num_vars <= 10000
                && (0..lp.num_vars).all(|j| lp.is_int[j] && lp.lx[j] == 0. && lp.ux[j] == 1.)
                && unique_columns(lp),
        )?;
        let mut activated = BTreeMap::new();
        let mut edge_id = vec![None; lp.num_vars];
        let mut partitions = vec![];
        let mut gates = BTreeMap::new();
        let mut fixed = BTreeSet::new();
        for i in 0..lp.num_cons {
            let terms: Vec<_> = row(lp, i).collect();
            if let Some(&(label, _)) = terms.iter().find(|&&(j, _)| lp.c[j] != 0.) {
                valid(
                    lp.uc[i] == 0.
                        && terms.iter().all(|&(j, a)| {
                            if j == label {
                                a == 1.
                            } else {
                                lp.c[j] == 0. && a == -1.
                            }
                        }),
                )?;
                valid(
                    activated
                        .insert(
                            label,
                            terms
                                .iter()
                                .filter_map(|&(j, _)| (j != label).then_some(j))
                                .collect::<Vec<_>>(),
                        )
                        .is_none(),
                )?;
            } else if lp.lc[i] == 1. && lp.uc[i] == 1. {
                valid(terms.len() == labels.len() + 1 && partitions.len() < 64)?;
                for &(j, a) in &terms {
                    valid(a == 1. && edge_id[j].replace(partitions.len()).is_none())?;
                }
                partitions.push(terms);
            } else if terms.len() == 1 && lp.lc[i] == 0. && lp.uc[i] == 0. {
                fixed.insert(terms[0].0);
            } else {
                // Each of the four odd-parity triples is excluded by
                // a different facet of the XOR hull. Test all eight.
                let mut t = terms;
                t.sort_by_key(|&(j, _)| j);
                let [(a, x), (b, y), (c, z)] = t[..] else {
                    return None;
                };
                valid([x, y, z].iter().all(|v| v.abs() == 1.))?;
                let bits = gates.entry([a, b, c]).or_insert(0xffu8);
                for k in 0..8 {
                    let v =
                        x * (k & 1) as f64 + y * ((k >> 1) & 1) as f64 + z * ((k >> 2) & 1) as f64;
                    if !(lp.lc[i]..=lp.uc[i]).contains(&v) {
                        *bits &= !(1 << k)
                    }
                }
            }
        }
        let m = partitions.len();
        valid(m > 0 && activated.len() == labels.len())?;
        let mut endpoints = vec![None; lp.num_vars];
        for (t, mask) in gates {
            valid(mask == 0b0110_1001)?;
            let j = t.iter().position(|&v| edge_id[v].is_some())?;
            let (a, b) = (t[(j + 1) % 3], t[(j + 2) % 3]);
            valid(
                edge_id[a].is_none()
                    && edge_id[b].is_none()
                    && endpoints[t[j]].replace((a, b)).is_none(),
            )?;
        }
        let mut used = vec![false; lp.num_vars];
        let mut copies: Vec<Copy> = vec![];
        for (label, mut edges) in activated {
            valid(edges.len() == m)?;
            edges.sort_by_key(|&j| edge_id[j]);
            let mut stars = BTreeMap::new();
            for (i, &j) in edges.iter().enumerate() {
                valid(edge_id[j] == Some(i) && !std::mem::replace(&mut used[j], true))?;
                let (a, b) = endpoints[j]?;
                for v in [a, b] {
                    *stars.entry(v).or_insert(0u64) |= 1 << i;
                }
            }
            let mut vertices: Vec<_> = stars.into_iter().map(|(j, star)| (star, j)).collect();
            vertices.sort_unstable();
            valid(vertices.len() <= 21)?;
            for &(_, v) in &vertices {
                valid(!std::mem::replace(&mut used[v], true))?
            }
            if let Some(first) = copies.first() {
                valid(
                    first
                        .vertices
                        .iter()
                        .map(|p| p.0)
                        .eq(vertices.iter().map(|p| p.0)),
                )?;
            }
            let anchor = vertices
                .iter()
                .position(|p| fixed.contains(&p.1))
                .unwrap_or(0);
            copies.push(Copy {
                label,
                edges,
                vertices,
                anchor,
            });
        }
        let slack = partitions
            .iter()
            .map(|r| r.iter().find(|p| !used[p.0]).map(|p| p.0))
            .collect::<Option<_>>()?;
        Some(Self { copies, slack })
    }
}

#[derive(Clone, Copy)]
struct Cut {
    mask: u64,
    side: usize,
}
fn enumerate(stars: &[(u64, usize)], m: usize, end: Instant) -> Option<Vec<Cut>> {
    let mut by_size = vec![vec![]; m + 1];
    let mut mask = 0u64;
    // A complement crosses exactly the same edges. Hold one vertex
    // fixed and toggle a single star at each Gray-code step.
    for k in 1usize..1 << (stars.len() - 1) {
        if k % 4096 == 0 {
            valid(Instant::now() < end)?
        }
        mask ^= stars[k.trailing_zeros() as usize].0;
        if mask != 0 {
            by_size[mask.count_ones() as usize].push(Cut {
                mask,
                side: k ^ (k >> 1),
            })
        }
    }
    Some(by_size.into_iter().flatten().collect())
}

fn pack(
    cuts: &[Cut],
    used: u64,
    m: usize,
    need: usize,
    solution: &mut Vec<Cut>,
    end: Instant,
) -> Option<bool> {
    if need == 0 {
        return Some(true);
    }
    let max = (m - used.count_ones() as usize) / need;
    for (i, &c) in cuts.iter().enumerate() {
        if i % 4096 == 0 {
            valid(Instant::now() < end)?
        }
        if c.mask.count_ones() as usize > max {
            break;
        }
        if c.mask & used != 0 {
            continue;
        }
        solution.push(c);
        if pack(&cuts[i + 1..], used | c.mask, m, need - 1, solution, end)? {
            return Some(true);
        }
        solution.pop();
    }
    Some(false)
}
pub(super) fn build(lp: &LinearProgram, end: Instant) -> Option<Proposal> {
    let p = Packing::read(lp)?;
    let m = p.slack.len();
    let cuts = enumerate(&p.copies[0].vertices, m, end)?;
    let mut selection = vec![];
    for n in (1..=m.min(p.copies.len())).rev() {
        if pack(&cuts, 0, m, n, &mut selection, end)? {
            break;
        }
    }
    let mut x = vec![0.; lp.num_vars];
    for &j in &p.slack {
        x[j] = 1.
    }
    for (layer, cut) in p.copies.iter().zip(&selection) {
        x[layer.label] = 1.;
        for (i, &(_, j)) in layer.vertices.iter().enumerate() {
            x[j] = ((cut.side >> i ^ cut.side >> layer.anchor) & 1) as f64;
        }
        for (i, &j) in layer.edges.iter().enumerate() {
            if cut.mask >> i & 1 != 0 {
                x[j] = 1.;
                x[p.slack[i]] = 0.
            }
        }
    }
    let bound = -(selection.len() as f64);
    valid(super::super::eval_primal(lp, &x) == (0., bound))?;
    Some(Proposal {
        point: Some(x),
        bound,
        iters: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn all_four_vertex_cut_packings_match_subset_dp() {
        let end = Instant::now() + Duration::from_secs(5);
        let pairs = [(0, 1), (0, 2), (0, 3), (1, 2), (1, 3), (2, 3)];
        for graph in 1..64 {
            let mut stars = [(0u64, 0); 4];
            let mut m = 0;
            for (i, &(a, b)) in pairs.iter().enumerate() {
                if graph >> i & 1 == 1 {
                    stars[a].0 |= 1 << m;
                    stars[b].0 |= 1 << m;
                    m += 1;
                }
            }
            let cuts = enumerate(&stars, m, end).unwrap();
            let mut dp = vec![0; 1 << m];
            for side in 1..8 {
                let mut mask = 0;
                for (i, &(a, _)) in stars.iter().enumerate() {
                    if side >> i & 1 == 1 {
                        mask ^= a as usize
                    }
                }
                if mask == 0 {
                    continue;
                }
                for s in 0..dp.len() {
                    if s & mask == 0 {
                        dp[s | mask] = dp[s | mask].max(dp[s] + 1);
                    }
                }
            }
            let exact = *dp.iter().max().unwrap();
            for need in 1..=m {
                assert_eq!(
                    pack(&cuts, 0, m, need, &mut vec![], end),
                    Some(need <= exact)
                );
            }
            assert!(pack(&cuts, 0, m, 1, &mut vec![], Instant::now()).is_none());
        }
    }
}
