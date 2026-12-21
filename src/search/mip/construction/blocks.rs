//! Project unit flows onto small edge blocks. Ignoring additional design
//! constraints, deleting cycles and allowing paths to split all relax the
//! problem. Only the purchased capacities need to remain integral.
use super::{Instant, LinearProgram, positive, row, valid};
use crate::search::simplex::solve_dual_simplex;
use std::collections::BTreeMap;

struct Commodity {
    weight: i64,
    arcs: Vec<(usize, usize)>,
    start: usize,
    end: usize,
}
struct Network {
    groups: Vec<Commodity>,
    size: i64,
    fees: Vec<i64>,
}
impl Network {
    fn read(lp: &LinearProgram) -> Option<Self> {
        valid(
            lp.c0 == 0.
                && lp.is_int.iter().all(|&b| b)
                && lp.lx.iter().all(|&x| x == 0.)
                && lp.c.iter().all(|&v| positive(v).is_some()),
        )?;
        let links: Vec<_> = (0..lp.num_vars)
            .filter(|&j| lp.ux[j] == f64::INFINITY)
            .collect();
        let e = links.len();
        valid((2..=60).contains(&e) && lp.num_cons > 2 * e)?;
        let q = lp.row_ptr[1].checked_sub(1)?;
        valid((1..=128).contains(&q) && lp.num_vars == e + 2 * e * q)?;
        let size = -row(lp, 0).last()?.1;
        positive(size)?;
        let mut key = vec![None; lp.num_vars];
        let mut count = vec![0; e];
        let mut groups: Vec<_> = row(lp, 0)
            .take(q)
            .map(|(_, a)| Commodity {
                weight: a as i64,
                arcs: vec![(usize::MAX, usize::MAX); 2 * e],
                start: usize::MAX,
                end: usize::MAX,
            })
            .collect();
        for i in 0..2 * e {
            valid(lp.uc[i] == 0. && lp.row_ptr[i + 1] - lp.row_ptr[i] == q + 1)?;
            let (link, v) = row(lp, i).last()?;
            let t = links.binary_search(&link).ok()?;
            valid(v == -size && count[t] < 2)?;
            let a = t * 2 + count[t];
            count[t] += 1;
            for (k, (j, w)) in row(lp, i).take(q).enumerate() {
                valid(
                    lp.ux[j] == 1.
                        && w == lp.c[j]
                        && w == groups[k].weight as f64
                        && key[j].replace((k, a)).is_none(),
                )?;
            }
        }
        for i in 2 * e..lp.num_cons {
            if lp.lc[i] != lp.uc[i] {
                continue;
            }
            let mut owner = None;
            for (j, v) in row(lp, i) {
                let (k, a) = key[j]?;
                valid(owner.is_none_or(|z| z == k) && v.abs() == 1.)?;
                owner = Some(k);
                let arc = &mut groups[k].arcs[a];
                let slot = if v > 0. { &mut arc.0 } else { &mut arc.1 };
                valid(*slot == usize::MAX)?;
                *slot = i;
            }
            let g = &mut groups[owner?];
            match lp.lc[i] {
                1. if g.start == usize::MAX => g.start = i,
                -1. if g.end == usize::MAX => g.end = i,
                0. => (),
                _ => return None,
            }
        }
        for g in &groups {
            valid(
                g.start != usize::MAX
                    && g.end != usize::MAX
                    && g.arcs
                        .iter()
                        .all(|&(i, j)| i != usize::MAX && j != usize::MAX && i != j),
            )?;
        }
        Some(Self {
            groups,
            size: size as i64,
            fees: links.iter().map(|&j| lp.c[j] as i64).collect(),
        })
    }
    // Deleting one vertex at a time splits the edge partition at
    // articulations. Any partition is valid because each path is
    // independently projected in full onto every block.
    fn blocks(&self) -> Vec<Vec<usize>> {
        let ends = |j: usize| {
            let (a, b) = self.groups[0].arcs[2 * j];
            [a, b]
        };
        let mut blocks = vec![(0..self.fees.len()).collect::<Vec<_>>()];
        for skip in (0..self.fees.len()).flat_map(ends) {
            let mut after = vec![];
            for mut rest in blocks {
                while let Some(edge) = rest.pop() {
                    let mut block = vec![edge];
                    let mut i = 0;
                    while i < block.len() {
                        let pair = ends(block[i]);
                        rest.retain(|&j| {
                            if ends(j).iter().any(|&k| k != skip && pair.contains(&k)) {
                                block.push(j);
                                false
                            } else {
                                true
                            }
                        });
                        i += 1;
                    }
                    after.push(block);
                }
            }
            blocks = after;
        }
        blocks
    }
}
impl Commodity {
    fn paths(
        &self,
        node: usize,
        path: &mut Vec<usize>,
        out: &mut Vec<Vec<usize>>,
        end: Instant,
    ) -> Option<()> {
        valid(Instant::now() < end && out.len() < 2048)?;
        if node == self.end {
            out.push(path.clone());
        } else {
            for (j, &(a, b)) in self.arcs.iter().enumerate() {
                if a == node && !path.iter().any(|&k| self.arcs[k].0 == b) {
                    path.push(j);
                    self.paths(b, path, out, end)?;
                    path.pop();
                }
            }
        }
        Some(())
    }
}
fn project(net: &Network, paths: &[Vec<Vec<usize>>], block: &[usize]) -> LinearProgram {
    let mut groups = BTreeMap::new();
    for (options, g) in paths.iter().zip(&net.groups) {
        let mut key: Vec<Vec<_>> = options
            .iter()
            .map(|p| {
                p.iter()
                    .filter_map(|&j| {
                        block
                            .iter()
                            .position(|&k| j / 2 == k)
                            .map(|i| 2 * i + j % 2)
                    })
                    .collect()
            })
            .collect();
        key.sort();
        key.dedup();
        if !key[0].is_empty() {
            *groups.entry(key).or_insert(0) += g.weight;
        }
    }
    let n = block.len();
    let mut c = vec![];
    let mut hi = vec![];
    let mut a = vec![];
    let mut lc = vec![f64::NEG_INFINITY; 2 * n];
    let mut uc = vec![0.; 2 * n];
    let total: i64 = net.groups.iter().map(|g| g.weight).sum();
    for (i, &j) in block.iter().enumerate() {
        for t in 0..2 {
            a.push((2 * i + t, i, -(net.size as f64)));
        }
        c.push(net.fees[j] as f64);
        // A simple path uses each directed arc at most once.
        hi.push(((total + net.size - 1) / net.size) as f64);
    }
    for (options, d) in groups {
        let i = lc.len();
        lc.push(d as f64);
        uc.push(d as f64);
        for p in options {
            let j = c.len();
            a.push((i, j, 1.));
            for &k in &p {
                a.push((k, j, 1.));
            }
            c.push(p.len() as f64);
            hi.push(d as f64);
        }
        // A costly artificial path keeps every child LP feasible.
        // Only dual prices are used, so the extra option is harmless.
        a.push((i, c.len(), 1.));
        c.push(1e6);
        hi.push(d as f64);
    }
    let cols = c.len();
    LinearProgram::from_triplets(
        cols,
        lc.len(),
        0.,
        c,
        vec![0.; cols],
        hi,
        lc,
        uc,
        vec![false; cols],
        vec![],
        a,
    )
}

struct Node {
    lo: Vec<f64>,
    hi: Vec<f64>,
    price: f64,
}
fn price(
    lp: &LinearProgram,
    n: usize,
    end: Instant,
    budget: &mut u64,
    iters: &mut u64,
) -> Option<f64> {
    let mut open = vec![Node {
        lo: lp.lx.clone(),
        hi: lp.ux.clone(),
        price: 0.,
    }];
    let mut terminal = f64::INFINITY;
    while !open.is_empty() {
        valid(Instant::now() < end && *budget > 0 && open.len() < 2048)?;
        let i = (0..open.len()).min_by(|&i, &j| open[i].price.total_cmp(&open[j].price))?;
        let mut node = open.swap_remove(i);
        if node.price >= terminal {
            break;
        }
        *budget -= 1;
        let s = solve_dual_simplex(
            lp,
            Some(&node.lo),
            Some(&node.hi),
            None,
            2000,
            false,
            Some(end),
        )?
        .sol;
        *iters += s.iterations as u64;
        valid(s.x.len() == lp.num_vars && s.y.len() == lp.num_cons)?;
        // Every original path has integral load and integral cost.
        let lb = node
            .price
            .max(lp.safe_dual_bound_raw(&s.y, &node.lo, &node.hi).ceil());
        if lb >= terminal {
            continue;
        }
        let split = (0..n)
            .filter(|&j| {
                s.x[j] > node.lo[j] && s.x[j] < node.hi[j] && (s.x[j] - s.x[j].round()).abs() > 1e-7
            })
            .max_by(|&i, &j| {
                (s.x[i] - s.x[i].round())
                    .abs()
                    .total_cmp(&(s.x[j] - s.x[j].round()).abs())
            });
        if let Some(j) = split {
            let k = s.x[j].floor();
            let mut hi = node.hi.clone();
            hi[j] = k;
            open.push(Node {
                lo: node.lo.clone(),
                hi,
                price: lb,
            });
            node.lo[j] = k + 1.;
            node.price = lb;
            open.push(node);
        } else {
            terminal = lb;
        }
    }
    terminal.is_finite().then_some(terminal)
}

pub(in crate::search::mip) fn bound(
    lp: &LinearProgram,
    end: Instant,
    budget: &mut u64,
    iters: &mut u64,
) -> Option<f64> {
    let net = Network::read(lp)?;
    let blocks = net.blocks();
    valid(blocks.iter().all(|b| b.len() <= 10))?;
    let mut paths = vec![];
    let mut count = 0;
    for g in &net.groups {
        let mut p = vec![];
        g.paths(g.start, &mut vec![], &mut p, end)?;
        count += p.len();
        valid(!p.is_empty() && count <= 10000)?;
        paths.push(p)
    }
    let mut lb = 0.;
    for b in blocks {
        let reduced = project(&net, &paths, &b);
        lb += price(&reduced, b.len(), end, budget, iters)?;
    }
    Some(lb)
}

#[test]
fn shared_capacity_prices_cover_both_legs_and_reject_incomplete_balance() {
    // With two serial links a load of 3 needs two modules of size 2
    // on each link. Reverse flows cost the same and cannot reduce load.
    let input = "Min 3 a + 3 b + 3 c + 3 d + 7 y + 11 z
Subject To
 a1: 3 a - 2 y <= 0
 a2: 3 b - 2 y <= 0
 b1: 3 c - 2 z <= 0
 b2: 3 d - 2 z <= 0
 s: a - b = 1
 r: b - a + c - d = 0
 t: d - c = -1
Binary a b c d
General y z
End";
    let lp = crate::lp_fmt::parse(input).unwrap().lp;
    let end = Instant::now() + std::time::Duration::from_secs(2);
    let mut budget = 100;
    let mut iters = 0;
    assert_eq!(bound(&lp, end, &mut budget, &mut iters), Some(42.));
    assert!(budget < 100 && iters > 0);
    assert_eq!(bound(&lp, end, &mut 0, &mut iters), None);
    for bad in [
        input.replace("d - c = -1", "d = -1"),
        input.replace("3 b - 2 y", "2 b - 2 y"),
        input.replace("r: b - a", "r: b + a"),
    ] {
        let lp = crate::lp_fmt::parse(&bad).unwrap().lp;
        assert!(Network::read(&lp).is_none());
    }
}
