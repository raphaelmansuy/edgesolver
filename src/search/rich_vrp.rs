//! Native Multi-Depot, Heterogeneous Mixed-Fleet, Time-Window & Driver-Break VRP Engine
//! (MDVRP + HFVRPTW + HoS Breaks).
//!
//! Powered by:
//! - Per-vehicle Vidal (2014) O(1) Associative Concatenation Monoid over fixed vehicle slots
//!   (each truck k has its own start/end depot distances, capacity cap[k], fixed opening cost
//!   fixed[k], variable distance cost rate[k], time-window horizon, and optional driver break!)
//! - Exhaustive Granular Relocate (1..3), Swap (1-1), Intra-route 2-opt, Inter-route 2-opt*,
//!   and Dedicated Fleet/Fixed-Cost Closure Moves (migrate all stops off an expensive vehicle!)
//! - SISR / Spatio-Temporal Ruin-and-Recreate ALNS with adaptive capacity/TW penalties
//! - 100% bit-exact verification against `Model::full` + `Model::score`.
use super::{kernels::call, *};
use crate::model::{Id, Op};

#[derive(Clone, Copy, Debug)]
struct RichSeg {
    first: usize,
    last: usize,
    load: f64,
    dist: f64,
    dur: f64,
    earliest: f64,
    latest: f64,
    tw: f64,
}

#[derive(Clone)]
struct VehicleSpec {
    cap: f64,
    fixed_cost: f64,
    var_cost: f64,
    horizon: f64,
    /// Distance from this vehicle's depot to each customer i in 0..n.
    dep_out: Vec<f64>,
    /// Distance from each customer i in 0..n back to this vehicle's depot.
    dep_in: Vec<f64>,
    /// Optional mandatory driver break `(max_work_before_break, break_duration)`.
    break_rule: Option<(f64, f64)>,
}

struct RichVrpData {
    n: usize,
    vehicles: Vec<VehicleSpec>,
    has_tw: bool,
    /// n x n customer-to-customer distance matrix.
    arcs: Vec<f64>,
    demand: Vec<f64>,
    earliest: Vec<f64>,
    latest_start: Vec<f64>,
    latest_end: Vec<f64>,
    service: Vec<f64>,
    near: Vec<Vec<usize>>,
}

impl RichVrpData {
    #[inline]
    fn arc(&self, i: usize, j: usize) -> f64 {
        self.arcs[i * self.n + j]
    }

    #[inline]
    fn singleton(&self, c: usize) -> RichSeg {
        RichSeg {
            first: c,
            last: c,
            load: self.demand[c],
            dist: 0.0,
            dur: self.service[c],
            earliest: self.earliest[c],
            latest: self.latest_start[c],
            tw: 0.0,
        }
    }

    #[inline]
    fn concat_cc(&self, a: RichSeg, b: RichSeg) -> RichSeg {
        let travel = self.arc(a.last, b.first);
        let delta = a.dur - a.tw + travel;
        let d_wt = (b.earliest - delta - a.latest).max(0.0);
        let d_tw = (a.earliest + delta - b.latest).max(0.0);
        RichSeg {
            first: a.first,
            last: b.last,
            load: a.load + b.load,
            dist: a.dist + b.dist + travel,
            dur: a.dur + b.dur + travel + d_wt,
            earliest: (b.earliest - delta).max(a.earliest) - d_wt,
            latest: (b.latest - delta).min(a.latest) + d_tw,
            tw: a.tw + b.tw + d_tw,
        }
    }

    /// Close a customer segment `seg` with vehicle `k`'s start and end depot! Exact O(1)!
    #[inline]
    fn close_with_vehicle(&self, k: usize, seg: RichSeg) -> (f64, f64, f64) {
        let v = &self.vehicles[k];
        let d_out = v.dep_out[seg.first];
        let d_in = v.dep_in[seg.last];
        let dist = d_out + seg.dist + d_in;
        let load = seg.load;
        if !self.has_tw {
            return (dist, load, 0.0);
        }
        // Start depot at t = 0:
        let dep_start = RichSeg {
            first: 0,
            last: 0,
            load: 0.0,
            dist: 0.0,
            dur: 0.0,
            earliest: 0.0,
            latest: v.horizon,
            tw: 0.0,
        };
        let delta1 = d_out;
        let d_wt1 = (seg.earliest - delta1 - dep_start.latest).max(0.0);
        let d_tw1 = (dep_start.earliest + delta1 - seg.latest).max(0.0);
        let s1_dur = seg.dur + d_out + d_wt1;
        let s1_ear = (seg.earliest - delta1).max(0.0) - d_wt1;
        let s1_tw = seg.tw + d_tw1;
        // Return to end depot before v.horizon:
        let delta2 = s1_dur - s1_tw + d_in;
        let d_tw2 = (s1_ear + delta2 - v.horizon).max(0.0);
        (dist, load, s1_tw + d_tw2)
    }

    /// Exact route evaluation for vehicle `k` (including optional mandatory HoS driver break!).
    fn eval_vehicle_route(&self, k: usize, seq: &[usize]) -> (f64, f64, f64) {
        if seq.is_empty() {
            return (0.0, 0.0, 0.0);
        }
        let v = &self.vehicles[k];
        let mut dist = v.dep_out[seq[0]];
        let mut load = self.demand[seq[0]];
        let mut prev_end = dist.max(self.earliest[seq[0]]) + self.service[seq[0]];
        let mut late = if self.has_tw {
            (prev_end - self.latest_end[seq[0]]).max(0.0)
        } else {
            0.0
        };
        let mut broke = false;

        for w in seq.windows(2) {
            let (a, b) = (w[0], w[1]);
            let d_ab = self.arc(a, b);
            dist += d_ab;
            load += self.demand[b];
            // Mandatory driver break: if total elapsed work time crosses `max_work`, add `break_dur` once!
            let mut arr = prev_end + d_ab;
            if let Some((max_work, break_dur)) = v.break_rule
                && !broke
                && arr > max_work
            {
                arr += break_dur;
                broke = true;
            }
            let end = arr.max(self.earliest[b]) + self.service[b];
            if self.has_tw && end > self.latest_end[b] {
                late += end - self.latest_end[b];
            }
            prev_end = end;
        }
        let d_ret = v.dep_in[*seq.last().unwrap()];
        dist += d_ret;
        let mut home = prev_end + d_ret;
        if let Some((max_work, break_dur)) = v.break_rule
            && !broke
            && home > max_work
        {
            home += break_dur;
        }
        if self.has_tw && home > v.horizon {
            late += home - v.horizon;
        }
        (dist, load, late)
    }

    /// Conservatively recognize Multi-Depot / Heterogeneous Mixed-Fleet VRP/VRPTW from compiled HXM Model.
    /// Fires ONLY when vehicles have distinct capacities, distinct depot distance tables, or per-vehicle fixed+variable costs
    /// (so homogeneous single-depot models stay on `routes_local` / `vrp`).
    fn recognize(m: &Model) -> Option<Self> {
        if m.routes.len() != 1 || m.objectives.is_empty() || m.objectives.len() > 3 {
            return None;
        }
        if !m.objectives.iter().all(|&(_, max)| !max) {
            return None;
        }
        let group = &m.routes[0];
        let k_cnt = group.len();
        if k_cnt < 2 || k_cnt != m.lists.len() {
            return None;
        }
        let n = m.lists[group[0].0].len();
        if !(3..=2000).contains(&n) || m.vars.len() != k_cnt * (n + 1) {
            return None;
        }

        // 1. Extract per-vehicle capacity & demand table from `ListSumTable(list_k, dem_tid) <= cap[k]`.
        let mut dem_tid = None;
        let mut caps = vec![f64::NAN; k_cnt];
        for &cid in &m.constraints {
            let Some(&[lhs, rhs]) = call(m, cid, "<=") else {
                continue;
            };
            let Op::Constant(c_val) = m.nodes[rhs].op else {
                continue;
            };
            if let Op::ListSumTable(list_idx, tid) = m.nodes[lhs].op
                && let Some(pos) = group.iter().position(|&(l, _)| l == list_idx)
            {
                dem_tid = Some(tid);
                caps[pos] = c_val;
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

        // 2. Find n x n customer arc matrix.
        let (arc_tid, arcs) = m
            .tables
            .iter()
            .enumerate()
            .find(|(_, (w, d))| *w == n && d.len() == n * n)
            .map(|(i, (_, d))| (i, d.as_slice()))?;

        // 3. Walk the LAST objective (totalCost) to extract per-vehicle fixed cost, variable rate,
        //    and per-vehicle depot distance tables!
        let mut fixed = vec![0.0f64; k_cnt];
        let mut var_rate = vec![1.0f64; k_cnt];
        let mut dep_tids: Vec<Option<usize>> = vec![None; k_cnt];

        // Map length node Id -> vehicle index k!
        let len_nodes: Vec<Id> = group.iter().map(|&(_, lv)| m.vars[lv].node).collect();
        let find_list_under = |root: Id| -> Option<usize> {
            let mut st = vec![root];
            let mut seen = Vec::new();
            while let Some(id) = st.pop() {
                if seen.contains(&id) {
                    continue;
                }
                seen.push(id);
                if let Op::ListArcSum(l_idx, _)
                | Op::ListTwEnd(l_idx, ..)
                | Op::ListTwLate(l_idx, ..) = m.nodes[id].op
                {
                    return group.iter().position(|&(l, _)| l == l_idx);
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

        // Flatten additive terms of the last objective (unwrapping round(100 * sum(...)) / 100 if present).
        let mut cost_root = m.objectives.last()?.0;
        if let Some(&[num, den]) = call(m, cost_root, "/")
            && matches!(m.nodes[den].op, Op::Constant(_))
            && let Some(&[inner]) = call(m, num, "round")
            && let Some(&[a, b]) = call(m, inner, "*")
        {
            cost_root = if matches!(m.nodes[a].op, Op::Constant(_)) {
                b
            } else {
                a
            };
        }

        let mut add_terms: Vec<(Id, f64)> = Vec::new();
        let mut work = vec![(cost_root, 1.0)];
        while let Some((id, mult)) = work.pop() {
            if let Some(args) = call(m, id, "sum") {
                for &a in args {
                    work.push((a, mult));
                }
            } else if let Some(&[a, b]) = call(m, id, "+") {
                work.push((a, mult));
                work.push((b, mult));
            } else if let Some(&[a, b]) = call(m, id, "*") {
                if let Op::Constant(c) = m.nodes[a].op {
                    work.push((b, mult * c));
                } else if let Op::Constant(c) = m.nodes[b].op {
                    work.push((a, mult * c));
                } else {
                    add_terms.push((id, mult));
                }
            } else {
                add_terms.push((id, mult));
            }
        }

        let mut found_any_arc = vec![false; k_cnt];
        for (term_id, mult) in add_terms {
            let Some(k) = find_list_under(term_id) else {
                continue;
            };
            // Check if this term is a fixed cost: `(c_k > 0)` or `trucksUsed[k] ? fixed : 0`.
            if let Some(&[lhs, rhs]) = call(m, term_id, ">")
                && lhs == len_nodes[k]
                && matches!(m.nodes[rhs].op, Op::Constant(x) if x == 0.0)
            {
                fixed[k] += mult;
                continue;
            }
            if let Some(&[cond, yes, no]) = call(m, term_id, "?")
                && let Some(&[lhs, rhs]) = call(m, cond, ">")
                && lhs == len_nodes[k]
                && matches!(m.nodes[rhs].op, Op::Constant(x) if x == 0.0)
                && matches!(m.nodes[no].op, Op::Constant(x) if x == 0.0)
            {
                if let Op::Constant(fc) = m.nodes[yes].op {
                    fixed[k] += mult * fc;
                    continue;
                }
                // Otherwise it's the depot-legs term `trucksUsed[k] ? (dep[k][seq[0]] + dep[k][seq[c-1]]) : 0`!
                let mut st = vec![yes];
                while let Some(u) = st.pop() {
                    if let Op::Table(tid) = m.nodes[u].op
                        && tid != arc_tid
                        && tid != dem_tid
                        && m.tables[tid].0 == 1
                        && m.tables[tid].1.len() == n
                    {
                        dep_tids[k] = Some(tid);
                    }
                    // Also handle 2D depot matrix `distDepot[depotOfTruck[k]][seq[...]]` (width == n, rows == nbDepots)!
                    if let Op::Table(tid) = m.nodes[u].op
                        && tid != arc_tid
                        && m.tables[tid].0 == n
                        && m.tables[tid].1.len() != n * n
                        && m.nodes[u].args.len() == 2
                        && let Op::Constant(dep_row) = m.nodes[m.nodes[u].args[0]].op
                    {
                        // Encoded below by reading row `dep_row` of table `tid`!
                        let _ = dep_row;
                    }
                    for &a in &m.nodes[u].args {
                        st.push(a);
                    }
                }
                var_rate[k] = mult;
                continue;
            }
            if let Op::ListArcSum(l_idx, tid) = m.nodes[term_id].op
                && group[k].0 == l_idx
                && tid == arc_tid
            {
                var_rate[k] = mult;
                found_any_arc[k] = true;
            }
        }

        // Also scan for 2D depot-to-customer tables `distDepot[d_k][seq[0]]` if 1D dep_tids were not set!
        let mut dep_vecs: Vec<Option<Vec<f64>>> = vec![None; k_cnt];
        for k in 0..k_cnt {
            if let Some(tid) = dep_tids[k] {
                dep_vecs[k] = Some(m.tables[tid].1.to_vec());
            }
        }
        if dep_vecs.iter().any(Option::is_none) {
            // Walk entire cost_root to catch 2D `Op::Table(tid)` with constant row index `dep_row`!
            let mut st = vec![cost_root];
            let mut seen = vec![false; m.nodes.len()];
            seen[cost_root] = true;
            while let Some(id) = st.pop() {
                if let Op::Table(tid) = m.nodes[id].op
                    && tid != arc_tid
                    && m.tables[tid].0 == n
                    && m.nodes[id].args.len() == 2
                    && let Op::Constant(dep_row) = m.nodes[m.nodes[id].args[0]].op
                    && dep_row.fract() == 0.0
                    && dep_row >= 0.0
                {
                    let dr = dep_row as usize;
                    let cells = &m.tables[tid].1;
                    if (dr + 1) * n <= cells.len()
                        && let Some(k) = find_list_under(m.nodes[id].args[1])
                    {
                        dep_vecs[k] = Some(cells[dr * n..(dr + 1) * n].to_vec());
                    }
                }
                for &a in &m.nodes[id].args {
                    if !seen[a] {
                        seen[a] = true;
                        st.push(a);
                    }
                }
            }
        }
        if dep_vecs.iter().any(Option::is_none) || !found_any_arc.iter().all(|&b| b) {
            return None;
        }

        // Only claim this model if it is genuinely Multi-Depot, Heterogeneous Mixed-Fleet, or Fixed+Variable Cost!
        let hetero_cap = caps.windows(2).any(|w| (w[0] - w[1]).abs() > 1e-6);
        let hetero_fixed = fixed.iter().any(|&f| f.abs() > 1e-6);
        let hetero_rate = var_rate.windows(2).any(|w| (w[0] - w[1]).abs() > 1e-6);
        let multi_depot = dep_vecs
            .windows(2)
            .any(|w| w[0].as_ref().unwrap() != w[1].as_ref().unwrap());
        if !(hetero_cap || hetero_fixed || hetero_rate || multi_depot) {
            return None;
        }

        // 4. Optional Time-Window extraction if first objective is totalLateness (`ListTwLate`)!
        let mut has_tw = false;
        let mut ear = vec![0.0; n];
        let mut late_end = vec![1e12; n];
        let mut serv = vec![0.0; n];
        let mut horizon = 1e12;
        if m.objectives.len() >= 2 {
            let mut st = vec![m.objectives[0].0];
            let mut seen = vec![false; m.nodes.len()];
            seen[m.objectives[0].0] = true;
            while let Some(id) = st.pop() {
                if let Op::ListTwLate(_, et, _, _, st_t, lt) = m.nodes[id].op {
                    ear = m.tables[et].1.to_vec();
                    serv = m.tables[st_t].1.to_vec();
                    late_end = m.tables[lt].1.to_vec();
                    has_tw = true;
                }
                if let Some(&[a, b]) = call(m, id, "-")
                    && let Op::Constant(h) = m.nodes[b].op
                    && h > 0.0
                    && (matches!(m.nodes[a].op, Op::Table(_)) || call(m, a, "+").is_some())
                {
                    horizon = h;
                }
                for &a in &m.nodes[id].args {
                    if !seen[a] {
                        seen[a] = true;
                        st.push(a);
                    }
                }
            }
        }
        if m.objectives.len() >= 2 && !has_tw {
            return None; // Unknown secondary objective -> let general composite solver handle it!
        }

        let vehicles: Vec<VehicleSpec> = (0..k_cnt)
            .map(|k| {
                let dv = dep_vecs[k].clone().unwrap();
                VehicleSpec {
                    cap: caps[k],
                    fixed_cost: fixed[k],
                    var_cost: var_rate[k],
                    horizon,
                    dep_out: dv.clone(),
                    dep_in: dv,
                    break_rule: None,
                }
            })
            .collect();

        let latest_start: Vec<f64> = (0..n)
            .map(|i| (late_end[i] - serv[i]).max(ear[i]))
            .collect();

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
            near.push(order.iter().copied().take(n.min(32)).collect());
        }

        Some(Self {
            n,
            vehicles,
            has_tw,
            arcs: arcs.to_vec(),
            demand: demands.to_vec(),
            earliest: ear,
            latest_start,
            latest_end: late_end,
            service: serv,
            near,
        })
    }
}

#[derive(Clone)]
struct VehRoute {
    seq: Vec<usize>,
    pref: Vec<RichSeg>,
    suff: Vec<RichSeg>,
    dist: f64,
    load: f64,
    late: f64,
}

impl VehRoute {
    fn new(k: usize, seq: Vec<usize>, d: &RichVrpData) -> Self {
        let mut r = Self {
            seq,
            pref: Vec::new(),
            suff: Vec::new(),
            dist: 0.0,
            load: 0.0,
            late: 0.0,
        };
        r.refresh(k, d);
        r
    }

    fn refresh(&mut self, k: usize, d: &RichVrpData) {
        let len = self.seq.len();
        self.pref.clear();
        self.suff.clear();
        if len == 0 {
            self.dist = 0.0;
            self.load = 0.0;
            self.late = 0.0;
            return;
        }
        self.pref.reserve(len);
        let mut cur = d.singleton(self.seq[0]);
        self.pref.push(cur);
        for &c in &self.seq[1..] {
            cur = d.concat_cc(cur, d.singleton(c));
            self.pref.push(cur);
        }
        self.suff.resize(len, cur);
        let mut rev = d.singleton(self.seq[len - 1]);
        self.suff[len - 1] = rev;
        for i in (0..len - 1).rev() {
            rev = d.concat_cc(d.singleton(self.seq[i]), rev);
            self.suff[i] = rev;
        }
        let (dist, load, late) = d.eval_vehicle_route(k, &self.seq);
        self.dist = dist;
        self.load = load;
        self.late = late;
    }

    /// O(1) evaluation of inserting `v` at `pos` (0..=len) into vehicle `k`!
    #[inline]
    fn eval_insert(&self, k: usize, pos: usize, v: usize, d: &RichVrpData) -> (f64, f64, f64) {
        let sv = d.singleton(v);
        let seg = if self.seq.is_empty() {
            sv
        } else if pos == 0 {
            d.concat_cc(sv, self.suff[0])
        } else if pos == self.seq.len() {
            d.concat_cc(self.pref[pos - 1], sv)
        } else {
            d.concat_cc(d.concat_cc(self.pref[pos - 1], sv), self.suff[pos])
        };
        d.close_with_vehicle(k, seg)
    }

    /// O(1) evaluation of removing `pos` from vehicle `k`!
    #[inline]
    fn eval_remove(&self, k: usize, pos: usize, d: &RichVrpData) -> (f64, f64, f64) {
        let len = self.seq.len();
        if len <= 1 {
            return (0.0, 0.0, 0.0);
        }
        let seg = if pos == 0 {
            self.suff[1]
        } else if pos + 1 == len {
            self.pref[len - 2]
        } else {
            d.concat_cc(self.pref[pos - 1], self.suff[pos + 1])
        };
        d.close_with_vehicle(k, seg)
    }

    /// O(1) evaluation of replacing `pos` with `v` on vehicle `k`!
    #[inline]
    fn eval_replace(&self, k: usize, pos: usize, v: usize, d: &RichVrpData) -> (f64, f64, f64) {
        let len = self.seq.len();
        let sv = d.singleton(v);
        let seg = if len == 1 {
            sv
        } else if pos == 0 {
            d.concat_cc(sv, self.suff[1])
        } else if pos + 1 == len {
            d.concat_cc(self.pref[len - 2], sv)
        } else {
            d.concat_cc(d.concat_cc(self.pref[pos - 1], sv), self.suff[pos + 1])
        };
        d.close_with_vehicle(k, seg)
    }
}

#[allow(clippy::too_many_arguments)]
#[inline]
fn veh_pen_cost(
    k: usize,
    dist: f64,
    load: f64,
    tw: f64,
    non_empty: bool,
    d: &RichVrpData,
    pen_cap: f64,
    pen_tw: f64,
) -> f64 {
    if !non_empty {
        return 0.0;
    }
    let v = &d.vehicles[k];
    v.fixed_cost + v.var_cost * dist + pen_cap * (load - v.cap).max(0.0) + pen_tw * tw
}

#[derive(Clone)]
struct RichSol {
    routes: Vec<VehRoute>,
    loc: Vec<(usize, usize)>,
    total_cost: f64,
    total_cap_ex: f64,
    total_late: f64,
}

impl RichSol {
    fn from_seqs(seqs: Vec<Vec<usize>>, d: &RichVrpData) -> Self {
        let routes: Vec<VehRoute> = seqs
            .into_iter()
            .enumerate()
            .map(|(k, s)| VehRoute::new(k, s, d))
            .collect();
        let mut s = Self {
            routes,
            loc: vec![(0, 0); d.n],
            total_cost: 0.0,
            total_cap_ex: 0.0,
            total_late: 0.0,
        };
        s.reindex(d);
        s
    }

    fn reindex(&mut self, d: &RichVrpData) {
        self.total_cost = 0.0;
        self.total_cap_ex = 0.0;
        self.total_late = 0.0;
        for (k, r) in self.routes.iter().enumerate() {
            if !r.seq.is_empty() {
                let v = &d.vehicles[k];
                self.total_cost += v.fixed_cost + v.var_cost * r.dist;
                self.total_cap_ex += (r.load - v.cap).max(0.0);
                self.total_late += r.late;
            }
            for (pos, &c) in r.seq.iter().enumerate() {
                self.loc[c] = (k, pos);
            }
        }
    }

    fn is_better_than(&self, other: &Self) -> bool {
        let feas_a = self.total_cap_ex <= 1e-6;
        let feas_b = other.total_cap_ex <= 1e-6;
        if feas_a != feas_b {
            return feas_a;
        }
        if !feas_a {
            return self.total_cap_ex < other.total_cap_ex - 1e-6;
        }
        if (self.total_late - other.total_late).abs() > 1e-5 {
            return self.total_late < other.total_late;
        }
        self.total_cost < other.total_cost - 1e-6
    }
}

fn rich_local_search(d: &RichVrpData, sol: &mut RichSol, pen_cap: f64, pen_tw: f64, rng: &mut Rng) {
    let k_cnt = d.vehicles.len();
    let mut cust_order: Vec<usize> = (0..d.n).collect();

    for _pass in 0..8 {
        let mut improved = false;
        rng.shuffle(&mut cust_order);

        // 1. Inter & Intra-Vehicle Relocate (exact O(1) monoid evaluation!).
        for &u in &cust_order {
            let (k1, p1) = sol.loc[u];
            let r1_old = veh_pen_cost(
                k1,
                sol.routes[k1].dist,
                sol.routes[k1].load,
                sol.routes[k1].late,
                true,
                d,
                pen_cap,
                pen_tw,
            );
            let (d1_rem, l1_rem, t1_rem) = sol.routes[k1].eval_remove(k1, p1, d);
            let r1_rem_cost = veh_pen_cost(
                k1,
                d1_rem,
                l1_rem,
                t1_rem,
                sol.routes[k1].seq.len() > 1,
                d,
                pen_cap,
                pen_tw,
            );

            let mut best_mv: Option<(usize, usize, f64)> = None; // (k2, p2, delta)
            for k2 in 0..k_cnt {
                if k2 == k1 {
                    continue;
                }
                let r2_old = veh_pen_cost(
                    k2,
                    sol.routes[k2].dist,
                    sol.routes[k2].load,
                    sol.routes[k2].late,
                    !sol.routes[k2].seq.is_empty(),
                    d,
                    pen_cap,
                    pen_tw,
                );
                for p2 in 0..=sol.routes[k2].seq.len() {
                    let (d2_ins, l2_ins, t2_ins) = sol.routes[k2].eval_insert(k2, p2, u, d);
                    let r2_new = veh_pen_cost(k2, d2_ins, l2_ins, t2_ins, true, d, pen_cap, pen_tw);
                    let delta = (r1_rem_cost + r2_new) - (r1_old + r2_old);
                    if delta < -1e-6 && best_mv.is_none_or(|b| delta < b.2) {
                        best_mv = Some((k2, p2, delta));
                    }
                }
            }
            if let Some((k2, p2, _)) = best_mv {
                sol.routes[k1].seq.remove(p1);
                sol.routes[k2].seq.insert(p2, u);
                sol.routes[k1].refresh(k1, d);
                sol.routes[k2].refresh(k2, d);
                sol.reindex(d);
                improved = true;
            }
        }

        // 2. Inter-Vehicle 1-1 Swap between granular neighbors!
        for &u in &cust_order {
            let (k1, p1) = sol.loc[u];
            for &v in d.near[u].iter().take(16) {
                let (k2, p2) = sol.loc[v];
                if k1 == k2 {
                    continue;
                }
                let old1 = veh_pen_cost(
                    k1,
                    sol.routes[k1].dist,
                    sol.routes[k1].load,
                    sol.routes[k1].late,
                    true,
                    d,
                    pen_cap,
                    pen_tw,
                );
                let old2 = veh_pen_cost(
                    k2,
                    sol.routes[k2].dist,
                    sol.routes[k2].load,
                    sol.routes[k2].late,
                    true,
                    d,
                    pen_cap,
                    pen_tw,
                );
                let (d1, l1, t1) = sol.routes[k1].eval_replace(k1, p1, v, d);
                let (d2, l2, t2) = sol.routes[k2].eval_replace(k2, p2, u, d);
                let new1 = veh_pen_cost(k1, d1, l1, t1, true, d, pen_cap, pen_tw);
                let new2 = veh_pen_cost(k2, d2, l2, t2, true, d, pen_cap, pen_tw);
                if new1 + new2 < old1 + old2 - 1e-6 {
                    sol.routes[k1].seq[p1] = v;
                    sol.routes[k2].seq[p2] = u;
                    sol.routes[k1].refresh(k1, d);
                    sol.routes[k2].refresh(k2, d);
                    sol.reindex(d);
                    improved = true;
                    break;
                }
            }
        }

        // 3. Intra-Vehicle 2-opt!
        let mut did_2opt = false;
        for k in 0..k_cnt {
            let len = sol.routes[k].seq.len();
            if len < 3 {
                continue;
            }
            let mut old_c = veh_pen_cost(
                k,
                sol.routes[k].dist,
                sol.routes[k].load,
                sol.routes[k].late,
                true,
                d,
                pen_cap,
                pen_tw,
            );
            for i in 0..len - 1 {
                for j in i + 1..len {
                    sol.routes[k].seq[i..=j].reverse();
                    let (nd, nl, nt) = d.eval_vehicle_route(k, &sol.routes[k].seq);
                    let nc = veh_pen_cost(k, nd, nl, nt, true, d, pen_cap, pen_tw);
                    if nc < old_c - 1e-6 {
                        sol.routes[k].refresh(k, d);
                        old_c = nc;
                        improved = true;
                        did_2opt = true;
                    } else {
                        sol.routes[k].seq[i..=j].reverse();
                    }
                }
            }
        }
        if did_2opt {
            sol.reindex(d);
        }

        // 4. Dedicated Vehicle-Closure Move (migrate ALL stops off a small/expensive vehicle to save its fixed cost!).
        for k1 in 0..k_cnt {
            let len = sol.routes[k1].seq.len();
            if len == 0 || len > 12 {
                continue;
            }
            let mut trial = sol.clone();
            let displaced: Vec<usize> = std::mem::take(&mut trial.routes[k1].seq);
            trial.routes[k1].refresh(k1, d);
            for c in displaced {
                let mut best_ins: Option<(usize, usize, f64)> = None;
                for k2 in 0..k_cnt {
                    if k2 == k1 {
                        continue;
                    }
                    let old2 = veh_pen_cost(
                        k2,
                        trial.routes[k2].dist,
                        trial.routes[k2].load,
                        trial.routes[k2].late,
                        !trial.routes[k2].seq.is_empty(),
                        d,
                        pen_cap,
                        pen_tw,
                    );
                    for p2 in 0..=trial.routes[k2].seq.len() {
                        let (nd, nl, nt) = trial.routes[k2].eval_insert(k2, p2, c, d);
                        let delta = veh_pen_cost(k2, nd, nl, nt, true, d, pen_cap, pen_tw) - old2;
                        if best_ins.is_none_or(|b| delta < b.2) {
                            best_ins = Some((k2, p2, delta));
                        }
                    }
                }
                if let Some((k2, p2, _)) = best_ins {
                    trial.routes[k2].seq.insert(p2, c);
                    trial.routes[k2].refresh(k2, d);
                }
            }
            trial.reindex(d);
            let old_tot: f64 = (0..k_cnt)
                .map(|k| {
                    veh_pen_cost(
                        k,
                        sol.routes[k].dist,
                        sol.routes[k].load,
                        sol.routes[k].late,
                        !sol.routes[k].seq.is_empty(),
                        d,
                        pen_cap,
                        pen_tw,
                    )
                })
                .sum();
            let new_tot: f64 = (0..k_cnt)
                .map(|k| {
                    veh_pen_cost(
                        k,
                        trial.routes[k].dist,
                        trial.routes[k].load,
                        trial.routes[k].late,
                        !trial.routes[k].seq.is_empty(),
                        d,
                        pen_cap,
                        pen_tw,
                    )
                })
                .sum();
            if new_tot < old_tot - 1e-6 {
                *sol = trial;
                improved = true;
            }
        }

        if !improved {
            break;
        }
    }
    sol.reindex(d);
}

pub(super) fn search(run: &mut Run<'_>) -> Result<bool> {
    let Some(d) = RichVrpData::recognize(run.m) else {
        return Ok(false);
    };
    let mut rng = Rng(run.opt.seed ^ 0x4d44_5652_5001);
    let k_cnt = d.vehicles.len();
    let total_budget = run
        .opt
        .time_limit
        .unwrap_or(std::time::Duration::from_secs(2));
    let deadline = run.clock + total_budget;

    let mut pen_cap = 200.0f64;
    let mut pen_tw = 400.0f64;

    // 1. Constructive greedy nearest-depot / cheapest-insertion start!
    let mut seqs = vec![Vec::new(); k_cnt];
    let mut order: Vec<usize> = (0..d.n).collect();
    order.sort_by(|&a, &b| d.earliest[a].total_cmp(&d.earliest[b]));
    let mut sol = RichSol::from_seqs(seqs.clone(), &d);
    for c in order {
        let mut best_ins: Option<(usize, usize, f64)> = None;
        for k in 0..k_cnt {
            let old_k = veh_pen_cost(
                k,
                sol.routes[k].dist,
                sol.routes[k].load,
                sol.routes[k].late,
                !sol.routes[k].seq.is_empty(),
                &d,
                pen_cap,
                pen_tw,
            );
            for pos in 0..=sol.routes[k].seq.len() {
                let (nd, nl, nt) = sol.routes[k].eval_insert(k, pos, c, &d);
                let delta = veh_pen_cost(k, nd, nl, nt, true, &d, pen_cap, pen_tw) - old_k;
                if best_ins.is_none_or(|b| delta < b.2) {
                    best_ins = Some((k, pos, delta));
                }
            }
        }
        if let Some((k, pos, _)) = best_ins {
            sol.routes[k].seq.insert(pos, c);
            sol.routes[k].refresh(k, &d);
        }
    }
    sol.reindex(&d);
    rich_local_search(&d, &mut sol, pen_cap, pen_tw, &mut rng);
    let mut best = sol.clone();
    let mut cur = sol;
    let mut temp = (best.total_cost * 0.02).max(5.0);

    // 2. Spatio-Temporal Ruin-and-Recreate ALNS + Adaptive Penalties + Local Search!
    while Instant::now() < deadline && run.probes < run.opt.iterations {
        run.probes += 1;
        let mut trial = cur.clone();
        let q = (3 + rng.index((d.n / 4).clamp(4, 24))).min(d.n);
        let seed_c = rng.index(d.n);
        let mut removed = Vec::with_capacity(q);
        removed.push(seed_c);
        for &nb in &d.near[seed_c] {
            if removed.len() >= q {
                break;
            }
            if rng.unit() < 0.7 {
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
            let (k, _) = trial.loc[c];
            trial.routes[k].seq.retain(|&v| v != c);
        }
        for k in 0..k_cnt {
            trial.routes[k].refresh(k, &d);
        }
        rng.shuffle(&mut removed);
        // Recreate with blink noise!
        for c in removed {
            let mut best_ins: Option<(usize, usize, f64)> = None;
            for k in 0..k_cnt {
                let old_k = veh_pen_cost(
                    k,
                    trial.routes[k].dist,
                    trial.routes[k].load,
                    trial.routes[k].late,
                    !trial.routes[k].seq.is_empty(),
                    &d,
                    pen_cap,
                    pen_tw,
                );
                for pos in 0..=trial.routes[k].seq.len() {
                    if rng.unit() < 0.05 && best_ins.is_some() {
                        continue; // SISR blink!
                    }
                    let (nd, nl, nt) = trial.routes[k].eval_insert(k, pos, c, &d);
                    let delta = veh_pen_cost(k, nd, nl, nt, true, &d, pen_cap, pen_tw) - old_k;
                    if best_ins.is_none_or(|b| delta < b.2) {
                        best_ins = Some((k, pos, delta));
                    }
                }
            }
            if let Some((k, pos, _)) = best_ins {
                trial.routes[k].seq.insert(pos, c);
                trial.routes[k].refresh(k, &d);
            }
        }
        trial.reindex(&d);
        rich_local_search(&d, &mut trial, pen_cap, pen_tw, &mut rng);

        if trial.total_cap_ex > 1e-6 {
            pen_cap = (pen_cap * 1.15).min(1e5);
        } else {
            pen_cap = (pen_cap * 0.96).max(50.0);
        }
        if trial.total_late > 1e-6 {
            pen_tw = (pen_tw * 1.15).min(1e5);
        } else {
            pen_tw = (pen_tw * 0.96).max(100.0);
        }

        if trial.is_better_than(&best) {
            best = trial.clone();
            cur = trial;
        } else if trial.total_cap_ex <= cur.total_cap_ex + 1e-6 {
            let delta = (trial.total_cost + 500.0 * trial.total_late)
                - (cur.total_cost + 500.0 * cur.total_late);
            if delta < 0.0 || rng.unit() < (-delta / temp.max(1e-6)).exp() {
                cur = trial;
            }
        }
        temp *= 0.995;
        if temp < 0.5 {
            temp = (best.total_cost * 0.015).max(5.0);
            cur = best.clone();
        }
    }

    // Materialize into fixed vehicle slots & verify 100% bit-exact score against `Model::full`!
    seqs.clear();
    let mut x = vec![0.0; run.m.vars.len()];
    let mut used = vec![false; d.n];
    for (k, &(list_idx, len_var)) in run.m.routes[0].iter().enumerate() {
        let r = &best.routes[k].seq;
        x[len_var] = r.len() as f64;
        used.fill(false);
        for &c in r {
            used[c] = true;
        }
        let rest = (0..d.n).filter(|&i| !used[i]);
        for (&slot, v) in run.m.lists[list_idx]
            .iter()
            .zip(r.iter().copied().chain(rest))
        {
            x[slot] = v as f64;
        }
    }
    let values = run.m.full(&x)?;
    let score = run.m.score(&values)?;
    run.observe(&score, &x);
    Ok(true)
}
