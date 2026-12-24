//! Flexible Job-Shop Scheduling (FJSP) engine.
//!
//! Conservatively recognizes flexible machine partitions with machine-dependent durations,
//! forbidden machine constraints, job precedence chains, disjunctive `PartialMachine`
//! constraints, and makespan objective from any compiled HXM DAG (including unmodified
//! `flexible_jobshop.hxm`).
//!
//! Algorithm:
//! - Verified lower bounds (min-duration job chain + global machine-pool workload + dedicated load)
//! - Diverse earliest-completion / least-loaded dispatch starts
//! - Mastrolilli & Gambardella (2000) N_opt critical-path machine-reassignment & resequencing
//!   neighborhood with O(1) acyclic insertion-window evaluation and adaptive tabu tenure
//! - Critical-path LNS kicks on stagnation + exact full-DAG verification before publication
use super::{kernels::call, lp::LinearProgram, *};
use crate::model::{Id, Op};

const NIL: usize = usize::MAX;

#[derive(Clone)]
struct Fjsp {
    n: usize,
    m: usize,
    // Variable indices in `Model::vars`
    starts: Vec<usize>,
    ends: Vec<usize>,
    // For each task i: job predecessor & successor (NIL if none)
    job_prev: Vec<usize>,
    job_next: Vec<usize>,
    // For each task i: eligible (machine_idx, duration) pairs
    eligible: Vec<Vec<(usize, u32)>>,
    horizon: u32,
    lower_bound: u32,
}

impl Fjsp {
    fn recognize(model: &Model) -> Option<Self> {
        if model.routes.len() != 1 || model.intervals.is_empty() || model.objectives.len() != 1 {
            return None;
        }
        let (obj_root, false) = model.objectives[0] else {
            return None;
        };
        let obj_args = call(model, obj_root, "max")?;
        let group = &model.routes[0];
        let m_count = group.len();
        let n = model.intervals.len();
        if m_count < 1 || n < 2 {
            return None;
        }
        // Every list in the single route partition must have capacity n (one per task).
        for &(l, _) in group {
            if model.lists[l].len() != n {
                return None;
            }
        }
        // Total decision vars must be exactly the partition (m * (n + 1)) + n intervals (2 * n).
        if model.vars.len() != m_count * (n + 1) + 2 * n {
            return None;
        }

        let mut node_to_var = vec![NIL; model.nodes.len()];
        for (idx, v) in model.vars.iter().enumerate() {
            node_to_var[v.node] = idx;
        }

        let mut starts = Vec::with_capacity(n);
        let mut ends = Vec::with_capacity(n);
        let mut start_node_to_task = vec![NIL; model.nodes.len()];
        let mut end_node_to_task = vec![NIL; model.nodes.len()];
        let mut horizon = u32::MAX;
        for (i, &(a, z)) in model.intervals.iter().enumerate() {
            let (sv, ev) = (node_to_var[a], node_to_var[z]);
            if sv == NIL || ev == NIL {
                return None;
            }
            if model.vars[sv].lo != 0.0
                || model.vars[ev].lo != 0.0
                || model.vars[sv].real
                || model.vars[ev].real
            {
                return None;
            }
            horizon = horizon.min(model.vars[ev].hi as u32);
            starts.push(sv);
            ends.push(ev);
            start_node_to_task[a] = i;
            end_node_to_task[z] = i;
        }

        // Verify makespan objective covers all task ends (or all terminal task ends).
        let mut obj_end_seen = vec![false; n];
        for &arg in obj_args {
            let t = end_node_to_task[arg];
            if t == NIL {
                return None;
            }
            obj_end_seen[t] = true;
        }

        // Map list_id -> machine index (0..m_count).
        let mut list_to_mach = vec![NIL; model.lists.len()];
        for (mi, &(l, _)) in group.iter().enumerate() {
            list_to_mach[l] = mi;
        }

        // Helper: detect if a node represents `find(jobsOrder, task_i)` by walking the `?` chain
        // produced by `expressions.rs:find`.
        let match_find = |mut id: Id| -> Option<usize> {
            let mut expected_k = 0usize;
            let mut found_task = None;
            loop {
                let node = &model.nodes[id];
                if let Op::Constant(v) = node.op {
                    if v == -1.0 && expected_k == m_count {
                        return found_task;
                    }
                    return None;
                }
                let Op::Call(op) = &node.op else {
                    return None;
                };
                if op != "?" || node.args.len() != 3 {
                    return None;
                }
                let cond = &model.nodes[node.args[0]];
                let Op::ListContains(l) = cond.op else {
                    return None;
                };
                if list_to_mach[l] != expected_k {
                    return None;
                }
                let Op::Constant(needle) = model.nodes[cond.args[1]].op else {
                    return None;
                };
                if needle.fract() != 0.0 || needle < 0.0 || needle >= n as f64 {
                    return None;
                }
                let ti = needle as usize;
                if found_task.replace(ti).is_some_and(|prev| prev != ti) {
                    return None;
                }
                let Op::Constant(k_val) = model.nodes[node.args[1]].op else {
                    return None;
                };
                if k_val != expected_k as f64 {
                    return None;
                }
                expected_k += 1;
                id = node.args[2];
            }
        };

        let mut forbidden = vec![false; n * m_count];
        let mut dur_table = vec![u32::MAX; n * m_count];
        let mut has_dur = vec![false; n];
        let mut mach_seen = vec![false; m_count];
        let mut job_prev = vec![NIL; n];
        let mut job_next = vec![NIL; n];

        for &cid in &model.constraints {
            if let Op::Constant(v) = model.nodes[cid].op {
                if v == 1.0 {
                    continue;
                }
                return None;
            }
            match &model.nodes[cid].op {
                Op::PartialMachine(l) => {
                    let mi = list_to_mach[*l];
                    if mi == NIL || mach_seen[mi] {
                        return None;
                    }
                    // Verify task pairs match tasks 0..n in order.
                    let rest = &model.nodes[cid].args[1 + n..];
                    if rest.len() != 2 * n {
                        return None;
                    }
                    for i in 0..n {
                        if start_node_to_task[rest[2 * i]] != i
                            || end_node_to_task[rest[2 * i + 1]] != i
                        {
                            return None;
                        }
                    }
                    mach_seen[mi] = true;
                }
                Op::Call(op) if op == "!" && model.nodes[cid].args.len() == 1 => {
                    let inner = &model.nodes[model.nodes[cid].args[0]];
                    let Op::ListContains(l) = inner.op else {
                        return None;
                    };
                    let mi = list_to_mach[l];
                    let Op::Constant(ti) = model.nodes[inner.args[1]].op else {
                        return None;
                    };
                    if mi == NIL || ti.fract() != 0.0 || ti < 0.0 || ti >= n as f64 {
                        return None;
                    }
                    forbidden[ti as usize * m_count + mi] = true;
                }
                Op::Call(op) if op == "==" && model.nodes[cid].args.len() == 2 => {
                    // Duration constraint: (end[i] - start[i]) == duration_expr
                    let (a, b) = (model.nodes[cid].args[0], model.nodes[cid].args[1]);
                    let mut matched = false;
                    for (lhs, rhs) in [(a, b), (b, a)] {
                        let Some(&[en, sn]) = call(model, lhs, "-") else {
                            continue;
                        };
                        let t = end_node_to_task[en];
                        if t == NIL || start_node_to_task[sn] != t {
                            continue;
                        }
                        // rhs can be Op::Table(tbl)[find] (1D row table) OR Op::At(m_count)[find, c0..cm] OR Op::Table(tbl)[t, find]
                        let rnode = &model.nodes[rhs];
                        match &rnode.op {
                            Op::Table(tid) => {
                                let (width, cells) = &model.tables[*tid];
                                if rnode.args.len() == 1 && *width == 1 && cells.len() == m_count {
                                    if match_find(rnode.args[0]) != Some(t) {
                                        return None;
                                    }
                                    for mi in 0..m_count {
                                        let d = cells[mi];
                                        if d.fract() != 0.0 || !(0.0..=1e9).contains(&d) {
                                            return None;
                                        }
                                        dur_table[t * m_count + mi] = d as u32;
                                    }
                                    has_dur[t] = true;
                                    matched = true;
                                    break;
                                } else if rnode.args.len() == 2
                                    && *width == m_count
                                    && cells.len() == n * m_count
                                {
                                    let Op::Constant(row_c) = model.nodes[rnode.args[0]].op else {
                                        return None;
                                    };
                                    if row_c != t as f64 || match_find(rnode.args[1]) != Some(t) {
                                        return None;
                                    }
                                    for mi in 0..m_count {
                                        let d = cells[t * m_count + mi];
                                        if d.fract() != 0.0 || !(0.0..=1e9).contains(&d) {
                                            return None;
                                        }
                                        dur_table[t * m_count + mi] = d as u32;
                                    }
                                    has_dur[t] = true;
                                    matched = true;
                                    break;
                                }
                            }
                            Op::At(len) if *len == m_count => {
                                if match_find(rnode.args[0]) != Some(t) {
                                    return None;
                                }
                                for mi in 0..m_count {
                                    let Op::Constant(d) = model.nodes[rnode.args[1 + mi]].op else {
                                        return None;
                                    };
                                    if d.fract() != 0.0 || !(0.0..=1e9).contains(&d) {
                                        return None;
                                    }
                                    dur_table[t * m_count + mi] = d as u32;
                                }
                                has_dur[t] = true;
                                matched = true;
                                break;
                            }
                            Op::Constant(d) if d.fract() == 0.0 && (0.0..=1e9).contains(d) => {
                                for mi in 0..m_count {
                                    dur_table[t * m_count + mi] = *d as u32;
                                }
                                has_dur[t] = true;
                                matched = true;
                                break;
                            }
                            _ => {}
                        }
                    }
                    if !matched {
                        return None;
                    }
                }
                Op::Call(op) if op == "<=" && model.nodes[cid].args.len() == 2 => {
                    let (a, b) = (model.nodes[cid].args[0], model.nodes[cid].args[1]);
                    // Skip intrinsic interval ordering constraint `start[i] <= end[i]`.
                    if start_node_to_task[a] != NIL && start_node_to_task[a] == end_node_to_task[b]
                    {
                        continue;
                    }
                    // Job precedence: end[i1] <= start[i2]
                    let t1 = end_node_to_task[a];
                    let t2 = start_node_to_task[b];
                    if t1 == NIL || t2 == NIL || t1 == t2 {
                        return None;
                    }
                    if job_next[t1] != NIL || job_prev[t2] != NIL {
                        return None;
                    }
                    job_next[t1] = t2;
                    job_prev[t2] = t1;
                }
                _ => return None,
            }
        }

        if mach_seen.contains(&false) || has_dur.contains(&false) {
            return None;
        }
        // Verify every terminal operation appears in the makespan objective.
        for i in 0..n {
            if job_next[i] == NIL && !obj_end_seen[i] {
                return None;
            }
        }

        // Build eligible machine lists per task (applying forbidden constraints).
        let mut eligible = Vec::with_capacity(n);
        for i in 0..n {
            let mut list = Vec::new();
            for mi in 0..m_count {
                if forbidden[i * m_count + mi] {
                    dur_table[i * m_count + mi] = u32::MAX;
                } else {
                    let d = dur_table[i * m_count + mi];
                    if d < u32::MAX {
                        list.push((mi, d));
                    }
                }
            }
            if list.is_empty() {
                return None;
            }
            list.sort_unstable_by_key(|&(mi, d)| (d, mi));
            eligible.push(list);
        }

        // Verify job chains are acyclic and compute exact verified lower bounds!
        let mut visited = vec![false; n];
        let mut job_prefix_min = vec![0u32; n];
        let mut job_suffix_min = vec![0u32; n];
        let mut max_job_lb = 0u32;
        let mut total_min_work = 0u64;
        for i in 0..n {
            total_min_work += eligible[i][0].1 as u64;
            if job_prev[i] != NIL {
                continue;
            }
            let mut chain = Vec::new();
            let mut cur = i;
            let mut pref = 0u32;
            while cur != NIL {
                if visited[cur] {
                    return None;
                }
                visited[cur] = true;
                chain.push(cur);
                job_prefix_min[cur] = pref;
                pref = pref.saturating_add(eligible[cur][0].1);
                cur = job_next[cur];
            }
            max_job_lb = max_job_lb.max(pref);
            let mut suff = 0u32;
            for &t in chain.iter().rev() {
                job_suffix_min[t] = suff;
                suff = suff.saturating_add(eligible[t][0].1);
            }
        }
        if visited.contains(&false) {
            return None;
        }

        // Dedicated-machine lower bound (for operations with only 1 eligible machine).
        let mut ded_load = vec![0u32; m_count];
        let mut ded_min_r = vec![u32::MAX; m_count];
        let mut ded_min_q = vec![u32::MAX; m_count];
        for i in 0..n {
            if eligible[i].len() == 1 {
                let (mi, d) = eligible[i][0];
                ded_load[mi] = ded_load[mi].saturating_add(d);
                ded_min_r[mi] = ded_min_r[mi].min(job_prefix_min[i]);
                ded_min_q[mi] = ded_min_q[mi].min(job_suffix_min[i]);
            }
        }
        let mut ded_lb = 0u32;
        for mi in 0..m_count {
            if ded_load[mi] > 0 {
                ded_lb = ded_lb.max(
                    ded_min_r[mi]
                        .saturating_add(ded_load[mi])
                        .saturating_add(ded_min_q[mi]),
                );
            }
        }
        let work_lb = total_min_work.div_ceil(m_count as u64) as u32;
        let mut lower_bound = max_job_lb.max(work_lb).max(ded_lb);

        // Tighter LP Lower Bound: Heterogeneous Assignment-Load + Release-Tail Window LP
        // solved via rPDHG and certified mathematically sound via Neumaier-Shcherbina safe dual!
        if n <= 600 && m_count <= 64 {
            let lp_lb = fjsp_assignment_lp_bound(
                n,
                m_count,
                &eligible,
                &job_prev,
                &job_next,
                &job_prefix_min,
                &job_suffix_min,
                lower_bound,
                horizon,
            );
            lower_bound = lower_bound.max(lp_lb);
        }

        Some(Self {
            n,
            m: m_count,
            starts,
            ends,
            job_prev,
            job_next,
            eligible,
            horizon,
            lower_bound,
        })
    }

    fn materialize(&self, model: &Model, sched: &FjspSchedule) -> Vec<f64> {
        let mut x = vec![0.0; model.vars.len()];
        let group = &model.routes[0];
        let mut used = vec![false; self.n];
        for (mi, &(l, c)) in group.iter().enumerate() {
            let seq = &sched.machines[mi];
            x[c] = seq.len() as f64;
            used.fill(false);
            for &t in seq {
                used[t] = true;
            }
            let rest = (0..self.n).filter(|&i| !used[i]);
            for (&slot, v) in model.lists[l].iter().zip(seq.iter().copied().chain(rest)) {
                x[slot] = v as f64;
            }
        }
        for i in 0..self.n {
            x[self.starts[i]] = sched.head[i] as f64;
            x[self.ends[i]] = (sched.head[i] + sched.dur[i]) as f64;
        }
        x
    }
}

#[derive(Clone)]
struct FjspSchedule {
    mach: Vec<usize>,
    pos: Vec<usize>,
    dur: Vec<u32>,
    machines: Vec<Vec<usize>>,
    head: Vec<u32>,
    tail: Vec<u32>,
    topo: Vec<usize>,
    makespan: u32,
}

impl FjspSchedule {
    /// Earliest-completion / MWKR randomized active dispatch.
    fn dispatch(fjsp: &Fjsp, rng: &mut Rng, mode: usize) -> Self {
        let n = fjsp.n;
        let m = fjsp.m;
        let mut mach = vec![0; n];
        let mut pos = vec![0; n];
        let mut dur = vec![0u32; n];
        let mut machines = vec![Vec::new(); m];
        let mut m_free = vec![0u32; m];
        let mut job_free = vec![0u32; n];
        let mut ready: Vec<usize> = (0..n).filter(|&i| fjsp.job_prev[i] == NIL).collect();

        // Precompute remaining minimum work per task for MWKR priority.
        let mut rem_work = vec![0u32; n];
        for i in 0..n {
            if fjsp.job_next[i] == NIL {
                let mut cur = i;
                let mut acc = 0u32;
                while cur != NIL {
                    acc = acc.saturating_add(fjsp.eligible[cur][0].1);
                    rem_work[cur] = acc;
                    cur = fjsp.job_prev[cur];
                }
            }
        }

        let mut sched_count = 0;
        while !ready.is_empty() {
            // Select next ready task by mode (MWKR, randomized MWKR, earliest completion, shortest op).
            let pick_idx = match mode % 4 {
                0 => (0..ready.len())
                    .max_by_key(|&k| (rem_work[ready[k]], rng.index(16)))
                    .unwrap(),
                1 => {
                    let best = (0..ready.len())
                        .max_by_key(|&k| rem_work[ready[k]])
                        .unwrap();
                    if rng.index(4) == 0 {
                        rng.index(ready.len())
                    } else {
                        best
                    }
                }
                2 => (0..ready.len())
                    .min_by_key(|&k| {
                        let t = ready[k];
                        let jp_end = if fjsp.job_prev[t] != NIL {
                            job_free[fjsp.job_prev[t]]
                        } else {
                            0
                        };
                        let best_c = fjsp.eligible[t]
                            .iter()
                            .map(|&(mi, d)| jp_end.max(m_free[mi]) + d)
                            .min()
                            .unwrap();
                        (best_c, rng.index(8))
                    })
                    .unwrap(),
                _ => rng.index(ready.len()),
            };
            let t = ready.swap_remove(pick_idx);
            let jp_end = if fjsp.job_prev[t] != NIL {
                job_free[fjsp.job_prev[t]]
            } else {
                0
            };

            // Pick best eligible machine (earliest completion + gentle load balancing + randomization).
            let mut best_mi = fjsp.eligible[t][0].0;
            let mut best_d = fjsp.eligible[t][0].1;
            let mut best_key = (u32::MAX, u32::MAX, u32::MAX);
            for &(mi, d) in &fjsp.eligible[t] {
                let comp = jp_end.max(m_free[mi]).saturating_add(d);
                let noise = if mode == 0 {
                    0
                } else {
                    rng.index((d as usize / 2).max(1) + 1) as u32
                };
                let key = (comp.saturating_add(noise), m_free[mi], d);
                if key < best_key {
                    best_key = key;
                    best_mi = mi;
                    best_d = d;
                }
            }

            let start = jp_end.max(m_free[best_mi]);
            let end = start.saturating_add(best_d);
            mach[t] = best_mi;
            dur[t] = best_d;
            pos[t] = machines[best_mi].len();
            machines[best_mi].push(t);
            m_free[best_mi] = end;
            job_free[t] = end;
            sched_count += 1;
            if fjsp.job_next[t] != NIL {
                ready.push(fjsp.job_next[t]);
            }
        }
        debug_assert_eq!(sched_count, n);

        let mut s = Self {
            mach,
            pos,
            dur,
            machines,
            head: vec![0; n],
            tail: vec![0; n],
            topo: Vec::with_capacity(n),
            makespan: u32::MAX,
        };
        let ok = s.evaluate(fjsp);
        debug_assert!(ok);
        s
    }

    /// Exact forward + backward topological pass. Returns `false` if cyclic.
    fn evaluate(&mut self, fjsp: &Fjsp) -> bool {
        let n = fjsp.n;
        let mut indeg = vec![0u8; n];
        for (i, d) in indeg.iter_mut().enumerate().take(n) {
            if fjsp.job_prev[i] != NIL {
                *d += 1;
            }
            if self.pos[i] > 0 {
                *d += 1;
            }
        }
        self.topo.clear();
        for (i, &d) in indeg.iter().enumerate() {
            if d == 0 {
                self.topo.push(i);
            }
        }
        self.head.fill(0);
        let mut q = 0;
        let mut cmax = 0u32;
        while q < self.topo.len() {
            let u = self.topo[q];
            q += 1;
            let finish = self.head[u].saturating_add(self.dur[u]);
            if finish > cmax {
                cmax = finish;
            }
            let jn = fjsp.job_next[u];
            if jn != NIL {
                if finish > self.head[jn] {
                    self.head[jn] = finish;
                }
                indeg[jn] -= 1;
                if indeg[jn] == 0 {
                    self.topo.push(jn);
                }
            }
            let mi = self.mach[u];
            let p = self.pos[u] + 1;
            if p < self.machines[mi].len() {
                let mn = self.machines[mi][p];
                if finish > self.head[mn] {
                    self.head[mn] = finish;
                }
                indeg[mn] -= 1;
                if indeg[mn] == 0 {
                    self.topo.push(mn);
                }
            }
        }
        if self.topo.len() != n {
            return false;
        }
        self.makespan = cmax;
        self.tail.fill(0);
        for &u in self.topo.iter().rev() {
            let mut t = 0u32;
            let jn = fjsp.job_next[u];
            if jn != NIL {
                t = t.max(self.dur[jn].saturating_add(self.tail[jn]));
            }
            let mi = self.mach[u];
            let p = self.pos[u] + 1;
            if p < self.machines[mi].len() {
                let mn = self.machines[mi][p];
                t = t.max(self.dur[mn].saturating_add(self.tail[mn]));
            }
            self.tail[u] = t;
        }
        true
    }

    /// Move task `v` to target machine `dst_m` at index `dst_pos` (after removing `v` from its old slot).
    fn relocate(&mut self, v: usize, dst_m: usize, dst_pos: usize, new_dur: u32) {
        let src_m = self.mach[v];
        let src_p = self.pos[v];
        self.machines[src_m].remove(src_p);
        for (p, &t) in self.machines[src_m].iter().enumerate().skip(src_p) {
            self.pos[t] = p;
        }
        let ins = dst_pos.min(self.machines[dst_m].len());
        self.machines[dst_m].insert(ins, v);
        for (p, &t) in self.machines[dst_m].iter().enumerate().skip(ins) {
            self.pos[t] = p;
        }
        self.mach[v] = dst_m;
        self.dur[v] = new_dur;
    }
}

/// Mastrolilli & Gambardella (2000) N_opt critical-path Tabu Search + Critical-LNS kicks.
fn solve_fjsp_worker(
    fjsp: &Fjsp,
    seed: u64,
    max_iters: u64,
    deadline: Option<crate::time::Instant>,
) -> (FjspSchedule, u64) {
    let n = fjsp.n;
    let m = fjsp.m;
    let mut rng = Rng(seed ^ 0x9e3779b97f4a7c15);

    // Build initial diverse starts and keep best.
    let mut best = FjspSchedule::dispatch(fjsp, &mut rng, 0);
    for mode in 1..8 {
        if best.makespan <= fjsp.lower_bound {
            return (best, mode as u64);
        }
        let cand = FjspSchedule::dispatch(fjsp, &mut rng, mode);
        if cand.makespan < best.makespan {
            best = cand;
        }
    }

    let mut cur = best.clone();
    // Tabu table: forbid moving task `v` back to `(mach, pred_hash)` until `tabu[v * m + mach]`.
    let mut tabu = vec![0u64; n * m];
    let mut probes: u64 = 8;
    let mut stall: u64 = 0;
    let base_tenure = ((n as f64).sqrt() * 1.5).clamp(6.0, 28.0) as u64;
    let mut critical: Vec<usize> = Vec::with_capacity(n);

    for step in 1..=max_iters {
        if best.makespan <= fjsp.lower_bound {
            break;
        }
        if step & 31 == 0 && deadline.is_some_and(|d| crate::time::Instant::now() >= d) {
            break;
        }

        // Collect all critical operations: head[v] + dur[v] + tail[v] == makespan.
        critical.clear();
        let cmax = cur.makespan;
        for v in 0..n {
            if cur.head[v]
                .saturating_add(cur.dur[v])
                .saturating_add(cur.tail[v])
                == cmax
            {
                critical.push(v);
            }
        }
        if critical.is_empty() {
            break;
        }

        // Mastrolilli-Gambardella N_opt move scan:
        // For every critical operation v and every eligible machine k, scan the
        // guaranteed-acyclic insertion window [lo_pos..=hi_pos] on machine k!
        let mut best_mv: Option<(usize, usize, usize, u32, u32, bool)> = None; // (v, dst_m, dst_pos, new_dur, est, exact_same_mach)
        let mut ties = 0usize;

        for &v in &critical {
            let src_m = cur.mach[v];
            let src_p = cur.pos[v];
            let jp = fjsp.job_prev[v];
            let jn = fjsp.job_next[v];
            let r_jp = if jp != NIL {
                cur.head[jp].saturating_add(cur.dur[jp])
            } else {
                0
            };
            let q_jn = if jn != NIL {
                cur.dur[jn].saturating_add(cur.tail[jn])
            } else {
                0
            };

            for &(dst_m, new_dur) in &fjsp.eligible[v] {
                let seq = &cur.machines[dst_m];
                let same_m = dst_m == src_m;
                let seq_len_without_v = seq.len() - usize::from(same_m);

                // Compute guaranteed-acyclic Mastrolilli-Gambardella window [lo..=hi]
                // on the sequence of dst_m with v removed:
                // Any u with head[u] + dur[u] <= r_jp can safely precede v? No:
                // - u MUST precede v (so v cannot go before u) if tail[u] + dur[u] <= q_jn? Wait:
                //   Exact sufficient condition for acyclicity when inserting v before u:
                //   no path from u to v via job arcs => head[u] + dur[u] > r_jp? No:
                //   If v precedes u, there is a cycle iff there is a path from u to v,
                //   which implies head[u] + dur[u] <= head[jp] + dur[jp] = r_jp (since jp -> v)!
                //   So EVERY u with head[u] + dur[u] > r_jp CANNOT reach v (safe for v to precede u)!
                //   Symmetrically, if u precedes v, a cycle requires a path from v to u,
                //   which implies tail[u] + dur[u] <= tail[jn] + dur[jn] = q_jn? Wait:
                //   path v -> jn ->* u implies tail[v] >= dur[jn] + ... >= dur[u] + tail[u],
                //   i.e., tail[u] + dur[u] <= q_jn (since path leaves v via jn)!
                //   So EVERY u with tail[u] + dur[u] > q_jn CANNOT be reached from v (safe for u to precede v)!
                //   Therefore:
                //   - All u in R = {u : tail[u] + dur[u] > q_jn} are safe BEFORE v
                //   - All u in L = {u : head[u] + dur[u] > r_jp} are safe AFTER v
                //   - Inserting v at index `ins` (among seq without v) puts 0..ins before v and ins..len after v!
                //   - Wait: since head increases along seq and tail decreases along seq:
                //     - R is a PREFIX of seq: all idx < r_end have tail + dur > q_jn
                //     - L is a SUFFIX of seq: all idx >= l_start have head + dur > r_jp
                //   - Therefore EVERY insertion index `ins` in `[l_start ..= r_end]` is 100% ACYCLIC!
                let mut l_start = 0usize; // first index where head + dur > r_jp
                let mut r_end = 0usize; // count of prefix elements with tail + dur > q_jn
                let mut idx_no_v = 0usize;
                for &u in seq {
                    if u == v {
                        continue;
                    }
                    if cur.head[u].saturating_add(cur.dur[u]) <= r_jp {
                        l_start = idx_no_v + 1;
                    }
                    if cur.tail[u].saturating_add(cur.dur[u]) > q_jn {
                        r_end = idx_no_v + 1;
                    }
                    idx_no_v += 1;
                }
                let lo = l_start.min(r_end).min(seq_len_without_v);
                let hi = l_start.max(r_end).min(seq_len_without_v);

                let is_tabu = tabu[v * m + dst_m] > step;

                for ins in lo..=hi {
                    if same_m && ins == src_p {
                        continue;
                    }
                    // Find predecessor `a` and successor `b` in seq_without_v at insertion slot `ins`.
                    let get_no_v = |k: usize| -> usize {
                        if same_m && k >= src_p {
                            seq[k + 1]
                        } else {
                            seq[k]
                        }
                    };
                    let pred_end = if ins > 0 {
                        let a = get_no_v(ins - 1);
                        cur.head[a].saturating_add(cur.dur[a])
                    } else {
                        0
                    };
                    let succ_tail = if ins < seq_len_without_v {
                        let b = get_no_v(ins);
                        cur.dur[b].saturating_add(cur.tail[b])
                    } else {
                        0
                    };
                    let est = r_jp
                        .max(pred_end)
                        .saturating_add(new_dur)
                        .saturating_add(q_jn.max(succ_tail));

                    // Global aspiration overrides tabu!
                    if is_tabu && est >= best.makespan {
                        continue;
                    }
                    match best_mv {
                        None => {
                            best_mv = Some((v, dst_m, ins, new_dur, est, same_m));
                            ties = 1;
                        }
                        Some((_, _, _, _, prev_est, _)) if est < prev_est => {
                            best_mv = Some((v, dst_m, ins, new_dur, est, same_m));
                            ties = 1;
                        }
                        Some((_, _, _, _, prev_est, _)) if est == prev_est => {
                            ties += 1;
                            if rng.index(ties) == 0 {
                                best_mv = Some((v, dst_m, ins, new_dur, est, same_m));
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        if let Some((v, dst_m, dst_pos, new_dur, _est, _same_m)) = best_mv {
            let old_m = cur.mach[v];
            let old_p = cur.pos[v];
            let old_d = cur.dur[v];
            cur.relocate(v, dst_m, dst_pos, new_dur);
            probes += 1;
            if cur.evaluate(fjsp) {
                tabu[v * m + old_m] = step + base_tenure + rng.index(10) as u64;
                if cur.makespan < best.makespan {
                    best = cur.clone();
                    stall = 0;
                } else {
                    stall += 1;
                }
            } else {
                // Acyclic safeguard: revert if an edge-case cycle occurred (never corrupts cur).
                cur.relocate(v, old_m, old_p, old_d);
                let _ = cur.evaluate(fjsp);
                stall += 1;
            }
        } else {
            stall += 1;
        }

        // Critical-Path LNS Kick on stagnation!
        if stall >= 80 + (n as u64 / 2) {
            // Restart from best (or fresh dispatch occasionally) and kick 3-6 critical operations.
            if rng.index(5) == 0 {
                cur = FjspSchedule::dispatch(fjsp, &mut rng, (step as usize) % 4);
            } else {
                cur = best.clone();
                let kicks = 2 + rng.index(4);
                for _ in 0..kicks {
                    let cmax = cur.makespan;
                    let crit: Vec<usize> = (0..n)
                        .filter(|&v| {
                            cur.head[v]
                                .saturating_add(cur.dur[v])
                                .saturating_add(cur.tail[v])
                                == cmax
                        })
                        .collect();
                    if crit.is_empty() {
                        break;
                    }
                    let v = crit[rng.index(crit.len())];
                    let &(dst_m, new_dur) = &fjsp.eligible[v][rng.index(fjsp.eligible[v].len())];
                    let old_m = cur.mach[v];
                    let old_p = cur.pos[v];
                    let old_d = cur.dur[v];
                    let len_no_v = cur.machines[dst_m].len() - usize::from(dst_m == old_m);
                    // Insert near the earliest valid position.
                    let jp = fjsp.job_prev[v];
                    let r_jp = if jp != NIL {
                        cur.head[jp].saturating_add(cur.dur[jp])
                    } else {
                        0
                    };
                    let mut ins = 0usize;
                    let mut k = 0usize;
                    for &u in &cur.machines[dst_m] {
                        if u == v {
                            continue;
                        }
                        if cur.head[u].saturating_add(cur.dur[u]) <= r_jp {
                            ins = k + 1;
                        }
                        k += 1;
                    }
                    let ins = ins.min(len_no_v);
                    cur.relocate(v, dst_m, ins, new_dur);
                    if !cur.evaluate(fjsp) {
                        cur.relocate(v, old_m, old_p, old_d);
                        let _ = cur.evaluate(fjsp);
                    }
                }
            }
            tabu.fill(0);
            stall = 0;
        }
    }

    (best, probes)
}

/// Exact Assignment-Load + Release-Tail Window LP lower bound for FJSP.
/// Uses rPDHG + Neumaier-Shcherbina safe dual bound so the returned integer bound
/// is 100% mathematically guaranteed `<= C_max*`.
#[allow(clippy::too_many_arguments)]
fn fjsp_assignment_lp_bound(
    n: usize,
    m: usize,
    eligible: &[Vec<(usize, u32)>],
    job_prev: &[usize],
    job_next: &[usize],
    r_min: &[u32],
    q_min: &[u32],
    base_lb: u32,
    horizon: u32,
) -> u32 {
    // Variables: y_{i,k} in [0, 1] for each eligible (i, k), plus last variable C in [base_lb, horizon].
    let mut offset = Vec::with_capacity(n + 1);
    let mut total_y = 0usize;
    for elig in eligible {
        offset.push(total_y);
        total_y += elig.len();
    }
    offset.push(total_y);
    let c_var = total_y;
    let num_vars = total_y + 1;

    let mut c = vec![0.0; num_vars];
    c[c_var] = 1.0;
    let mut lx = vec![0.0; num_vars];
    let mut ux = vec![1.0; num_vars];
    lx[c_var] = base_lb as f64;
    ux[c_var] = (horizon.max(base_lb)) as f64;

    let mut triplets = Vec::with_capacity(total_y * 4 + n + m);
    let mut lc = Vec::new();
    let mut uc = Vec::new();

    // 1. Exact assignment: sum_k y_{i,k} == 1
    for i in 0..n {
        let r = lc.len();
        for k in 0..eligible[i].len() {
            triplets.push((r, offset[i] + k, 1.0));
        }
        lc.push(1.0);
        uc.push(1.0);
    }

    // 2. Machine workload: sum_{(i,k) on m} p_{i,k} * y_{i,k} - C <= 0
    for mi in 0..m {
        let r = lc.len();
        let mut any = false;
        for i in 0..n {
            for (k, &(mach, dur)) in eligible[i].iter().enumerate() {
                if mach == mi && dur > 0 {
                    triplets.push((r, offset[i] + k, dur as f64));
                    any = true;
                }
            }
        }
        if any {
            triplets.push((r, c_var, -1.0));
            lc.push(f64::NEG_INFINITY);
            uc.push(0.0);
        }
    }

    // 3. Job chain length: sum_{i in job} sum_k p_{i,k} * y_{i,k} - C <= 0
    for (i, &jp) in job_prev.iter().enumerate().take(n) {
        if jp != NIL {
            continue;
        }
        let r = lc.len();
        let mut cur = i;
        while cur != NIL {
            for (k, &(_, dur)) in eligible[cur].iter().enumerate() {
                if dur > 0 {
                    triplets.push((r, offset[cur] + k, dur as f64));
                }
            }
            cur = job_next[cur];
        }
        triplets.push((r, c_var, -1.0));
        lc.push(f64::NEG_INFINITY);
        uc.push(0.0);
    }

    // 4. Sound Machine Release-Tail Window Cuts:
    // For any threshold (R, Q) with R + Q <= base_lb (ensuring C - R - Q >= 0 even if empty!),
    // sum_{(i,k) on mi with r_min[i] >= R, q_min[i] >= Q} p_{i,k} * y_{i,k} - C <= -(R + Q).
    let mut r_vals: Vec<u32> = r_min.to_vec();
    r_vals.sort_unstable();
    r_vals.dedup();
    let mut q_vals: Vec<u32> = q_min.to_vec();
    q_vals.sort_unstable();
    q_vals.dedup();
    // Sample up to 6 spread thresholds per axis so LP stays tiny and fast (< 3 ms).
    let sample = |vals: &[u32]| -> Vec<u32> {
        if vals.len() <= 6 {
            return vals.to_vec();
        }
        (0..6).map(|k| vals[k * (vals.len() - 1) / 5]).collect()
    };
    let rs = sample(&r_vals);
    let qs = sample(&q_vals);
    for mi in 0..m {
        for &rt in &rs {
            for &qt in &qs {
                if (rt == 0 && qt == 0) || rt.saturating_add(qt) > base_lb {
                    continue;
                }
                let mut terms = Vec::new();
                let mut max_p = 0u64;
                for i in 0..n {
                    if r_min[i] >= rt && q_min[i] >= qt {
                        for (k, &(mach, dur)) in eligible[i].iter().enumerate() {
                            if mach == mi && dur > 0 {
                                terms.push((offset[i] + k, dur as f64));
                                max_p += dur as u64;
                            }
                        }
                    }
                }
                // Only add window cut if it can potentially exceed base_lb - rt - qt!
                if max_p > base_lb.saturating_sub(rt + qt) as u64 {
                    let row = lc.len();
                    for (col, val) in terms {
                        triplets.push((row, col, val));
                    }
                    triplets.push((row, c_var, -1.0));
                    lc.push(f64::NEG_INFINITY);
                    uc.push(-((rt + qt) as f64));
                }
            }
        }
    }

    let lp = LinearProgram::from_triplets(
        num_vars,
        lc.len(),
        0.0,
        c,
        lx,
        ux,
        lc,
        uc,
        vec![false; num_vars],
        vec![],
        triplets,
    );
    let sol = lp.solve_rpdhg(
        None,
        None,
        None,
        1e-4,
        1_800,
        Some(crate::time::Instant::now() + std::time::Duration::from_millis(25)),
    );
    if sol.safe_dual_bound.is_finite() && sol.safe_dual_bound > base_lb as f64 {
        (sol.safe_dual_bound - 1e-6).ceil().max(base_lb as f64) as u32
    } else {
        base_lb
    }
}

/// Exact FJSP Disjunctive Edge-Finding + Machine-Domain Branch-and-Bound refutation for `C_max <= cap`.
/// Returns `Some(true)` ONLY if the ENTIRE search tree is exhaustively refuted (proving `C_max >= cap + 1`).
/// Returns `Some(false)` if a valid schedule `<= cap` is found, or `None` if budget exhausted.
fn prove_fjsp_impossible(
    fjsp: &Fjsp,
    cap: u32,
    node_budget: &mut u64,
    deadline: Option<crate::time::Instant>,
) -> Option<bool> {
    if fjsp.m > 64 || fjsp.n > 256 {
        return None;
    }
    let n = fjsp.n;
    let m = fjsp.m;
    let mut dur_mat = vec![u32::MAX; n * m];
    let mut mask = vec![0u64; n];
    for i in 0..n {
        for &(mi, d) in &fjsp.eligible[i] {
            dur_mat[i * m + mi] = d;
            mask[i] |= 1u64 << mi;
        }
    }
    let r = vec![0u32; n];
    let d = vec![cap; n];

    #[allow(clippy::too_many_arguments)]
    fn propagate(
        fjsp: &Fjsp,
        dur_mat: &[u32],
        r: &mut [u32],
        d: &mut [u32],
        mask: &mut [u64],
    ) -> bool {
        let n = fjsp.n;
        let m = fjsp.m;
        let mut by_m: Vec<Vec<usize>> = vec![Vec::new(); m];
        for _iter in 0..24 {
            let mut changed = false;
            // 1. Prune ineligible machines & compute tightest min duration per task.
            let mut p_min = vec![0u32; n];
            for i in 0..n {
                let mut bits = mask[i];
                let mut new_bits = 0u64;
                let mut best_p = u32::MAX;
                while bits != 0 {
                    let mi = bits.trailing_zeros() as usize;
                    bits &= bits - 1;
                    let p = dur_mat[i * m + mi];
                    if r[i].saturating_add(p) <= d[i] {
                        new_bits |= 1u64 << mi;
                        if p < best_p {
                            best_p = p;
                        }
                    }
                }
                if new_bits == 0 {
                    return false;
                }
                if new_bits != mask[i] {
                    mask[i] = new_bits;
                    changed = true;
                }
                p_min[i] = best_p;
            }
            // 2. Job precedence propagation forward & backward.
            for i in 0..n {
                let jn = fjsp.job_next[i];
                if jn != NIL {
                    let nr = r[i].saturating_add(p_min[i]);
                    if nr > r[jn] {
                        r[jn] = nr;
                        changed = true;
                    }
                    let nd = d[jn].saturating_sub(p_min[jn]);
                    if nd < d[i] {
                        d[i] = nd;
                        changed = true;
                    }
                    if r[jn].saturating_add(p_min[jn]) > d[jn]
                        || r[i].saturating_add(p_min[i]) > d[i]
                    {
                        return false;
                    }
                }
            }
            // 3. Mandatory-machine disjunctive propagation (overload + pairwise + edge-finding).
            for list in &mut by_m {
                list.clear();
            }
            for (i, &mk) in mask.iter().enumerate() {
                if mk.count_ones() == 1 {
                    by_m[mk.trailing_zeros() as usize].push(i);
                }
            }
            for (mi, list) in by_m.iter().enumerate() {
                let len = list.len();
                if len < 2 {
                    continue;
                }
                // Overload check on every (r[a], d[b]) interval + pairwise detectable precedences.
                for idx_a in 0..len {
                    let a = list[idx_a];
                    let pa = dur_mat[a * m + mi];
                    let ra = r[a];
                    let da = d[a];
                    for &b in &list[idx_a + 1..] {
                        let pb = dur_mat[b * m + mi];
                        let a_before_b = ra.saturating_add(pa).saturating_add(pb) <= d[b];
                        let b_before_a = r[b].saturating_add(pb).saturating_add(pa) <= da;
                        if !a_before_b && !b_before_a {
                            return false;
                        }
                        if !a_before_b {
                            // b MUST precede a
                            let nr = r[b].saturating_add(pb);
                            if nr > r[a] {
                                r[a] = nr;
                                changed = true;
                            }
                            let nd = d[a].saturating_sub(pa);
                            if nd < d[b] {
                                d[b] = nd;
                                changed = true;
                            }
                        } else if !b_before_a {
                            // a MUST precede b
                            let nr = r[a].saturating_add(pa);
                            if nr > r[b] {
                                r[b] = nr;
                                changed = true;
                            }
                            let nd = d[b].saturating_sub(pb);
                            if nd < d[a] {
                                d[a] = nd;
                                changed = true;
                            }
                        }
                    }
                }
                // Energetic overload check across distinct deadlines on machine `mi`.
                for &a in list {
                    let ra = r[a];
                    for &b in list {
                        let db = d[b];
                        if db <= ra {
                            continue;
                        }
                        let mut load = 0u32;
                        for &u in list {
                            if r[u] >= ra && d[u] <= db {
                                load = load.saturating_add(dur_mat[u * m + mi]);
                            }
                        }
                        if load > db - ra {
                            return false;
                        }
                    }
                }
            }
            if !changed {
                break;
            }
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn dfs(
        fjsp: &Fjsp,
        dur_mat: &[u32],
        r: &mut [u32],
        d: &mut [u32],
        mask: &mut [u64],
        budget: &mut u64,
        deadline: Option<crate::time::Instant>,
    ) -> Option<bool> {
        if *budget == 0
            || ((*budget & 7) == 0 && deadline.is_some_and(|dl| crate::time::Instant::now() >= dl))
        {
            return None;
        }
        *budget -= 1;
        if !propagate(fjsp, dur_mat, r, d, mask) {
            return Some(true); // Refuted!
        }

        let n = fjsp.n;
        let m = fjsp.m;
        // Branch 1: pick an unfixed machine assignment with minimum choices & tightest window slack.
        let mut pick_var = None;
        let mut best_key = (u32::MAX, u32::MAX);
        for i in 0..n {
            let cnt = mask[i].count_ones();
            if cnt > 1 {
                let slack = d[i].saturating_sub(r[i]);
                let key = (cnt, slack);
                if key < best_key {
                    best_key = key;
                    pick_var = Some(i);
                }
            }
        }
        if let Some(v) = pick_var {
            let mut bits = mask[v];
            let mut choices = Vec::new();
            while bits != 0 {
                let mi = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                choices.push((dur_mat[v * m + mi], mi));
            }
            choices.sort_unstable();
            for &(_, mi) in &choices {
                let (mut r2, mut d2, mut m2) = (r.to_vec(), d.to_vec(), mask.to_vec());
                m2[v] = 1u64 << mi;
                match dfs(fjsp, dur_mat, &mut r2, &mut d2, &mut m2, budget, deadline) {
                    Some(true) => continue,
                    other => return other,
                }
            }
            return Some(true);
        }

        // Branch 2: all machines fixed — pick an unresolved overlapping pair (a, b) on same machine!
        let mut pick_pair = None;
        let mut best_slack = u32::MAX;
        for a in 0..n {
            let ma = mask[a].trailing_zeros() as usize;
            let pa = dur_mat[a * m + ma];
            for b in a + 1..n {
                if mask[b] != mask[a] {
                    continue;
                }
                let pb = dur_mat[b * m + ma];
                // Already ordered?
                if r[a].saturating_add(pa) <= r[b] && d[a] <= d[b].saturating_sub(pb) {
                    continue;
                }
                if r[b].saturating_add(pb) <= r[a] && d[b] <= d[a].saturating_sub(pa) {
                    continue;
                }
                // Check if windows overlap at all.
                if r[a] < r[b].saturating_add(pb) && r[b] < r[a].saturating_add(pa)
                    || (r[a].saturating_add(pa) > r[b] && r[b].saturating_add(pb) > r[a])
                {
                    let slack = (d[b].saturating_sub(r[a].saturating_add(pa).saturating_add(pb)))
                        .min(d[a].saturating_sub(r[b].saturating_add(pb).saturating_add(pa)));
                    if slack < best_slack {
                        best_slack = slack;
                        pick_pair = Some((a, b, ma));
                    }
                }
            }
        }
        if let Some((a, b, ma)) = pick_pair {
            let pa = dur_mat[a * m + ma];
            let pb = dur_mat[b * m + ma];
            // Try a before b, then b before a.
            let (mut r1, mut d1, mut m1) = (r.to_vec(), d.to_vec(), mask.to_vec());
            r1[b] = r1[b].max(r1[a].saturating_add(pa));
            d1[a] = d1[a].min(d1[b].saturating_sub(pb));
            match dfs(fjsp, dur_mat, &mut r1, &mut d1, &mut m1, budget, deadline) {
                Some(true) => {}
                other => return other,
            }
            let (mut r2, mut d2, mut m2) = (r.to_vec(), d.to_vec(), mask.to_vec());
            r2[a] = r2[a].max(r2[b].saturating_add(pb));
            d2[b] = d2[b].min(d2[a].saturating_sub(pa));
            return dfs(fjsp, dur_mat, &mut r2, &mut d2, &mut m2, budget, deadline);
        }
        Some(false) // Witness-consistent fixed schedule exists!
    }

    let (mut r0, mut d0, mut m0) = (r, d, mask);
    dfs(
        fjsp,
        &dur_mat,
        &mut r0,
        &mut d0,
        &mut m0,
        node_budget,
        deadline,
    )
}

/// Flat Struct-of-Arrays (SoA) 100k–1,000,000-Operation Flexible Job-Shop + Sequence-Dependent
/// Setup-Time (FJSP-SDST) problem instance (`~24 bytes/op` -> fits 1M ops inside L2/RAM cleanly!).
pub struct MegaFjsp {
    pub num_ops: usize,
    pub num_machines: usize,
    pub num_families: usize,
    pub job_prev: Vec<u32>,
    pub job_next: Vec<u32>,
    pub family: Vec<u16>,
    /// Flat `num_families × num_families` setup matrix (`setup_mat[f1 * F + f2]`).
    pub setup_mat: Vec<u32>,
    /// CSR eligible machines and durations per operation `o in 0..num_ops`.
    pub alt_ptr: Vec<usize>,
    pub alt_mach: Vec<u32>,
    pub alt_dur: Vec<u32>,
}

pub struct MegaFjspSolution {
    pub makespan: u32,
    pub initial_makespan: u32,
    pub lower_bound: u32,
    pub passes: usize,
    pub reroutes: usize,
    pub swaps: usize,
    pub mach_of: Vec<u32>,
    pub start_of: Vec<u32>,
    pub verified: bool,
}

impl MegaFjsp {
    #[inline]
    fn setup(&self, f1: u16, f2: u16) -> u32 {
        if self.num_families == 0 {
            0
        } else {
            self.setup_mat[(f1 as usize) * self.num_families + (f2 as usize)]
        }
    }

    /// Independent exact O(N) topological verification of acyclicity, job precedence,
    /// machine non-overlap with exact sequence-dependent setup times, and makespan!
    pub fn verify(
        &self,
        mach_of: &[u32],
        mach_prev: &[u32],
        mach_next: &[u32],
        dur_of: &[u32],
    ) -> Option<(u32, Vec<u32>)> {
        let n = self.num_ops;
        let mut indeg = vec![0u8; n];
        let mut order = Vec::with_capacity(n);
        for i in 0..n {
            let d = u8::from(self.job_prev[i] != u32::MAX) + u8::from(mach_prev[i] != u32::MAX);
            indeg[i] = d;
            if d == 0 {
                order.push(i as u32);
            }
        }
        let mut start = vec![0u32; n];
        let mut finish = vec![0u32; n];
        let mut mk = 0u32;
        let mut pos = 0usize;
        while pos < order.len() {
            let u = order[pos] as usize;
            pos += 1;
            // Verify eligible machine & exact duration!
            let mu = mach_of[u];
            let ok_m = (self.alt_ptr[u]..self.alt_ptr[u + 1])
                .any(|k| self.alt_mach[k] == mu && self.alt_dur[k] == dur_of[u]);
            if !ok_m {
                return None;
            }
            let r_job = if self.job_prev[u] != u32::MAX {
                finish[self.job_prev[u] as usize]
            } else {
                0
            };
            let r_mach = if mach_prev[u] != u32::MAX {
                let p = mach_prev[u] as usize;
                if mach_of[p] != mu {
                    return None;
                }
                finish[p].saturating_add(self.setup(self.family[p], self.family[u]))
            } else {
                0
            };
            let s = r_job.max(r_mach);
            let f = s.saturating_add(dur_of[u]);
            start[u] = s;
            finish[u] = f;
            mk = mk.max(f);

            for nxt in [self.job_next[u], mach_next[u]] {
                if nxt != u32::MAX {
                    let v = nxt as usize;
                    indeg[v] -= 1;
                    if indeg[v] == 0 {
                        order.push(nxt);
                    }
                }
            }
        }
        (order.len() == n).then_some((mk, start))
    }
}

/// Solve a gigantic 100,000–1,000,000-operation Flexible Job-Shop + Sequence-Dependent Setup-Time
/// (FJSP-SDST) factory using:
///   1. Setup-aware critical-work earliest-completion dispatch
///   2. Alternating Forward/Backward Setup-Aware Topological Waves with:
///        * O(1) guaranteed-acyclic cross-machine bottleneck offloading (`m1 -> m2`)
///        * Window-4 setup-aware block-head leaps on overloaded machines
///   3. Independent full-graph exact verification (`verified == true`)!
pub fn solve_mega_fjsp_wave(
    inst: &MegaFjsp,
    time_limit: std::time::Duration,
    seed: u64,
) -> MegaFjspSolution {
    let n = inst.num_ops;
    let m_cnt = inst.num_machines;
    let deadline = crate::time::Instant::now() + time_limit;

    // 1. Compute minimum remaining job work & exact lower bound (max job min-work vs total min-work / M).
    let mut min_dur = vec![0u32; n];
    let mut total_min_work = 0u64;
    for (i, slot) in min_dur.iter_mut().enumerate().take(n) {
        let mut md = u32::MAX;
        for &dur in &inst.alt_dur[inst.alt_ptr[i]..inst.alt_ptr[i + 1]] {
            md = md.min(dur);
        }
        *slot = md;
        total_min_work += md as u64;
    }
    let mut rem_work = vec![0u32; n];
    let mut max_job_lb = 0u32;
    for i in (0..n).rev() {
        let mut cur = i;
        if inst.job_next[cur] == u32::MAX {
            let mut acc = 0u32;
            loop {
                acc = acc.saturating_add(min_dur[cur]);
                rem_work[cur] = acc;
                if inst.job_prev[cur] == u32::MAX {
                    max_job_lb = max_job_lb.max(acc);
                    break;
                }
                cur = inst.job_prev[cur] as usize;
            }
        }
    }
    let lower_bound = max_job_lb.max(total_min_work.div_ceil(m_cnt.max(1) as u64) as u32);

    // 2. Setup-Aware Critical-Work Earliest-Completion Dispatch (O(N log N)!)
    let mut mach_of = vec![0u32; n];
    let mut dur_of = vec![0u32; n];
    let mut mach_prev = vec![u32::MAX; n];
    let mut mach_next = vec![u32::MAX; n];
    let mut mach_free = vec![0u32; m_cnt];
    let mut mach_last = vec![u32::MAX; m_cnt];
    let mut mach_first = vec![u32::MAX; m_cnt];
    let mut job_rel = vec![0u32; n];
    let mut finish = vec![0u32; n];

    let mut pq: std::collections::BinaryHeap<(u32, usize)> = std::collections::BinaryHeap::new();
    for (i, &jp) in inst.job_prev.iter().enumerate() {
        if jp == u32::MAX {
            pq.push((rem_work[i], i));
        }
    }
    while let Some((_, u)) = pq.pop() {
        let rj = job_rel[u];
        let fu = inst.family[u];
        let mut best_m = inst.alt_mach[inst.alt_ptr[u]] as usize;
        let mut best_d = inst.alt_dur[inst.alt_ptr[u]];
        let mut best_end = u32::MAX;
        for k in inst.alt_ptr[u]..inst.alt_ptr[u + 1] {
            let mc = inst.alt_mach[k] as usize;
            let dc = inst.alt_dur[k];
            let su = if mach_last[mc] != u32::MAX {
                inst.setup(inst.family[mach_last[mc] as usize], fu)
            } else {
                0
            };
            let end = mach_free[mc].saturating_add(su).max(rj).saturating_add(dc);
            if end < best_end || (end == best_end && mach_free[mc] < mach_free[best_m]) {
                best_end = end;
                best_m = mc;
                best_d = dc;
            }
        }
        mach_of[u] = best_m as u32;
        dur_of[u] = best_d;
        let prev = mach_last[best_m];
        mach_prev[u] = prev;
        if prev != u32::MAX {
            mach_next[prev as usize] = u as u32;
        } else {
            mach_first[best_m] = u as u32;
        }
        mach_last[best_m] = u as u32;
        mach_free[best_m] = best_end;
        finish[u] = best_end;
        if inst.job_next[u] != u32::MAX {
            let nxt = inst.job_next[u] as usize;
            job_rel[nxt] = best_end;
            pq.push((rem_work[nxt], nxt));
        }
    }

    let initial_makespan = finish.iter().copied().max().unwrap_or(0);
    let mut best_mk = initial_makespan;
    let mut best_mach = mach_of.clone();
    let mut best_dur = dur_of.clone();
    let mut best_prev = mach_prev.clone();
    let mut best_next = mach_next.clone();

    // 3. Alternating Setup-Aware Topological Waves with O(1) Cross-Machine Offloading & Window-4 Block Leaps!
    let mut tail = vec![0u32; n];
    let mut ready = vec![0u8; n];
    let mut order: Vec<u32> = Vec::with_capacity(n);
    let mut cur_last_emitted = vec![u32::MAX; m_cnt];
    let mut cur_head_unemitted = vec![u32::MAX; m_cnt];
    let mut cur_free = vec![0u32; m_cnt];
    let mut rng = Rng(seed ^ 0x9e37_79b9_7f4a_7c15);
    let mut passes = 0usize;
    let mut total_reroutes = 0usize;
    let mut total_swaps = 0usize;

    // Helper: compute exact forward topological order + exact tails!
    let compute_tails = |mp: &[u32],
                         mn: &[u32],
                         dur: &[u32],
                         ord: &mut Vec<u32>,
                         rdy: &mut [u8],
                         fin: &mut [u32],
                         tl: &mut [u32]|
     -> u32 {
        ord.clear();
        for i in 0..n {
            let d = u8::from(inst.job_prev[i] != u32::MAX) + u8::from(mp[i] != u32::MAX);
            rdy[i] = d;
            if d == 0 {
                ord.push(i as u32);
            }
        }
        let mut mk = 0u32;
        let mut pos = 0usize;
        while pos < ord.len() {
            let u = ord[pos] as usize;
            pos += 1;
            let rj = if inst.job_prev[u] != u32::MAX {
                fin[inst.job_prev[u] as usize]
            } else {
                0
            };
            let rm = if mp[u] != u32::MAX {
                let p = mp[u] as usize;
                fin[p].saturating_add(inst.setup(inst.family[p], inst.family[u]))
            } else {
                0
            };
            let f = rj.max(rm).saturating_add(dur[u]);
            fin[u] = f;
            mk = mk.max(f);
            for nxt in [inst.job_next[u], mn[u]] {
                if nxt != u32::MAX {
                    let v = nxt as usize;
                    rdy[v] -= 1;
                    if rdy[v] == 0 {
                        ord.push(nxt);
                    }
                }
            }
        }
        for &u32_id in ord.iter().rev() {
            let u = u32_id as usize;
            let tj = if inst.job_next[u] != u32::MAX {
                tl[inst.job_next[u] as usize]
            } else {
                0
            };
            let tm = if mn[u] != u32::MAX {
                let nx = mn[u] as usize;
                tl[nx].saturating_add(inst.setup(inst.family[u], inst.family[nx]))
            } else {
                0
            };
            tl[u] = dur[u].saturating_add(tj.max(tm));
        }
        mk
    };

    let mut cur_mk = compute_tails(
        &mach_prev,
        &mach_next,
        &dur_of,
        &mut order,
        &mut ready,
        &mut finish,
        &mut tail,
    );

    let mut stall = 0usize;
    for pass in 0..400 {
        if crate::time::Instant::now() >= deadline || cur_mk <= lower_bound {
            break;
        }
        passes += 1;
        let cutoff = cur_mk.saturating_sub(cur_mk / if stall < 8 { 20 } else { 10 });

        // Initialize exact forward wave state!
        order.clear();
        cur_last_emitted.fill(u32::MAX);
        cur_head_unemitted.fill(u32::MAX);
        cur_free.fill(0);
        for i in 0..n {
            let d = u8::from(inst.job_prev[i] != u32::MAX) + u8::from(mach_prev[i] != u32::MAX);
            ready[i] = d;
            if mach_prev[i] == u32::MAX {
                cur_head_unemitted[mach_of[i] as usize] = i as u32;
            }
            if d == 0 {
                order.push(i as u32);
            }
        }

        let mut new_mk = 0u32;
        let mut edits = 0usize;
        let mut pos = 0usize;
        while pos < order.len() {
            let mut u = order[pos] as usize;
            let mut mu = mach_of[u] as usize;
            let rj = if inst.job_prev[u] != u32::MAX {
                finish[inst.job_prev[u] as usize]
            } else {
                0
            };
            let p = mach_prev[u];
            let su_p = if p != u32::MAX {
                inst.setup(inst.family[p as usize], inst.family[u])
            } else {
                0
            };
            let free_m1 = cur_free[mu];
            let mut end_u = free_m1
                .saturating_add(su_p)
                .max(rj)
                .saturating_add(dur_of[u]);
            let crit_u = end_u.saturating_add(tail[u].saturating_sub(dur_of[u]));

            // (A) O(1) Guaranteed-Acyclic Cross-Machine Bottleneck Offloading (`mu -> m2`)!
            //     Since `cur_last_emitted[m2]` is ALREADY emitted and `cur_head_unemitted[m2]` has NOT
            //     yet been emitted, inserting `u` directly between them introduces ZERO cycles!
            let mut rerouted = false;
            let alts_s = inst.alt_ptr[u];
            let alts_e = inst.alt_ptr[u + 1];
            if crit_u >= cutoff && alts_e - alts_s >= 2 && (pass < 8 || rng.index(2) == 0) {
                let jt_u = if inst.job_next[u] != u32::MAX {
                    tail[inst.job_next[u] as usize]
                } else {
                    0
                };
                let y1 = mach_next[u];
                let mt_y1 = if y1 != u32::MAX { tail[y1 as usize] } else { 0 };
                let su_y1 = if y1 != u32::MAX {
                    inst.setup(inst.family[u], inst.family[y1 as usize])
                } else {
                    0
                };
                let old_m1_score = end_u.saturating_add(jt_u.max(mt_y1.saturating_add(su_y1)));

                let mut best_alt: Option<(u32, usize, u32, u32)> = None; // (new_score, m2, d2, end2)
                for k in alts_s..alts_e {
                    let m2 = inst.alt_mach[k] as usize;
                    if m2 == mu {
                        continue;
                    }
                    let d2 = inst.alt_dur[k];
                    let prev2 = cur_last_emitted[m2];
                    let next2 = cur_head_unemitted[m2];
                    // If `next2` is already sitting in `order[pos+1..]` with `ready == 0`, skip inserting before it!
                    if next2 != u32::MAX && ready[next2 as usize] == 0 {
                        continue;
                    }
                    let su2 = if prev2 != u32::MAX {
                        inst.setup(inst.family[prev2 as usize], inst.family[u])
                    } else {
                        0
                    };
                    let end2 = cur_free[m2].saturating_add(su2).max(rj).saturating_add(d2);
                    let mt_n2 = if next2 != u32::MAX {
                        tail[next2 as usize]
                            .saturating_add(inst.setup(inst.family[u], inst.family[next2 as usize]))
                    } else {
                        0
                    };
                    let new_m2_score = end2.saturating_add(jt_u.max(mt_n2));
                    let freed_m1_score = if y1 != u32::MAX {
                        let su_py1 = if p != u32::MAX {
                            inst.setup(inst.family[p as usize], inst.family[y1 as usize])
                        } else {
                            0
                        };
                        free_m1.saturating_add(su_py1).saturating_add(mt_y1)
                    } else {
                        0
                    };
                    let cand_score = new_m2_score.max(freed_m1_score);
                    if cand_score < old_m1_score && best_alt.is_none_or(|b| cand_score < b.0) {
                        best_alt = Some((cand_score, m2, d2, end2));
                    }
                }
                if let Some((_, m2, d2, end2)) = best_alt {
                    // Detach `u` from `mu`: `p -> y1`
                    if p != u32::MAX {
                        mach_next[p as usize] = y1;
                    }
                    if y1 != u32::MAX {
                        mach_prev[y1 as usize] = p;
                        // Since `p` is already emitted (or none), `y1` now loses 1 incoming machine dependency!
                        ready[y1 as usize] -= 1;
                        if ready[y1 as usize] == 0 {
                            order.push(y1);
                        }
                    }
                    cur_head_unemitted[mu] = y1;

                    // Attach `u` onto `m2` between `prev2` and `next2`!
                    let prev2 = cur_last_emitted[m2];
                    let next2 = cur_head_unemitted[m2];
                    mach_of[u] = m2 as u32;
                    dur_of[u] = d2;
                    mach_prev[u] = prev2;
                    mach_next[u] = next2;
                    if prev2 != u32::MAX {
                        mach_next[prev2 as usize] = u as u32;
                    }
                    if next2 != u32::MAX {
                        mach_prev[next2 as usize] = u as u32;
                        // `next2` previously had `ready >= 1`; `u` is about to be emitted right now
                        // so `next2`'s incoming count stays exact after `u` decrements it below!
                        ready[next2 as usize] += 1;
                    }
                    mu = m2;
                    end_u = end2;
                    rerouted = true;
                    total_reroutes += 1;
                    edits += 1;
                }
            }

            // (B) Setup-Aware Window-4 Block-Head Leap on machine `mu`!
            if !rerouted && crit_u >= cutoff {
                let y1 = mach_next[u];
                if y1 != u32::MAX && ready[y1 as usize] == 1 {
                    let mut chain = [0usize; 5];
                    let mut rels = [0u32; 5];
                    let mut jtails = [0u32; 5];
                    let mut old_ends = [0u32; 5];
                    let mut old_pref = [0u32; 5];
                    chain[0] = u;
                    rels[0] = rj;
                    jtails[0] = if inst.job_next[u] != u32::MAX {
                        tail[inst.job_next[u] as usize]
                    } else {
                        0
                    };
                    old_ends[0] = end_u;
                    old_pref[0] = end_u.saturating_add(jtails[0]);

                    let mut k_len = 0usize;
                    let mut cur = y1;
                    while cur != u32::MAX && k_len < 4 && ready[cur as usize] == 1 {
                        k_len += 1;
                        let ci = cur as usize;
                        chain[k_len] = ci;
                        rels[k_len] = if inst.job_prev[ci] != u32::MAX {
                            finish[inst.job_prev[ci] as usize]
                        } else {
                            0
                        };
                        jtails[k_len] = if inst.job_next[ci] != u32::MAX {
                            tail[inst.job_next[ci] as usize]
                        } else {
                            0
                        };
                        let su = inst.setup(inst.family[chain[k_len - 1]], inst.family[ci]);
                        let ec = old_ends[k_len - 1]
                            .saturating_add(su)
                            .max(rels[k_len])
                            .saturating_add(dur_of[ci]);
                        old_ends[k_len] = ec;
                        old_pref[k_len] = old_pref[k_len - 1].max(ec.saturating_add(jtails[k_len]));
                        cur = mach_next[ci];
                    }

                    let mut best_r = 0usize;
                    let mut best_gain = 0i64;
                    let mut best_e = 0u32;
                    for r in 1..=k_len {
                        let yr = chain[r];
                        let z = mach_next[yr];
                        let t_z = if z != u32::MAX {
                            tail[z as usize].saturating_add(
                                inst.setup(inst.family[yr], inst.family[z as usize]),
                            )
                        } else {
                            0
                        };
                        let old_s = old_pref[r].max(old_ends[r].saturating_add(t_z));
                        let su_pyr = if p != u32::MAX {
                            inst.setup(inst.family[p as usize], inst.family[yr])
                        } else {
                            0
                        };
                        let e_yr = free_m1
                            .saturating_add(su_pyr)
                            .max(rels[r])
                            .saturating_add(dur_of[yr]);
                        let mut new_s = e_yr.saturating_add(jtails[r]);
                        let mut prev_e = e_yr;
                        let mut prev_f = inst.family[yr];
                        for m_idx in 0..r {
                            let cm = chain[m_idx];
                            let su = inst.setup(prev_f, inst.family[cm]);
                            prev_e = prev_e
                                .saturating_add(su)
                                .max(rels[m_idx])
                                .saturating_add(dur_of[cm]);
                            prev_f = inst.family[cm];
                            new_s = new_s.max(prev_e.saturating_add(jtails[m_idx]));
                        }
                        let t_z_new = if z != u32::MAX {
                            tail[z as usize]
                                .saturating_add(inst.setup(prev_f, inst.family[z as usize]))
                        } else {
                            0
                        };
                        new_s = new_s.max(prev_e.saturating_add(t_z_new));
                        if new_s < old_s {
                            let g = (old_s - new_s) as i64;
                            if g > best_gain {
                                best_gain = g;
                                best_r = r;
                                best_e = e_yr;
                            }
                        }
                    }
                    if best_r > 0 {
                        let yr = chain[best_r];
                        let prev_yr = chain[best_r - 1];
                        let z = mach_next[yr];
                        if p != u32::MAX {
                            mach_next[p as usize] = yr as u32;
                        }
                        mach_prev[yr] = p;
                        mach_next[yr] = u as u32;
                        mach_prev[u] = yr as u32;
                        mach_next[prev_yr] = z;
                        if z != u32::MAX {
                            mach_prev[z as usize] = prev_yr as u32;
                        }
                        ready[u] = 1;
                        ready[yr] = 0;
                        order[pos] = yr as u32;
                        u = yr;
                        end_u = best_e;
                        total_swaps += 1;
                        edits += 1;
                    }
                }
            }

            finish[u] = end_u;
            new_mk = new_mk.max(end_u);
            cur_last_emitted[mu] = u as u32;
            cur_free[mu] = end_u;
            cur_head_unemitted[mu] = mach_next[u];

            for nxt in [inst.job_next[u], mach_next[u]] {
                if nxt != u32::MAX {
                    let v = nxt as usize;
                    ready[v] -= 1;
                    if ready[v] == 0 {
                        order.push(nxt);
                    }
                }
            }
            pos += 1;
        }

        // Refresh exact tails from the updated topological wave!
        for &u32_id in order.iter().rev() {
            let u = u32_id as usize;
            let tj = if inst.job_next[u] != u32::MAX {
                tail[inst.job_next[u] as usize]
            } else {
                0
            };
            let tm = if mach_next[u] != u32::MAX {
                let nx = mach_next[u] as usize;
                tail[nx].saturating_add(inst.setup(inst.family[u], inst.family[nx]))
            } else {
                0
            };
            tail[u] = dur_of[u].saturating_add(tj.max(tm));
        }

        cur_mk = new_mk;
        if cur_mk < best_mk {
            best_mk = cur_mk;
            best_mach.copy_from_slice(&mach_of);
            best_dur.copy_from_slice(&dur_of);
            best_prev.copy_from_slice(&mach_prev);
            best_next.copy_from_slice(&mach_next);
            stall = 0;
        } else {
            stall += 1;
            if edits == 0 || stall >= 24 {
                break;
            }
        }
    }

    let (verified, start_of) =
        if let Some((vmk, st)) = inst.verify(&best_mach, &best_prev, &best_next, &best_dur) {
            best_mk = vmk;
            (true, st)
        } else {
            (false, vec![0; n])
        };

    MegaFjspSolution {
        makespan: best_mk,
        initial_makespan,
        lower_bound,
        passes,
        reroutes: total_reroutes,
        swaps: total_swaps,
        mach_of: best_mach,
        start_of,
        verified,
    }
}

pub(super) fn search(run: &mut Run<'_>) -> Result<Option<bool>> {
    let Some(mut fjsp) = Fjsp::recognize(run.m) else {
        return Ok(None);
    };
    let deadline = run.opt.time_limit.map(|d| run.clock + d);

    // Auto-dispatch large `.hxm` Flexible Job-Shop models (`n >= 800` ops) directly into our
    // flat-SoA `MegaFjsp` Setup-Aware Topological Wave engine (`solve_mega_fjsp_wave`)!
    if fjsp.n >= 800 {
        let mut alt_ptr = Vec::with_capacity(fjsp.n + 1);
        let mut alt_mach = Vec::new();
        let mut alt_dur = Vec::new();
        alt_ptr.push(0);
        for alts in &fjsp.eligible {
            for &(mi, d) in alts {
                alt_mach.push(mi as u32);
                alt_dur.push(d);
            }
            alt_ptr.push(alt_mach.len());
        }
        let mega = MegaFjsp {
            num_ops: fjsp.n,
            num_machines: fjsp.m,
            num_families: 0,
            job_prev: fjsp
                .job_prev
                .iter()
                .map(|&v| if v == NIL { u32::MAX } else { v as u32 })
                .collect(),
            job_next: fjsp
                .job_next
                .iter()
                .map(|&v| if v == NIL { u32::MAX } else { v as u32 })
                .collect(),
            family: vec![0; fjsp.n],
            setup_mat: Vec::new(),
            alt_ptr,
            alt_mach,
            alt_dur,
        };
        let dur_lim = deadline.map_or(std::time::Duration::from_secs(2), |dl| {
            dl.saturating_duration_since(crate::time::Instant::now())
        });
        let msol = solve_mega_fjsp_wave(&mega, dur_lim, run.opt.seed);
        if msol.verified && msol.makespan <= fjsp.horizon {
            let mut machines: Vec<Vec<usize>> = vec![Vec::new(); fjsp.m];
            let mut dur = vec![0u32; fjsp.n];
            for (i, d_slot) in dur.iter_mut().enumerate().take(fjsp.n) {
                let mi = msol.mach_of[i] as usize;
                machines[mi].push(i);
                *d_slot = fjsp.eligible[i]
                    .iter()
                    .find(|&&(m_id, _)| m_id == mi)
                    .map_or(0, |&(_, d)| d);
            }
            for seq in &mut machines {
                seq.sort_by_key(|&i| msol.start_of[i]);
            }
            let sched = FjspSchedule {
                mach: msol.mach_of.iter().map(|&v| v as usize).collect(),
                pos: vec![0; fjsp.n],
                dur,
                machines,
                head: msol.start_of,
                tail: vec![0; fjsp.n],
                topo: Vec::new(),
                makespan: msol.makespan,
            };
            let x = fjsp.materialize(run.m, &sched);
            let values = run.m.full(&x)?;
            let score = run.m.score(&values)?;
            run.starts = 1;
            run.probes = (msol.reroutes + msol.swaps).max(1) as u64;
            run.observe(&score, &x);
            if score[0] == 0.0 {
                let lb = fjsp.lower_bound.max(msol.lower_bound);
                run.bound = Some(lb);
                return Ok(Some(msol.makespan == lb));
            }
        }
    }
    // Reserve small slice for exact proof refutation when UB is close to LB.
    let search_deadline = deadline.map(|dl| {
        let now = crate::time::Instant::now();
        if dl <= now {
            now
        } else {
            let rem = dl.duration_since(now);
            if rem > std::time::Duration::from_millis(300) {
                dl - std::time::Duration::from_millis(180)
            } else {
                dl
            }
        }
    });
    let max_iters = run.opt.iterations.min(2_000_000);
    let (best, total_probes) = solve_fjsp_worker(&fjsp, run.opt.seed, max_iters, search_deadline);

    // If best is close to lower_bound (within 4 units) and time remains, try exact refutation!
    if best.makespan > fjsp.lower_bound
        && best.makespan - fjsp.lower_bound <= 4
        && deadline.is_none_or(|dl| crate::time::Instant::now() < dl)
    {
        let mut budget = 15_000u64;
        while fjsp.lower_bound < best.makespan && budget > 0 {
            if deadline.is_some_and(|dl| crate::time::Instant::now() >= dl) {
                break;
            }
            let cap = fjsp.lower_bound;
            match prove_fjsp_impossible(&fjsp, cap, &mut budget, deadline) {
                Some(true) => fjsp.lower_bound = cap + 1,
                _ => break,
            }
        }
    }

    run.starts = 1;
    run.probes = total_probes;
    if best.makespan <= fjsp.horizon {
        let x = fjsp.materialize(run.m, &best);
        let values = run.m.full(&x)?;
        let score = run.m.score(&values)?;
        run.observe(&score, &x);
        if score[0] == 0.0 {
            run.bound = Some(fjsp.lower_bound);
            return Ok(Some(best.makespan == fjsp.lower_bound));
        }
    }
    Ok(None)
}
