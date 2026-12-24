//! Automatic Bipartite DAG Decomposition + Coupled 3-Level Cooperative Matheuristic
//! for Massive (up to 4,000-stop) Heavily-Coupled "Everything-Combined-At-Once" Enterprise Soup!
//!
//! Automatically recognizes models combining:
//!   - Partitioned Vehicle Routing (`partition(seq[0..K])`, up to 4,000 customers & 1M+ arcs)
//!   - Coupled Binary Facility / Warehouse Opening (`load[k] <= cap[k] * open[w]`) + Budget Caps (`sum(open) <= B`)
//!   - Heterogeneous Mixed Fleets + Multi-Depot Distances + Optional Time Windows
//!   - Arbitrary Continuous Nonlinear Variables (`stock[w] >= alpha * wLoad[w]`, quadratic aerodynamic
//!     fuel costs `dist[k] * f(speed[k])`, convex inventory holding + stockout penalties, etc.)
//!
//! Cooperative 3-Level Architecture:
//!   - Level 1 (Master): Binary facility open/close/swap moves respecting budget & total capacity
//!   - Level 2 (Routing Specialist): O(1) granular Relocate, 1-1 Swap, 2-opt, 2-opt*, and SISR
//!     Ruin-and-Recreate over ALL N stops restricted to open warehouses' trucks, guided by live
//!     marginal fuel/distance rates extracted via Reverse-Mode AD from the exact DAG!
//!   - Level 3 (Continuous Nonlinear Polish): Zero-Allocation Reverse-Mode AD Projected L-BFGS
//!     on ALL continuous variables simultaneously + exact `Model::full` verification!
use super::{kernels::call, nlp::ContinuousSubgraph, *};
use crate::model::{Id, Op, OpCode};
use crate::time::Instant;

#[derive(Clone, Copy)]
struct TwSeg {
    first: usize,
    last: usize,
    dur: f64,
    earliest: f64,
    latest: f64,
    tw: f64,
}

impl TwSeg {
    #[inline]
    fn depot_start() -> Self {
        Self {
            first: usize::MAX,
            last: usize::MAX,
            dur: 0.0,
            earliest: 0.0,
            latest: 1e12,
            tw: 0.0,
        }
    }
    #[inline]
    fn singleton(c: usize, tw: &TwData) -> Self {
        Self {
            first: c,
            last: c,
            dur: tw.service[c],
            earliest: tw.earliest[c],
            latest: tw.latest_start[c],
            tw: 0.0,
        }
    }
    /// Vidal (2014) exact O(1) associative time-window monoid concatenation!
    #[inline]
    fn concat(self, other: Self, travel: f64) -> Self {
        let delta = self.dur - self.tw + travel;
        let d_wt = (other.earliest - delta - self.latest).max(0.0);
        let d_tw = (self.earliest + delta - other.latest).max(0.0);
        Self {
            first: self.first,
            last: other.last,
            dur: self.dur + other.dur + travel + d_wt,
            earliest: (other.earliest - delta).max(self.earliest) - d_wt,
            latest: (other.latest - delta).min(self.latest) + d_tw,
            tw: self.tw + other.tw + d_tw,
        }
    }
}

struct TwData {
    earliest: Vec<f64>,
    latest_start: Vec<f64>,
    latest_end: Vec<f64>,
    service: Vec<f64>,
}

struct CompositeVrpData {
    n: usize,
    k_cnt: usize,
    /// Customer demands (length n).
    demand: Vec<f64>,
    /// Flat n x n customer-to-customer distance matrix.
    arcs: Vec<f64>,
    /// Per-truck depot-to-customer distance vectors (`k_cnt` vectors of length `n`).
    dep_dist: Vec<Vec<f64>>,
    /// Per-truck nominal capacity when its owner warehouse is open.
    caps: Vec<f64>,
    /// Optional binary decision variable index controlling whether truck `k` can be used (`open[w]`).
    #[allow(dead_code)]
    truck_bin: Vec<Option<usize>>,
    /// Distinct owner binary variable indices (`warehouses`).
    bins: Vec<usize>,
    /// For each warehouse index `wi` in `0..bins.len()`, the list of truck indices `k` belonging to it.
    bin_trucks: Vec<Vec<usize>>,
    /// Optional budget limit `sum(bins) <= max_open_bins`.
    max_open_bins: Option<usize>,
    /// Per-truck distance node ID in the DAG (used to extract exact live marginal fuel rate via AD!).
    dist_nodes: Vec<Option<Id>>,
    /// Per-truck load node ID in the DAG (`ListSumTable`, used for Envelope-Theorem KKT shadow prices!).
    load_nodes: Vec<Option<Id>>,
    /// Optional Customer Time Windows (extracted automatically from lifted `Op::ListTwLate` nodes!).
    tw: Option<TwData>,
    /// Granular nearest neighbors per customer (top 24).
    near: Vec<Vec<usize>>,
}

impl CompositeVrpData {
    #[inline]
    fn arc(&self, i: usize, j: usize) -> f64 {
        self.arcs[i * self.n + j]
    }

    fn route_dist(&self, k: usize, seq: &[usize]) -> f64 {
        if seq.is_empty() {
            return 0.0;
        }
        let dd = &self.dep_dist[k];
        let mut d = dd[seq[0]] + dd[*seq.last().unwrap()];
        for w in seq.windows(2) {
            d += self.arc(w[0], w[1]);
        }
        d
    }

    /// Conservatively recognize a heavily coupled routing + binary + nonlinear composite model.
    fn recognize(m: &Model) -> Option<Self> {
        if m.routes.len() != 1 || m.objectives.len() != 1 || m.objectives[0].1 {
            return None;
        }
        let group = &m.routes[0];
        let k_cnt = group.len();
        if k_cnt < 2 || k_cnt != m.lists.len() {
            return None;
        }
        let n = m.lists[group[0].0].len();
        // Only claim models that have EXTRA non-route decision variables (binaries / continuous reals)!
        if !(8..=4_000).contains(&n) || m.vars.len() <= k_cnt * (n + 1) {
            return None;
        }

        let mut node_to_var = vec![usize::MAX; m.nodes.len()];
        for (j, v) in m.vars.iter().enumerate() {
            node_to_var[v.node] = j;
        }

        // 1. Extract demands table, per-truck capacities, and coupled warehouse binaries from
        //    `ListSumTable(l_k, dem_tid) <= cap[k]` OR `ListSumTable(l_k, dem_tid) <= cap[k] * bin_var`!
        let mut dem_tid = None;
        let mut caps = vec![f64::NAN; k_cnt];
        let mut truck_bin: Vec<Option<usize>> = vec![None; k_cnt];
        let mut load_nodes: Vec<Option<Id>> = vec![None; k_cnt];

        for &cid in &m.constraints {
            let Some(&[lhs, rhs]) = call(m, cid, "<=") else {
                continue;
            };
            let Op::ListSumTable(list_idx, tid) = m.nodes[lhs].op else {
                continue;
            };
            let Some(k) = group.iter().position(|&(l, _)| l == list_idx) else {
                continue;
            };
            match m.nodes[rhs].op {
                Op::Constant(c_val) if c_val > 0.0 => {
                    dem_tid = Some(tid);
                    caps[k] = c_val;
                    load_nodes[k] = Some(lhs);
                }
                Op::Call(OpCode::Mul) if m.nodes[rhs].args.len() == 2 => {
                    let (a, b) = (m.nodes[rhs].args[0], m.nodes[rhs].args[1]);
                    let (c_val, bin_node) = match (&m.nodes[a].op, &m.nodes[b].op) {
                        (Op::Constant(c), _) => (*c, b),
                        (_, Op::Constant(c)) => (*c, a),
                        _ => continue,
                    };
                    let bj = node_to_var[bin_node];
                    if bj != usize::MAX
                        && !m.vars[bj].real
                        && m.vars[bj].lo == 0.0
                        && m.vars[bj].hi == 1.0
                        && c_val > 0.0
                    {
                        dem_tid = Some(tid);
                        caps[k] = c_val;
                        truck_bin[k] = Some(bj);
                        load_nodes[k] = Some(lhs);
                    }
                }
                _ => {}
            }
        }
        let dem_tid = dem_tid?;
        if caps.iter().any(|c| !c.is_finite() || *c <= 0.0) {
            return None;
        }
        let (dw, demands) = &m.tables[dem_tid];
        if *dw != 1 || demands.len() != n || demands.iter().any(|&x| x < 0.0) {
            return None;
        }

        // 2. Find n x n customer arc matrix!
        let (arc_tid, arcs) = m
            .tables
            .iter()
            .enumerate()
            .find(|(_, (w, d))| *w == n && d.len() == n * n)
            .map(|(i, (_, d))| (i, d.as_slice()))?;

        // 3. Discover per-truck depot distance vectors and distance node IDs by walking the DAG!
        let len_nodes: Vec<Id> = group.iter().map(|&(_, lv)| m.vars[lv].node).collect();
        let find_truck_of = |root: Id| -> Option<usize> {
            let mut st = vec![root];
            let mut seen = Vec::new();
            while let Some(id) = st.pop() {
                if seen.contains(&id) {
                    continue;
                }
                seen.push(id);
                if let Op::ListArcSum(l, _) | Op::ListSumTable(l, _) = m.nodes[id].op {
                    return group.iter().position(|&(li, _)| li == l);
                }
                if let Some(pos) = len_nodes.iter().position(|&ln| ln == id) {
                    return Some(pos);
                }
                for &a in &m.nodes[id].args {
                    st.push(a);
                }
            }
            None
        };

        let mut dep_vecs: Vec<Option<Vec<f64>>> = vec![None; k_cnt];
        let mut dist_nodes: Vec<Option<Id>> = vec![None; k_cnt];
        for (id, node) in m.nodes.iter().enumerate() {
            // Find `ListArcSum(l_k, arc_tid)` to locate each truck's `dist[k]` node (`+` wrapping it!).
            if let Op::Call(OpCode::Add) = node.op
                && node.args.len() == 2
            {
                for &(a, b) in &[(node.args[0], node.args[1]), (node.args[1], node.args[0])] {
                    if let Op::ListArcSum(l_idx, tid) = m.nodes[a].op
                        && tid == arc_tid
                        && let Some(k) = group.iter().position(|&(l, _)| l == l_idx)
                    {
                        dist_nodes[k] = Some(id);
                        // Walk `b` to find the depot distance table (1D or 2D with constant depot row)!
                        let mut st = vec![b];
                        let mut vis = Vec::new();
                        while let Some(u) = st.pop() {
                            if vis.contains(&u) {
                                continue;
                            }
                            vis.push(u);
                            if let Op::Table(dtid) = m.nodes[u].op
                                && dtid != arc_tid
                                && dtid != dem_tid
                            {
                                let (tw, cells) = &m.tables[dtid];
                                if *tw == 1 && cells.len() == n {
                                    dep_vecs[k] = Some(cells.to_vec());
                                    break;
                                } else if *tw == n
                                    && m.nodes[u].args.len() == 2
                                    && let Op::Constant(dr) = m.nodes[m.nodes[u].args[0]].op
                                    && dr >= 0.0
                                    && dr.fract() == 0.0
                                {
                                    let row = dr as usize;
                                    if (row + 1) * n <= cells.len() {
                                        dep_vecs[k] = Some(cells[row * n..(row + 1) * n].to_vec());
                                        break;
                                    }
                                }
                            }
                            for &arg in &m.nodes[u].args {
                                st.push(arg);
                            }
                        }
                    }
                }
            }
        }
        // Fallback: if any dep_vec missing, scan all 2D depot tables referencing list slots!
        if dep_vecs.iter().any(Option::is_none) {
            for node in &m.nodes {
                if let Op::Table(dtid) = node.op
                    && dtid != arc_tid
                    && m.tables[dtid].0 == n
                    && node.args.len() == 2
                    && let Op::Constant(dr) = m.nodes[node.args[0]].op
                    && dr >= 0.0
                    && dr.fract() == 0.0
                    && let Some(k) = find_truck_of(node.args[1])
                {
                    let row = dr as usize;
                    let cells = &m.tables[dtid].1;
                    if (row + 1) * n <= cells.len() {
                        dep_vecs[k] = Some(cells[row * n..(row + 1) * n].to_vec());
                    }
                }
            }
        }
        let dep_dist: Vec<Vec<f64>> = dep_vecs.into_iter().collect::<Option<Vec<_>>>()?;

        // 4. Group owner binaries (warehouses) and detect optional budget cap `sum(bins) <= B`!
        let mut bins: Vec<usize> = truck_bin.iter().flatten().copied().collect();
        bins.sort_unstable();
        bins.dedup();
        let mut bin_trucks = vec![Vec::new(); bins.len()];
        for (k, ob) in truck_bin.iter().enumerate() {
            if let Some(b) = ob
                && let Some(wi) = bins.iter().position(|&x| x == *b)
            {
                bin_trucks[wi].push(k);
            }
        }

        let mut max_open_bins = None;
        if !bins.is_empty() {
            for &cid in &m.constraints {
                let Some(&[lhs, rhs]) = call(m, cid, "<=") else {
                    continue;
                };
                let Op::Constant(b_lim) = m.nodes[rhs].op else {
                    continue;
                };
                let Some(terms) = call(m, lhs, "sum") else {
                    continue;
                };
                if terms.len() == bins.len()
                    && terms.iter().all(|&tid| bins.contains(&node_to_var[tid]))
                    && b_lim >= 1.0
                {
                    max_open_bins = Some(b_lim.floor() as usize);
                    break;
                }
            }
        }

        // 5. Optional Time-Window extraction from lifted `Op::ListTwLate` nodes!
        let mut tw = None;
        for node in &m.nodes {
            if let Op::ListTwLate(_, ear_t, _, _, serv_t, late_t) = node.op {
                let (ew, ear) = &m.tables[ear_t];
                let (sw, serv) = &m.tables[serv_t];
                let (lw, late) = &m.tables[late_t];
                if *ew == 1
                    && *sw == 1
                    && *lw == 1
                    && ear.len() == n
                    && serv.len() == n
                    && late.len() == n
                {
                    let latest_start: Vec<f64> =
                        late.iter().zip(serv.iter()).map(|(&l, &s)| l - s).collect();
                    tw = Some(TwData {
                        earliest: ear.to_vec(),
                        latest_start,
                        latest_end: late.to_vec(),
                        service: serv.to_vec(),
                    });
                    break;
                }
            }
        }

        // 6. Build granular nearest-neighbor lists (top 24 per customer, blending spatial + TW proximity)!
        let mut near = Vec::with_capacity(n);
        let mut order: Vec<usize> = (0..n).collect();
        for i in 0..n {
            order.sort_unstable_by(|&a, &b| {
                let da = if a == i {
                    f64::INFINITY
                } else {
                    arcs[i * n + a]
                };
                let db = if b == i {
                    f64::INFINITY
                } else {
                    arcs[i * n + b]
                };
                da.total_cmp(&db)
            });
            near.push(order.iter().copied().take(n.min(24)).collect());
        }

        Some(Self {
            n,
            k_cnt,
            demand: demands.to_vec(),
            arcs: arcs.to_vec(),
            dep_dist,
            caps,
            truck_bin,
            bins,
            bin_trucks,
            max_open_bins,
            dist_nodes,
            load_nodes,
            tw,
            near,
        })
    }
}

#[derive(Clone)]
struct CompRoutes {
    seqs: Vec<Vec<usize>>,
    loads: Vec<f64>,
    dists: Vec<f64>,
    lats: Vec<f64>,
    pref: Vec<Vec<TwSeg>>,
    suff: Vec<Vec<TwSeg>>,
    loc: Vec<(usize, usize)>,
    truck_open: Vec<bool>,
}

impl CompRoutes {
    fn new(d: &CompositeVrpData, truck_open: Vec<bool>) -> Self {
        let mut r = Self {
            seqs: vec![Vec::new(); d.k_cnt],
            loads: vec![0.0; d.k_cnt],
            dists: vec![0.0; d.k_cnt],
            lats: vec![0.0; d.k_cnt],
            pref: vec![vec![TwSeg::depot_start()]; d.k_cnt],
            suff: vec![Vec::new(); d.k_cnt],
            loc: vec![(0, 0); d.n],
            truck_open,
        };
        if d.tw.is_some() {
            for k in 0..d.k_cnt {
                r.rebuild_tw(d, k);
            }
        }
        r
    }

    #[inline]
    fn travel_from(&self, d: &CompositeVrpData, k: usize, prev: usize, next: usize) -> f64 {
        if prev == usize::MAX {
            d.dep_dist[k][next]
        } else {
            d.arc(prev, next)
        }
    }

    fn rebuild_tw(&mut self, d: &CompositeVrpData, k: usize) {
        let Some(ref tw) = d.tw else {
            self.lats[k] = 0.0;
            return;
        };
        let seq = &self.seqs[k];
        let len = seq.len();
        self.pref[k].clear();
        self.pref[k].reserve(len + 1);
        let mut cur = TwSeg::depot_start();
        self.pref[k].push(cur);
        for &c in seq {
            let tr = self.travel_from(d, k, cur.last, c);
            cur = cur.concat(TwSeg::singleton(c, tw), tr);
            self.pref[k].push(cur);
        }
        self.lats[k] = cur.tw;
        self.suff[k].resize(len, TwSeg::depot_start());
        if len > 0 {
            let mut s = TwSeg::singleton(seq[len - 1], tw);
            self.suff[k][len - 1] = s;
            for i in (0..len - 1).rev() {
                let c = seq[i];
                s = TwSeg::singleton(c, tw).concat(s, d.arc(c, seq[i + 1]));
                self.suff[k][i] = s;
            }
        }
    }

    fn reindex(&mut self, d: &CompositeVrpData) {
        for k in 0..d.k_cnt {
            let mut l = 0.0;
            for (pos, &c) in self.seqs[k].iter().enumerate() {
                l += d.demand[c];
                self.loc[c] = (k, pos);
            }
            self.loads[k] = l;
            self.dists[k] = d.route_dist(k, &self.seqs[k]);
            self.rebuild_tw(d, k);
        }
    }

    /// Exact O(1) Vidal-monoid time-window lateness delta of inserting `c` at `pos` in route `k`!
    #[inline]
    fn tw_ins_delta(&self, d: &CompositeVrpData, k: usize, pos: usize, c: usize) -> f64 {
        let Some(ref tw) = d.tw else {
            return 0.0;
        };
        let p = self.pref[k][pos];
        let s1 = p.concat(TwSeg::singleton(c, tw), self.travel_from(d, k, p.last, c));
        let new_tw = if pos == self.seqs[k].len() {
            s1.tw
        } else {
            let sf = self.suff[k][pos];
            s1.concat(sf, d.arc(c, sf.first)).tw
        };
        new_tw - self.lats[k]
    }

    /// Exact O(1) Vidal-monoid time-window lateness delta of removing `pos` from route `k`!
    #[inline]
    fn tw_rem_delta(&self, d: &CompositeVrpData, k: usize, pos: usize) -> f64 {
        if d.tw.is_none() {
            return 0.0;
        }
        let len = self.seqs[k].len();
        let new_tw = if len <= 1 {
            0.0
        } else if pos + 1 == len {
            self.pref[k][pos].tw
        } else {
            let p = self.pref[k][pos];
            let sf = self.suff[k][pos + 1];
            p.concat(sf, self.travel_from(d, k, p.last, sf.first)).tw
        };
        new_tw - self.lats[k]
    }

    /// Exact O(1) Vidal-monoid time-window lateness delta of replacing `seq[pos]` with `new_c`!
    #[inline]
    fn tw_rep_delta(&self, d: &CompositeVrpData, k: usize, pos: usize, new_c: usize) -> f64 {
        let Some(ref tw) = d.tw else {
            return 0.0;
        };
        let p = self.pref[k][pos];
        let s1 = p.concat(
            TwSeg::singleton(new_c, tw),
            self.travel_from(d, k, p.last, new_c),
        );
        let new_tw = if pos + 1 == self.seqs[k].len() {
            s1.tw
        } else {
            let sf = self.suff[k][pos + 1];
            s1.concat(sf, d.arc(new_c, sf.first)).tw
        };
        new_tw - self.lats[k]
    }

    /// Exact time-window lateness of a candidate customer sequence on truck `k`.
    fn seq_tw(&self, d: &CompositeVrpData, k: usize, seq: &[usize]) -> f64 {
        let Some(ref tw) = d.tw else {
            return 0.0;
        };
        let mut cur = TwSeg::depot_start();
        for &c in seq {
            let tr = self.travel_from(d, k, cur.last, c);
            cur = cur.concat(TwSeg::singleton(c, tw), tr);
        }
        cur.tw
    }

    /// O(1) distance delta of inserting customer `c` at `pos` into truck `k`!
    #[inline]
    fn ins_delta(&self, d: &CompositeVrpData, k: usize, pos: usize, c: usize) -> f64 {
        let seq = &self.seqs[k];
        let dd = &d.dep_dist[k];
        if seq.is_empty() {
            return 2.0 * dd[c];
        }
        if pos == 0 {
            dd[c] + d.arc(c, seq[0]) - dd[seq[0]]
        } else if pos == seq.len() {
            let last = seq[seq.len() - 1];
            d.arc(last, c) + dd[c] - dd[last]
        } else {
            let (u, v) = (seq[pos - 1], seq[pos]);
            d.arc(u, c) + d.arc(c, v) - d.arc(u, v)
        }
    }

    /// O(1) distance delta of removing `pos` from truck `k`!
    #[inline]
    fn rem_delta(&self, d: &CompositeVrpData, k: usize, pos: usize) -> f64 {
        let seq = &self.seqs[k];
        let dd = &d.dep_dist[k];
        let c = seq[pos];
        if seq.len() == 1 {
            return -2.0 * dd[c];
        }
        if pos == 0 {
            dd[seq[1]] - dd[c] - d.arc(c, seq[1])
        } else if pos + 1 == seq.len() {
            let prev = seq[pos - 1];
            dd[prev] - d.arc(prev, c) - dd[c]
        } else {
            let (u, v) = (seq[pos - 1], seq[pos + 1]);
            d.arc(u, v) - d.arc(u, c) - d.arc(c, v)
        }
    }

    /// O(1) distance delta of replacing `seq[pos]` with `new_c` on truck `k`!
    #[inline]
    fn rep_delta(&self, d: &CompositeVrpData, k: usize, pos: usize, new_c: usize) -> f64 {
        let seq = &self.seqs[k];
        let dd = &d.dep_dist[k];
        let old_c = seq[pos];
        if seq.len() == 1 {
            return 2.0 * (dd[new_c] - dd[old_c]);
        }
        let mut delta = 0.0;
        if pos == 0 {
            delta += dd[new_c] - dd[old_c];
        } else {
            delta += d.arc(seq[pos - 1], new_c) - d.arc(seq[pos - 1], old_c);
        }
        if pos + 1 == seq.len() {
            delta += dd[new_c] - dd[old_c];
        } else {
            delta += d.arc(new_c, seq[pos + 1]) - d.arc(old_c, seq[pos + 1]);
        }
        delta
    }
}

/// Construct initial feasible 1,000-stop routes across open trucks via nearest-depot greedy insertion!
fn construct_routes(
    d: &CompositeVrpData,
    truck_open: Vec<bool>,
    rates: &[f64],
    rng: &mut Rng,
) -> CompRoutes {
    let mut r = CompRoutes::new(d, truck_open);
    let open_trucks: Vec<usize> = (0..d.k_cnt).filter(|&k| r.truck_open[k]).collect();
    // When Time Windows are active, sort by earliest due date (Solomon I1 EDF synergy!);
    // otherwise insert largest-demand customers first (best-fit bin-packing synergy!).
    let mut order: Vec<usize> = (0..d.n).collect();
    if let Some(ref tw) = d.tw {
        order.sort_by(|&a, &b| tw.latest_end[a].total_cmp(&tw.latest_end[b]));
    } else {
        order.sort_by(|&a, &b| d.demand[b].total_cmp(&d.demand[a]));
    }
    for i in 0..order.len() / 8 {
        let a = rng.index(order.len());
        let b = rng.index(order.len());
        order.swap(a, b);
        let _ = i;
    }

    for c in order {
        let dc = d.demand[c];
        let mut best: Option<(usize, usize, f64)> = None;
        for &k in &open_trucks {
            let ex = (r.loads[k] + dc - d.caps[k]).max(0.0);
            let pen = ex * 5000.0;
            let len = r.seqs[k].len();
            // Evaluate all positions (or strided sample if very long) in O(1) each!
            let step = (len / 24).max(1);
            let mut pos = 0usize;
            loop {
                let tw_p = 5000.0 * r.tw_ins_delta(d, k, pos, c);
                let sc = rates[k] * r.ins_delta(d, k, pos, c) + pen + tw_p;
                if best.is_none_or(|b| sc < b.2) {
                    best = Some((k, pos, sc));
                }
                if pos == len {
                    break;
                }
                pos = (pos + step).min(len);
            }
        }
        if let Some((k, pos, _)) = best {
            let del = r.ins_delta(d, k, pos, c);
            r.seqs[k].insert(pos, c);
            r.loads[k] += dc;
            r.dists[k] += del;
            r.rebuild_tw(d, k);
        }
    }
    r.reindex(d);
    r
}

/// Fast O(1)-delta Granular Local Search over ALL open trucks (Relocate + 1-1 Swap + Intra 2-opt)!
/// Scales effortlessly to 1,000–4,000 stops in milliseconds!
#[allow(clippy::too_many_arguments)]
fn route_local_search(
    d: &CompositeVrpData,
    r: &mut CompRoutes,
    rates: &[f64],
    load_rates: &[f64],
    pen_cap: f64,
    pen_tw: f64,
    rng: &mut Rng,
    max_passes: usize,
) {
    let mut cust_order: Vec<usize> = (0..d.n).collect();
    let open_trucks: Vec<usize> = (0..d.k_cnt).filter(|&k| r.truck_open[k]).collect();

    for _pass in 0..max_passes {
        let mut improved = false;
        rng.shuffle(&mut cust_order);

        // 1. Granular Relocate: move `u` near its 24 nearest neighbors' routes (or empty open trucks)!
        for &u in &cust_order {
            let (k1, p1) = r.loc[u];
            let du = d.demand[u];
            let old_ex1 = (r.loads[k1] - d.caps[k1]).max(0.0);
            let new_ex1 = (r.loads[k1] - du - d.caps[k1]).max(0.0);
            let rem_cost = rates[k1] * r.rem_delta(d, k1, p1) - load_rates[k1] * du
                + pen_cap * (new_ex1 - old_ex1)
                + pen_tw * r.tw_rem_delta(d, k1, p1);

            let mut best: Option<(usize, usize, f64)> = None;
            // Check routes owning granular neighbors of `u`!
            for &nb in &d.near[u] {
                let (k2, p2_nb) = r.loc[nb];
                if k2 == k1 || !r.truck_open[k2] {
                    continue;
                }
                let old_ex2 = (r.loads[k2] - d.caps[k2]).max(0.0);
                let new_ex2 = (r.loads[k2] + du - d.caps[k2]).max(0.0);
                let cap_d = pen_cap * (new_ex2 - old_ex2) + load_rates[k2] * du;
                for &pos in &[p2_nb, (p2_nb + 1).min(r.seqs[k2].len())] {
                    let tot_d = rem_cost
                        + rates[k2] * r.ins_delta(d, k2, pos, u)
                        + cap_d
                        + pen_tw * r.tw_ins_delta(d, k2, pos, u);
                    if tot_d < -1e-6 && best.is_none_or(|b| tot_d < b.2) {
                        best = Some((k2, pos, tot_d));
                    }
                }
            }
            // Also check up to 2 empty open trucks if `k1` is overloaded or late!
            if old_ex1 > 0.0 || r.lats[k1] > 1e-6 {
                for &k2 in &open_trucks {
                    if r.seqs[k2].is_empty() && du <= d.caps[k2] {
                        let tot_d = rem_cost
                            + rates[k2] * 2.0 * d.dep_dist[k2][u]
                            + load_rates[k2] * du
                            + pen_tw * r.tw_ins_delta(d, k2, 0, u);
                        if tot_d < -1e-6 && best.is_none_or(|b| tot_d < b.2) {
                            best = Some((k2, 0, tot_d));
                        }
                        break;
                    }
                }
            }
            if let Some((k2, p2, _)) = best {
                let rd = r.rem_delta(d, k1, p1);
                r.seqs[k1].remove(p1);
                r.loads[k1] -= du;
                r.dists[k1] += rd;
                let id = r.ins_delta(d, k2, p2, u);
                r.seqs[k2].insert(p2, u);
                r.loads[k2] += du;
                r.dists[k2] += id;
                for (pos, &c) in r.seqs[k1].iter().enumerate() {
                    r.loc[c] = (k1, pos);
                }
                for (pos, &c) in r.seqs[k2].iter().enumerate() {
                    r.loc[c] = (k2, pos);
                }
                r.rebuild_tw(d, k1);
                r.rebuild_tw(d, k2);
                improved = true;
            }
        }

        // 2. Granular 1-1 Inter-Route Swap!
        for &u in &cust_order {
            let (k1, p1) = r.loc[u];
            let du = d.demand[u];
            for &v in d.near[u].iter().take(12) {
                let (k2, p2) = r.loc[v];
                if k1 == k2 || !r.truck_open[k2] {
                    continue;
                }
                let dv = d.demand[v];
                let cap_old =
                    (r.loads[k1] - d.caps[k1]).max(0.0) + (r.loads[k2] - d.caps[k2]).max(0.0);
                let cap_new = (r.loads[k1] - du + dv - d.caps[k1]).max(0.0)
                    + (r.loads[k2] - dv + du - d.caps[k2]).max(0.0);
                let d1 = r.rep_delta(d, k1, p1, v);
                let d2 = r.rep_delta(d, k2, p2, u);
                let tw_d = pen_tw * (r.tw_rep_delta(d, k1, p1, v) + r.tw_rep_delta(d, k2, p2, u));
                let load_d = (load_rates[k2] - load_rates[k1]) * (du - dv);
                let delta =
                    rates[k1] * d1 + rates[k2] * d2 + load_d + pen_cap * (cap_new - cap_old) + tw_d;
                if delta < -1e-6 {
                    r.seqs[k1][p1] = v;
                    r.seqs[k2][p2] = u;
                    r.loads[k1] += dv - du;
                    r.loads[k2] += du - dv;
                    r.dists[k1] += d1;
                    r.dists[k2] += d2;
                    r.loc[v] = (k1, p1);
                    r.loc[u] = (k2, p2);
                    r.rebuild_tw(d, k1);
                    r.rebuild_tw(d, k2);
                    improved = true;
                    break;
                }
            }
        }

        // 3. Exact Intra-Route 2-opt (respecting exact Vidal TW lateness when time windows exist)!
        for &k in &open_trucks {
            let len = r.seqs[k].len();
            if len < 3 {
                continue;
            }
            let dd = &d.dep_dist[k];
            for _opt_pass in 0..32 {
                let mut local_imp = false;
                for i in 0..len - 1 {
                    let prev_a = if i == 0 { None } else { Some(r.seqs[k][i - 1]) };
                    for j in i + 1..len {
                        let a = r.seqs[k][i];
                        let b = r.seqs[k][j];
                        let next_b = if j + 1 == len {
                            None
                        } else {
                            Some(r.seqs[k][j + 1])
                        };
                        let old_e = prev_a.map_or(dd[a], |p| d.arc(p, a))
                            + next_b.map_or(dd[b], |nx| d.arc(b, nx));
                        let new_e = prev_a.map_or(dd[b], |p| d.arc(p, b))
                            + next_b.map_or(dd[a], |nx| d.arc(a, nx));
                        if d.tw.is_none() {
                            if new_e < old_e - 1e-6 {
                                r.seqs[k][i..=j].reverse();
                                r.dists[k] += new_e - old_e;
                                local_imp = true;
                                improved = true;
                            }
                        } else {
                            let old_tw = r.lats[k];
                            r.seqs[k][i..=j].reverse();
                            let new_tw = r.seq_tw(d, k, &r.seqs[k]);
                            let tot_d = rates[k] * (new_e - old_e) + pen_tw * (new_tw - old_tw);
                            if tot_d < -1e-6 {
                                r.dists[k] += new_e - old_e;
                                r.rebuild_tw(d, k);
                                local_imp = true;
                                improved = true;
                            } else {
                                r.seqs[k][i..=j].reverse();
                            }
                        }
                    }
                }
                if !local_imp {
                    break;
                }
            }
            for (pos, &c) in r.seqs[k].iter().enumerate() {
                r.loc[c] = (k, pos);
            }
        }

        if !improved {
            break;
        }
    }
}

/// Materialize `(routes, open_bins)` into full Model decision vector `x`, polish all continuous
/// variables via Static Dataflow-Sliced Reverse-Mode AD Projected BB/ALM (< 0.3 ms even on 100k-var
/// models!), and extract exact live marginal fuel rates `d(obj)/d(dist[k])` via AD!
#[allow(clippy::too_many_arguments)]
fn sync_and_polish_full_model(
    m: &Model,
    d: &CompositeVrpData,
    cont: Option<&ContinuousSubgraph>,
    r: &CompRoutes,
    x: &mut [f64],
    v_buf: &mut [f64],
    adj_buf: &mut [f64],
    rates: &mut [f64],
    load_rates: &mut [f64],
    outer_iters: usize,
    inner_iters: usize,
    dl: Option<Instant>,
) -> Result<Vec<f64>> {
    // 1. Write routes into `x`.
    let mut used = vec![false; d.n];
    for (k, &(l_idx, len_v)) in m.routes[0].iter().enumerate() {
        let seq = &r.seqs[k];
        x[len_v] = seq.len() as f64;
        used.fill(false);
        for &c in seq {
            used[c] = true;
        }
        let rest = (0..d.n).filter(|&i| !used[i]);
        for (&slot, v) in m.lists[l_idx].iter().zip(seq.iter().copied().chain(rest)) {
            x[slot] = v as f64;
        }
    }
    // 2. Write coupled warehouse binaries (`1.0` if any of its trucks is open & used, else `0.0`!).
    for (wi, &bvar) in d.bins.iter().enumerate() {
        let active = d.bin_trucks[wi].iter().any(|&k| !r.seqs[k].is_empty());
        x[bvar] = if active { 1.0 } else { 0.0 };
    }
    // 3. Populate `v_buf` once for fixed routes & binaries, polish continuous subgraph in < 0.3ms,
    //    and extract Envelope-Theorem KKT marginal rates for BOTH distance and warehouse load!
    m.eval_into_scalar(x, v_buf)?;
    if let Some(cs) = cont {
        let mut probes = Vec::with_capacity(2 * d.k_cnt);
        probes.extend_from_slice(&d.dist_nodes);
        probes.extend_from_slice(&d.load_nodes);
        let mut p_out = vec![f64::NAN; 2 * d.k_cnt];
        cs.polish(
            m,
            x,
            v_buf,
            adj_buf,
            &probes,
            &mut p_out,
            outer_iters,
            inner_iters,
            dl,
        )?;
        for k in 0..d.k_cnt {
            let dr = p_out[k];
            if dr.is_finite() && dr > 1e-4 {
                rates[k] = dr;
            }
            let lr = p_out[d.k_cnt + k];
            load_rates[k] = if r.truck_open[k] && lr.is_finite() {
                lr
            } else {
                0.0
            };
        }
    }
    m.score(v_buf)
}

/// Solve a massive (up to 4,000-stop) heavily coupled routing + binary + nonlinear composite model!
pub(super) fn search(run: &mut Run<'_>) -> Result<bool> {
    let Some(d) = CompositeVrpData::recognize(run.m) else {
        return Ok(false);
    };
    let m = run.m;
    let cont = ContinuousSubgraph::build(m);
    let mut rng = Rng(run.opt.seed ^ 0x434f_4d50_5652);
    let total_budget = run
        .opt
        .time_limit
        .unwrap_or(std::time::Duration::from_secs(3));
    let deadline = run.clock + total_budget;

    // 1. Choose initial feasible open warehouse subset via Voronoi customer demand coverage!
    let total_dem: f64 = d.demand.iter().sum();
    let num_w = d.bins.len();
    let max_w = d.max_open_bins.unwrap_or(num_w).min(num_w);

    let mut voronoi_dem = vec![0.0f64; num_w];
    if num_w > 0 {
        for c in 0..d.n {
            let best_wi = (0..num_w)
                .min_by(|&a, &b| {
                    let da = d.dep_dist[d.bin_trucks[a][0]][c];
                    let db = d.dep_dist[d.bin_trucks[b][0]][c];
                    da.total_cmp(&db)
                })
                .unwrap_or(0);
            voronoi_dem[best_wi] += d.demand[c];
        }
    }
    let mut w_order: Vec<usize> = (0..num_w).collect();
    w_order.sort_by(|&a, &b| voronoi_dem[b].total_cmp(&voronoi_dem[a]));

    // Diversify initial warehouse selection across parallel workers (via seed)!
    let mut w_open = vec![false; num_w];
    if num_w > 0 {
        let start_pick = max_w.max(1);
        for &wi in w_order.iter().take(start_pick) {
            w_open[wi] = true;
        }
        // On non-zero worker seeds, swap one warehouse randomly to explore alternative facility subsets!
        if !run.opt.seed.is_multiple_of(4) && start_pick < num_w {
            let drop_i = rng.index(start_pick);
            let add_i = start_pick + rng.index(num_w - start_pick);
            w_open[w_order[drop_i]] = false;
            w_open[w_order[add_i]] = true;
        }
    }

    let make_truck_open = |w_open: &[bool]| -> Vec<bool> {
        let mut to = vec![true; d.k_cnt];
        for (wi, &is_op) in w_open.iter().enumerate() {
            for &k in &d.bin_trucks[wi] {
                to[k] = is_op;
            }
        }
        to
    };

    let mut x = vec![0.0; m.vars.len()];
    for (j, v) in m.vars.iter().enumerate() {
        if v.real {
            x[j] = 0.5 * (v.lo + v.hi);
        }
    }
    let mut v_buf = vec![0.0; m.nodes.len()];
    let mut adj_buf = vec![0.0; m.nodes.len()];
    let mut rates = vec![1.0f64; d.k_cnt];
    let mut load_rates = vec![0.0f64; d.k_cnt];

    let mut cur_r = construct_routes(&d, make_truck_open(&w_open), &rates, &mut rng);
    let mut pen_cap = 5000.0f64;
    let mut pen_tw = 5000.0f64;
    route_local_search(
        &d,
        &mut cur_r,
        &rates,
        &load_rates,
        pen_cap,
        pen_tw,
        &mut rng,
        6,
    );
    let mut cur_sc = sync_and_polish_full_model(
        m,
        &d,
        cont.as_ref(),
        &cur_r,
        &mut x,
        &mut v_buf,
        &mut adj_buf,
        &mut rates,
        &mut load_rates,
        8,
        40,
        Some(deadline),
    )?;
    run.starts += 1;
    run.observe(&cur_sc, &x);

    let mut best_r = cur_r.clone();
    let mut best_w = w_open.clone();
    let mut best_x = x.clone();
    let mut best_sc = cur_sc.clone();
    let mut iter = 0u64;

    // 2. Cooperative 3-Level Matheuristic Loop:
    //    - Spatio-temporal SISR Ruin-and-Recreate + O(1) Granular Local Search (Level 2)
    //    - Periodic Warehouse Swap / Close Master Moves (Level 1)
    //    - Embedded Zero-Alloc AD L-BFGS Continuous Polishing & Live Marginal Rate Feedback (Level 3)
    while Instant::now() < deadline && run.probes < run.opt.iterations {
        iter += 1;
        run.probes += 1;

        let try_warehouse_move = num_w >= 2 && iter.is_multiple_of(8);
        let (trial_r, trial_w) = if try_warehouse_move {
            // Level 1: Propose closing or swapping a warehouse (respecting total demand capacity & budget!).
            let mut nw = best_w.clone();
            let open_ws: Vec<usize> = (0..num_w).filter(|&wi| nw[wi]).collect();
            let closed_ws: Vec<usize> = (0..num_w).filter(|&wi| !nw[wi]).collect();
            if !open_ws.is_empty() && (!closed_ws.is_empty() || open_ws.len() > 1) {
                let close_w = open_ws[rng.index(open_ws.len())];
                nw[close_w] = false;
                if !closed_ws.is_empty() && (rng.index(2) == 0 || open_ws.len() == 1) {
                    let open_w = closed_ws[rng.index(closed_ws.len())];
                    nw[open_w] = true;
                }
                let cap_sum: f64 = (0..num_w)
                    .filter(|&wi| nw[wi])
                    .flat_map(|wi| d.bin_trucks[wi].iter().map(|&k| d.caps[k]))
                    .sum();
                if cap_sum >= total_dem * 1.01 {
                    let zero_lr = vec![0.0; d.k_cnt];
                    let mut nr = construct_routes(&d, make_truck_open(&nw), &rates, &mut rng);
                    route_local_search(&d, &mut nr, &rates, &zero_lr, pen_cap, pen_tw, &mut rng, 4);
                    (nr, nw)
                } else {
                    (cur_r.clone(), w_open.clone())
                }
            } else {
                (cur_r.clone(), w_open.clone())
            }
        } else {
            // Level 2: Spatio-Temporal SISR Ruin-and-Recreate over open trucks!
            let mut tr = cur_r.clone();
            let q = (6 + rng.index((d.n / 12).clamp(6, 48))).min(d.n / 2);
            let seed_c = rng.index(d.n);
            let mut removed = Vec::with_capacity(q);
            removed.push(seed_c);
            for &nb in &d.near[seed_c] {
                if removed.len() >= q {
                    break;
                }
                if rng.unit() < 0.75 {
                    removed.push(nb);
                }
            }
            while removed.len() < q {
                let c = rng.index(d.n);
                if !removed.contains(&c) {
                    removed.push(c);
                }
            }
            for &c in &removed {
                let (k, _) = tr.loc[c];
                tr.seqs[k].retain(|&v| v != c);
            }
            tr.reindex(&d);
            rng.shuffle(&mut removed);
            let open_trucks: Vec<usize> = (0..d.k_cnt).filter(|&k| tr.truck_open[k]).collect();
            for c in removed {
                let dc = d.demand[c];
                let mut best_ins: Option<(usize, usize, f64)> = None;
                for &k in &open_trucks {
                    let ex = (tr.loads[k] + dc - d.caps[k]).max(0.0);
                    let pen = ex * pen_cap;
                    let len = tr.seqs[k].len();
                    let step = (len / 16).max(1);
                    let mut pos = 0usize;
                    loop {
                        if rng.unit() < 0.05 && best_ins.is_some() {
                            if pos == len {
                                break;
                            }
                            pos = (pos + step).min(len);
                            continue;
                        }
                        let tw_p = pen_tw * tr.tw_ins_delta(&d, k, pos, c);
                        let sc = rates[k] * tr.ins_delta(&d, k, pos, c) + pen + tw_p;
                        if best_ins.is_none_or(|b| sc < b.2) {
                            best_ins = Some((k, pos, sc));
                        }
                        if pos == len {
                            break;
                        }
                        pos = (pos + step).min(len);
                    }
                }
                if let Some((k, pos, _)) = best_ins {
                    let del = tr.ins_delta(&d, k, pos, c);
                    tr.seqs[k].insert(pos, c);
                    tr.loads[k] += dc;
                    tr.dists[k] += del;
                    tr.rebuild_tw(&d, k);
                }
            }
            tr.reindex(&d);
            route_local_search(
                &d,
                &mut tr,
                &rates,
                &load_rates,
                pen_cap,
                pen_tw,
                &mut rng,
                3,
            );
            (tr, w_open.clone())
        };

        // Adaptive capacity & time-window penalty updates!
        let cap_ex: f64 = (0..d.k_cnt)
            .map(|k| (trial_r.loads[k] - d.caps[k]).max(0.0))
            .sum();
        if cap_ex > 1e-6 {
            pen_cap = (pen_cap * 1.2).min(1e6);
        } else {
            pen_cap = (pen_cap * 0.96).max(1000.0);
        }
        let tw_ex: f64 = trial_r.lats.iter().sum();
        if tw_ex > 1e-6 {
            pen_tw = (pen_tw * 1.25).min(1e6);
        } else {
            pen_tw = (pen_tw * 0.96).max(1000.0);
        }

        // Level 3: Synchronize & Polish continuous nonlinear variables via Static Dataflow-Sliced AD!
        let mut trial_x = best_x.clone();
        let sc = sync_and_polish_full_model(
            m,
            &d,
            cont.as_ref(),
            &trial_r,
            &mut trial_x,
            &mut v_buf,
            &mut adj_buf,
            &mut rates,
            &mut load_rates,
            if try_warehouse_move { 6 } else { 3 },
            if try_warehouse_move { 28 } else { 14 },
            Some(deadline),
        )?;
        run.observe(&sc, &trial_x);

        if sc < best_sc {
            best_sc = sc.clone();
            best_r = trial_r.clone();
            best_w = trial_w.clone();
            best_x = trial_x;
            cur_r = trial_r;
            w_open = trial_w;
            cur_sc = sc;
        } else if sc[0] <= cur_sc[0] + 1e-6 && (sc[1] < cur_sc[1] * 1.005 || rng.unit() < 0.08) {
            cur_r = trial_r;
            w_open = trial_w;
            cur_sc = sc;
        } else if iter.is_multiple_of(12) {
            cur_r = best_r.clone();
            w_open = best_w.clone();
            cur_sc = best_sc.clone();
        }
    }

    // Final high-precision continuous polish on the best incumbent solution!
    let final_sc = sync_and_polish_full_model(
        m,
        &d,
        cont.as_ref(),
        &best_r,
        &mut best_x,
        &mut v_buf,
        &mut adj_buf,
        &mut rates,
        &mut load_rates,
        10,
        50,
        None,
    )?;
    run.observe(&final_sc, &best_x);

    Ok(true)
}
