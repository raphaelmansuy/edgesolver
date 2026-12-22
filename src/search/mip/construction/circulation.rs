//! Complementary on/off columns in a homogeneous balance network.
//! Start in the convex hull of both directions. Close each forbidden gap
//! by sending the displacement back on a residual path. Every prefix
//! remains balanced, and previously closed gaps cannot reopen.
use super::{Instant, LinearProgram, Proposal, incident, row, unique_columns, valid};

struct Arc {
    ends: [usize; 2],
    gate: usize,
    vars: [usize; 2],
    minimum: [f64; 2],
    // Remaining interval is [-room[0], room[1]]. Locking a direction
    // makes the opposite endpoint negative.
    room: [f64; 2],
    flow: f64,
}

type Link = (usize, usize, usize);
struct Network {
    arcs: Vec<Arc>,
    graph: Vec<Vec<Link>>,
}

impl Network {
    fn read(lp: &LinearProgram) -> Option<Self> {
        valid(
            lp.c0 == 0.
                && lp.lx.iter().all(|&v| v == 0.)
                && lp.c.iter().all(|&v| v >= 0.)
                && lp.is_int.iter().filter(|&&b| b).count() * 4 < lp.num_cons
                && unique_columns(lp),
        )?;
        let mut arcs = vec![];
        let mut graph = vec![vec![]; lp.num_cons];
        let mut used = vec![false; lp.num_vars];
        let mut relation = vec![];
        for gate in (0..lp.num_vars).filter(|&j| lp.is_int[j]) {
            valid(lp.ux[gate] == 1. && lp.c[gate] == 0.)?;
            let mut vars = vec![];
            for i in incident(lp, gate) {
                valid(lp.row_ptr[i + 1] - lp.row_ptr[i] == 2)?;
                let j = row(lp, i).find(|&(k, _)| k != gate)?.0;
                if !vars.contains(&j) {
                    vars.push(j)
                }
                valid(vars.len() <= 2)?;
            }
            let mut edge = Arc {
                ends: [0; 2],
                gate,
                vars: [0; 2],
                minimum: [0.; 2],
                room: [0.; 2],
                flow: 0.,
            };
            let mut balance = None;
            for j in vars {
                valid(!lp.is_int[j] && lp.c[j] == 0. && !std::mem::replace(&mut used[j], true))?;
                let mut lo = [0.0f64; 2];
                let mut hi = [lp.ux[j]; 2];
                let mut rows = vec![];
                for i in incident(lp, j) {
                    let a = row(lp, i).find(|&(v, _)| v == j)?.1;
                    if let Some((_, b)) = row(lp, i).find(|&(v, _)| v == gate) {
                        for s in 0..2 {
                            let x = (lp.lc[i] - s as f64 * b) / a;
                            let y = (lp.uc[i] - s as f64 * b) / a;
                            lo[s] = lo[s].max(x.min(y));
                            hi[s] = hi[s].min(x.max(y));
                        }
                    } else {
                        valid(lp.lc[i] == 0. && lp.uc[i] == 0. && a.abs() == 1.)?;
                        rows.push((i, a));
                    }
                }
                let s = usize::from(hi[1] > 0.);
                valid(
                    hi[1 - s] == 0.
                        && lo[1 - s] == 0.
                        && lo[s] > 0.
                        && lo[s] <= hi[s]
                        && edge.minimum[s] == 0.,
                )?;
                edge.vars[s] = j;
                edge.minimum[s] = lo[s];
                edge.room[s] = hi[s];
                rows.sort_by_key(|v| v.0);
                let [(i, a), (k, b)] = rows[..] else {
                    return None;
                };
                let sign = if s == 0 { -1. } else { 1. };
                let pair = [(i, sign * a), (k, sign * b)];
                valid(balance.replace(pair).is_none_or(|old| old == pair))?;
            }
            valid(edge.minimum.iter().all(|&v| v > 0.))?;
            let [(u, a), (v, b)] = balance?;
            edge.ends = [u, v];
            relation.push([a, b]);
            graph[u].push((v, arcs.len(), 0));
            graph[v].push((u, arcs.len(), 1));
            arcs.push(edge);
        }
        valid(!arcs.is_empty())?;
        // Orient the equations. Multiplying a zero balance by -1 leaves
        // it unchanged and can turn two equal signs into opposite ones.
        let mut signs = vec![0.; graph.len()];
        for root in 0..graph.len() {
            if graph[root].is_empty() || signs[root] != 0. {
                continue;
            }
            signs[root] = 1.;
            let mut stack = vec![root];
            while let Some(u) = stack.pop() {
                for &(v, e, _) in &graph[u] {
                    let [a, b] = relation[e];
                    let s = -signs[u] * a * b;
                    if signs[v] == 0. {
                        signs[v] = s;
                        stack.push(v)
                    }
                    valid(signs[v] == s)?;
                }
            }
        }
        for (e, edge) in arcs.iter_mut().enumerate() {
            if signs[edge.ends[0]] * relation[e][0] < 0. {
                edge.ends.swap(0, 1)
            }
        }
        for (u, links) in graph.iter_mut().enumerate() {
            for (_, e, d) in links {
                *d = usize::from(arcs[*e].ends[0] == u)
            }
        }
        Some(Self { arcs, graph })
    }

    // Increase flow on arc k in direction d. Even a partial augmentation
    // is a circulation and may be undone if the other direction is tried.
    fn send(
        &mut self,
        k: usize,
        d: usize,
        prev: &mut [Option<Link>],
        queue: &mut Vec<usize>,
        end: Instant,
    ) -> Option<bool> {
        let start = self.arcs[k].ends[d];
        let goal = self.arcs[k].ends[1 - d];
        let sign = |s| if s == 1 { 1. } else { -1. };
        let residual = |a: &Arc, s| a.room[s] - sign(s) * a.flow;
        loop {
            valid(Instant::now() < end)?;
            let mut delta = self.arcs[k].minimum[d] - sign(d) * self.arcs[k].flow;
            if delta <= 1e-10 {
                return Some(true);
            }
            prev.fill(None);
            queue.clear();
            queue.push(start);
            let mut p = 0;
            while p < queue.len() && prev[goal].is_none() {
                let u = queue[p];
                p += 1;
                for &(v, e, s) in &self.graph[u] {
                    if v != start
                        && e != k
                        && prev[v].is_none()
                        && residual(&self.arcs[e], s) > 1e-10
                    {
                        queue.push(v);
                        prev[v] = Some((u, e, s));
                        if v == goal {
                            break;
                        }
                    }
                }
            }
            if prev[goal].is_none() {
                return Some(false);
            }
            let mut v = goal;
            while v != start {
                let (u, e, s) = prev[v]?;
                delta = delta.min(residual(&self.arcs[e], s));
                v = u;
            }
            v = goal;
            while v != start {
                let (u, e, s) = prev[v]?;
                self.arcs[e].flow += sign(s) * delta;
                v = u;
            }
            self.arcs[k].flow += sign(d) * delta;
        }
    }
    fn close(&mut self, end: Instant) -> Option<()> {
        let mut prev = vec![None; self.graph.len()];
        let mut queue = vec![];
        for k in 0..self.arcs.len() {
            let a = &self.arcs[k];
            let mut d = usize::from(2. * a.flow >= a.minimum[1] - a.minimum[0]);
            if !self.send(k, d, &mut prev, &mut queue, end)? {
                d = 1 - d;
                valid(self.send(k, d, &mut prev, &mut queue, end)?)?;
            }
            self.arcs[k].room[1 - d] = -self.arcs[k].minimum[d];
        }
        Some(())
    }
}

pub(super) fn build(lp: &LinearProgram, end: Instant) -> Option<Proposal> {
    let mut net = Network::read(lp)?;
    net.close(end)?;
    let mut x = vec![0.; lp.num_vars];
    for a in net.arcs {
        let d = usize::from(a.flow > 0.);
        x[a.vars[d]] = a.flow.abs();
        x[a.gate] = d as f64;
    }
    valid(super::super::eval_primal(lp, &x).0 <= 1e-7)?;
    Some(Proposal {
        point: Some(x),
        bound: 0.,
        iters: 0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    fn reroute_a_cycle_without_breaking_locked_directions() {
        let mut n = Network {
            arcs: vec![],
            graph: vec![vec![]; 3],
        };
        for (i, (a, b)) in [(0, 1), (1, 2), (2, 0)].into_iter().enumerate() {
            n.arcs.push(Arc {
                ends: [a, b],
                gate: 0,
                vars: [0, 0],
                minimum: [1., 2.],
                room: [3., 3.],
                flow: 0.,
            });
            n.graph[a].push((b, i, 1));
            n.graph[b].push((a, i, 0));
        }
        n.arcs[2].minimum[0] = 2.5;
        n.close(Instant::now() + Duration::from_secs(1)).unwrap();
        assert!(n.arcs.iter().all(|a| a.flow == -2.5));
        for a in &mut n.arcs {
            a.flow = 0.;
            a.room = [3., 3.]
        }
        n.graph[0].retain(|v| v.1 != 2);
        n.graph[2].retain(|v| v.1 != 2);
        n.arcs.pop();
        assert!(n.close(Instant::now() + Duration::from_secs(1)).is_none());
    }
}
