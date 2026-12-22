//! Fixed-charge networks with hop-limited unit flows. Branch on paid
//! edges, then check distances and mandatory loads on bridges. A failed
//! route on a cyclic graph is never by itself evidence of infeasibility.
use super::super::{MipResult, Status};
use super::{Instant, LinearProgram, incident, positive, row, unique_columns, valid};

const N: usize = 12;
#[derive(Clone, Copy, Default)]
struct Arc {
    col: usize,
    load: [i32; 2],
}
struct Demand {
    start: usize,
    goal: usize,
    arcs: [[Arc; N]; N],
}
struct Edge {
    fee: i32,
    activate: Vec<(usize, f64)>,
    cap: [i32; 2],
    ends: [usize; 2],
}
struct Network<'a> {
    lp: &'a LinearProgram,
    obj: usize,
    edges: Vec<Edge>,
    demands: Vec<Demand>,
    template: Vec<f64>,
    n: usize,
    link: [[usize; N]; N],
}

// Infer a bundle of equal switches, their common price and two
// capacity columns. These equalities imply that a closed edge carries
// zero traffic, independent of any unused constraints.
struct Links {
    edges: Vec<Edge>,
    label: Vec<Option<usize>>,
    usage: Vec<Arc>,
}
fn links(lp: &LinearProgram, obj: usize, template: &mut [f64]) -> Option<Links> {
    let mut fees = None;
    let mut equal = vec![vec![]; lp.num_vars];
    let mut definitions = vec![None; lp.num_vars];
    for i in 0..lp.num_cons {
        if lp.lc[i] != lp.uc[i] {
            continue;
        }
        let terms: Vec<_> = row(lp, i).collect();
        if let &[(j, 1.)] = terms.as_slice() {
            template[j] = lp.lc[i];
        }
        if lp.lc[i] != 0. {
            continue;
        }
        if terms.contains(&(obj, 1.)) && terms.iter().all(|&(j, a)| j == obj || a == -1.) {
            valid(fees.replace(terms).is_none())?;
        } else if let &[(j, a), (k, b)] = terms.as_slice()
            && a == -b
            && a.abs() == 1.
            && lp.ux[j] == 1.
            && lp.ux[k] == 1.
        {
            equal[j].push(k);
            equal[k].push(j);
        } else if let Some(&(j, _)) = terms.iter().find(|&&(j, a)| a == 1. && lp.ux[j] > 1.) {
            definitions[j] = Some(i)
        }
    }
    let mut edges = vec![];
    let mut label = vec![None; lp.num_vars];
    let mut usage = vec![Arc::default(); lp.num_vars];
    let mut switch = vec![None; lp.num_vars];
    for (fee, _) in fees? {
        if fee == obj {
            continue;
        }
        let mut iter = row(lp, definitions[fee]?).filter(|&(j, _)| j != fee);
        let (first, c) = iter.next()?;
        valid(iter.next().is_none())?;
        let mut bits = vec![first];
        let mut p = 0;
        while p < bits.len() {
            let j = bits[p];
            p += 1;
            valid(lp.ux[j] == 1. && switch[j].replace(edges.len()).is_none())?;
            for &k in &equal[j] {
                if !bits.contains(&k) {
                    bits.push(k)
                }
            }
        }
        let mut activate: Vec<_> = bits.iter().map(|&j| (j, 1.)).collect();
        let fee_value = positive(-c)?;
        activate.push((fee, fee_value as f64));
        edges.push(Edge {
            fee: fee_value,
            activate,
            cap: [0; 2],
            ends: [N; 2],
        });
    }
    valid((3..=63).contains(&edges.len()))?;
    for (j, &eq) in definitions.iter().enumerate() {
        let Some(i) = eq else { continue };
        let Some((bit, _)) = row(lp, i).find(|&(k, _)| switch[k].is_some()) else {
            continue;
        };
        let e = switch[bit]?;
        let mut capacity = 0.;
        for (k, a) in row(lp, i).filter(|&(k, _)| k != j) {
            valid(switch[k] == Some(e) && a.fract() == 0. && a.abs() <= 10000.)?;
            capacity -= a;
        }
        if edges[e].activate.iter().any(|&(k, _)| k == j) {
            continue;
        }
        let t = edges[e].cap.iter().position(|&v| v == 0)?;
        edges[e].cap[t] = positive(capacity)?;
        edges[e].activate.push((j, capacity));
        let r = incident(lp, j).find(|&r| {
            lp.lc[r] == 0. && lp.uc[r] == f64::INFINITY && row(lp, r).any(|term| term == (j, 1.))
        })?;
        for (k, a) in row(lp, r).filter(|&(k, _)| k != j) {
            valid(label[k].is_none_or(|old| old == e) && lp.ux[k] == 1.)?;
            label[k] = Some(e);
            usage[k].col = k;
            usage[k].load[t] = positive(-a)?;
        }
    }
    valid(edges.iter().all(|e| !e.cap.contains(&0)))?;
    Some(Links {
        edges,
        label,
        usage,
    })
}

impl<'a> Network<'a> {
    fn read(lp: &'a LinearProgram) -> Option<Self> {
        valid(
            lp.c0 == 0.
                && lp.num_vars <= 30000
                && lp.num_cons <= 30000
                && lp.row_val.len() <= 300000
                && lp.c.iter().filter(|&&v| v != 0.).count() == 1
                && lp.lx.iter().all(|&v| v == 0.)
                && lp.is_int.iter().all(|&b| b)
                && unique_columns(lp),
        )?;
        let obj = lp.c.iter().position(|&v| v == 1.)?;
        let mut template = vec![0.; lp.num_vars];
        let Links {
            mut edges,
            label,
            usage,
        } = links(lp, obj, &mut template)?;
        let mut vertices = vec![];
        let mut demands = vec![];
        let mut used = vec![false; lp.num_vars];
        // Within each commodity, incident edge sets identify vertices.
        // Normalize the second unit row to have RHS -1.
        for h in 0..lp.num_cons {
            if lp.uc[h] != 4. || lp.lc[h] != f64::NEG_INFINITY {
                continue;
            }
            let mut balances = vec![];

            for (j, v) in row(lp, h) {
                valid(v == 1. && label[j].is_some() && !std::mem::replace(&mut used[j], true))?;
                for i in incident(lp, j).filter(|&i| lp.lc[i] == lp.uc[i]) {
                    if lp.row_ptr[i + 1] - lp.row_ptr[i] == 1 && lp.lc[i] == 0. {
                        continue;
                    } else if !balances.contains(&i) {
                        balances.push(i);
                    }
                }
            }
            valid((3..=N).contains(&balances.len()))?;
            balances.sort_by(|&i, &j| lp.lc[j].total_cmp(&lp.lc[i]));
            let mut nodes = vec![];
            let mut ends = std::collections::BTreeMap::new();
            for (p, &i) in balances.iter().enumerate() {
                valid(lp.lc[i] == if p < 2 { 1. } else { 0. })?;
                let mask = row(lp, i).try_fold(0u64, |m, (j, _)| Some(m | 1 << label[j]?))?;
                let u = vertices.iter().position(|&v| v == mask).unwrap_or_else(|| {
                    vertices.push(mask);
                    vertices.len() - 1
                });
                valid(u < N && !nodes.contains(&u))?;
                nodes.push(u);
                // A zero balance may be written with either sign. Its arc
                // to the first terminal must cancel in the sum of rows.
                let flip = if p < 2 {
                    p == 1
                } else {
                    let (_, a) =
                        row(lp, i).find(|&(j, _)| incident(lp, j).any(|r| r == balances[0]))?;
                    a > 0.
                };
                for (j, a) in row(lp, i) {
                    valid(a.abs() == 1. && incident(lp, j).any(|k| k == h))?;
                    let pair = ends.entry(j).or_insert([None; 2]);
                    let side = usize::from((a < 0.) ^ flip);
                    valid(pair[side].replace(u).is_none())?;
                }
            }
            let mut arcs = [[Arc::default(); N]; N];
            for (j, [a, b]) in ends {
                let (u, v) = (a?, b?);
                valid(u != v && arcs[u][v].load == [0, 0])?;
                let pair = [u.min(v), u.max(v)];
                let link = &mut edges[label[j]?];
                valid(link.ends == [N; 2] || link.ends == pair)?;
                link.ends = pair;
                arcs[u][v] = usage[j];
            }
            // Pinned columns and extra rows can only shrink this relaxation.

            demands.push(Demand {
                start: nodes[0],
                goal: nodes[1],
                arcs,
            });
        }
        let n = vertices.len();
        valid(n >= 3 && demands.len() == n * (n - 1) / 2 && edges.len() == demands.len())?;
        let mut pairs = [[false; N]; N];
        for d in &demands {
            valid(!pairs[d.start][d.goal])?;
            pairs[d.start][d.goal] = true;
            pairs[d.goal][d.start] = true;
        }
        let mut link = [[usize::MAX; N]; N];
        edges.sort_by_key(|e| e.fee);
        for (k, e) in edges.iter().enumerate() {
            let [u, v] = e.ends;
            valid(v < n && link[u][v] == usize::MAX)?;
            link[u][v] = k;
            link[v][u] = k;
        }
        Some(Self {
            lp,
            obj,
            edges,
            demands,
            template,
            n,
            link,
        })
    }
}

type Adj = [u16; N];
fn expand(mut bits: u16, adj: &Adj) -> u16 {
    let mut reach = bits;
    while bits != 0 {
        reach |= adj[bits.trailing_zeros() as usize];
        bits &= bits - 1;
    }
    reach
}

impl Network<'_> {
    // Every pair must communicate in four hops. Their closed
    // two-hop neighborhoods must therefore intersect.
    fn possible(&self, adj: &Adj) -> bool {
        let all = (1 << self.n) - 1;
        let mut near = [0; N];
        for i in 0..self.n {
            near[i] = expand(adj[i], adj);
            if near[i] != all && near[..i].iter().any(|&v| v & near[i] == 0) {
                return false;
            }
        }
        for u in 0..self.n {
            for v in u + 1..self.n {
                if adj[u] >> v & 1 == 0 {
                    continue;
                }
                let mut cut = *adj;
                cut[u] ^= 1 << v;
                cut[v] ^= 1 << u;
                let mut s = 1 << u;
                loop {
                    let next = expand(s, &cut);
                    if s == next {
                        break;
                    }
                    s = next;
                }
                if s >> v & 1 != 0 {
                    continue;
                }
                // Every separated unit flow must use this bridge in
                // its prescribed direction, even if other cycles exist.
                let mut free = self.edges[self.link[u][v]].cap;
                for d in &self.demands {
                    let arc = match (s >> d.start & 1, s >> d.goal & 1) {
                        (1, 0) => d.arcs[u][v],
                        (0, 1) => d.arcs[v][u],
                        _ => continue,
                    };
                    if arc.load == [0, 0] {
                        return false;
                    }
                    for (f, w) in free.iter_mut().zip(arc.load) {
                        *f -= w;
                        if *f < 0 {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    fn route(&self, adj: &Adj, cost: i32) -> Option<Vec<f64>> {
        let mut x = self.template.clone();
        x[self.obj] = cost as f64;
        for e in &self.edges {
            let [u, v] = e.ends;
            if adj[u] >> v & 1 != 0 {
                for &(j, value) in &e.activate {
                    x[j] = value
                }
            }
        }
        for d in &self.demands {
            let mut queue = vec![d.start];
            let mut prev = [N; N];
            prev[d.start] = d.start;
            let mut p = 0;
            while prev[d.goal] == N {
                let u = *queue.get(p)?;
                p += 1;
                for (v, k) in prev.iter_mut().enumerate().take(self.n) {
                    if *k == N && adj[u] >> v & 1 != 0 && d.arcs[u][v].load != [0, 0] {
                        *k = u;
                        queue.push(v);
                    }
                }
            }
            let mut v = d.goal;
            while v != d.start {
                let u = prev[v];
                x[d.arcs[u][v].col] = 1.;
                v = u;
            }
        }
        Some(x)
    }
}

#[derive(Clone, Copy)]
struct Components {
    part: [u16; N],
    left: usize,
}
impl Components {
    fn join(&mut self, [u, v]: [usize; 2]) -> bool {
        let joined = self.part[u] | self.part[v];
        if joined == self.part[u] {
            return false;
        }
        self.left -= 1;
        let mut bits = joined;
        while bits != 0 {
            self.part[bits.trailing_zeros() as usize] = joined;
            bits &= bits - 1;
        }
        true
    }
}

struct Search<'a> {
    graph: Network<'a>,
    end: Instant,
    budget: u64,
    result: MipResult,
    ceiling: i32,
    minimum: i32,
    calls: u64,
}

impl Search<'_> {
    // Kruskal on the contracted graph gives a lower bound even for
    // designs containing cycles. Include optional edges after connection.
    fn visit(&mut self, k: usize, groups: Components, cost: i32, adj: Adj) -> bool {
        if cost > self.ceiling {
            return true;
        }
        self.calls += 1;
        if self.calls % 512 == 1 && Instant::now() >= self.end {
            return false;
        }
        if groups.left == 0 {
            if self.result.nodes >= self.budget {
                return false;
            }
            self.result.nodes += 1;
            if self.graph.possible(&adj) {
                self.minimum = self.minimum.min(cost);
                if let Some(x) = self.graph.route(&adj, cost) {
                    self.result.offer(self.graph.lp, x);
                    if self.result.status == Status::Feasible {
                        self.ceiling = self.result.primal_obj as i32 - 1;
                    }
                }
            }
        } else {
            let mut relaxed = groups;
            let mut bound = cost;
            for edge in &self.graph.edges[k..] {
                if relaxed.join(edge.ends) {
                    bound += edge.fee;
                    if bound > self.ceiling {
                        return true;
                    }
                    if relaxed.left == 0 {
                        break;
                    }
                }
            }
            if relaxed.left != 0 {
                return true;
            }
        }
        for j in k..self.graph.edges.len() {
            let e = &self.graph.edges[j];
            let next = cost + e.fee;
            if next > self.ceiling {
                break;
            }
            let [u, v] = e.ends;
            let mut child = groups;
            child.join(e.ends);
            let mut arcs = adj;
            arcs[u] |= 1 << v;
            arcs[v] |= 1 << u;
            if !self.visit(j + 1, child, next, arcs) {
                return false;
            }
        }
        true
    }
}

pub(in crate::search::mip) fn solve(
    lp: &LinearProgram,
    deadline: Option<Instant>,
    budget: u64,
) -> Option<MipResult> {
    let graph = Network::read(lp)?;
    let groups = Components {
        part: std::array::from_fn(|k| 1 << k),
        left: graph.n - 1,
    };
    let mut forest = groups;
    let mst: i32 = graph
        .edges
        .iter()
        .filter(|e| forest.join(e.ends))
        .map(|e| e.fee)
        .sum();
    let mut s = Search {
        graph,
        end: deadline.unwrap_or_else(|| Instant::now() + std::time::Duration::from_secs(5)),
        budget,
        result: MipResult::unknown(lp.num_vars),
        ceiling: mst + mst / 6,
        minimum: i32::MAX,
        calls: 0,
    };
    let mut lower = mst;
    let done = s.visit(0, groups, 0, [0; N]);
    if done {
        lower = s.minimum.min(s.ceiling + 1)
    }
    s.result.retain_bound(lower as f64);
    if s.result.status == Status::Feasible && lower as f64 == s.result.primal_obj {
        s.result.status = Status::Optimal
    }
    Some(s.result)
}

#[test]
fn three_demand_network_needs_a_connected_tree_and_sufficient_capacity() {
    // Direct AB, AC, BC flows and the two-arc detour for each demand.
    let text = "Min z
Subject To
 z - f - g - h = 0
 f - 3 p = 0
 g - 4 q = 0
 h - 6 r = 0
 u - 2 p = 0
 v - 2 p = 0
 w - 2 q = 0
 x - 2 q = 0
 y - 2 r = 0
 t - 2 r = 0
 u - a - e - k >= 0
 v - a - e - k >= 0
 w - b - d - l >= 0
 x - b - d - l >= 0
 y - c - i - j >= 0
 t - c - i - j >= 0
 a + b = 1
 a + c = 1
 b - c = 0
 a + b + c <= 4
 d + e = 1
 d + i = 1
 e - i = 0
 d + e + i <= 4
 j + k = 1
 j + l = 1
 k - l = 0
 j + k + l <= 4
Binary a b c d e i j k l p q r
General z f g h u v w x y t
End";
    let lp = crate::lp_fmt::parse(text).unwrap().lp;
    let r = solve(&lp, None, 20).unwrap();
    assert_eq!(r.status, Status::Optimal);
    assert_eq!((r.primal_obj, r.dual_bound), (7., 7.));
    assert!(solve(&lp, None, 0).unwrap().status == Status::Unknown);
    let tight = crate::lp_fmt::parse(&text.replace(" - 2 ", " - 1 "))
        .unwrap()
        .lp;
    let r = solve(&tight, None, 20).unwrap();
    assert!(r.dual_bound > 7. && r.dual_bound <= 13. && r.status == Status::Unknown);
    let broken = crate::lp_fmt::parse(&text.replace("k - l = 0", "k + l = 0"))
        .unwrap()
        .lp;
    assert!(solve(&broken, None, 100).is_none());
}
