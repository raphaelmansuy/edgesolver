//! Resource-Constrained Project Scheduling Problem (RCPSP) engine.
//!
//! Conservatively recognizes fixed-duration interval models with DAG precedences,
//! `Op::Cumulative` renewable resource constraints, and makespan minimization
//! (including unmodified Hexaly `rcpsp.hxm`).
//!
//! Algorithm:
//! - Exact lower bounds: CPM critical path + global energetic resource load +
//!   release-tail energetic window cuts (Baptiste, Le Pape & Nuijten)
//! - Serial & Parallel Schedule Generation Schemes (SSGS / PSGS) with classic
//!   priority rules (LFT, LST, MTS, GRPW)
//! - Li & Willis (1992) Forward-Backward Improvement (Double Justification FBI)
//! - Hartmann (1998) precedence-preserving two-point crossover GA + critical-chain LNS
//! - Exact Time-Tabling + Energetic Branch-and-Bound refutation for optimality certification
use super::{kernels::call, *};
use crate::model::Op;

const NIL: usize = usize::MAX;

struct Rcpsp {
    n: usize,
    r: usize,
    starts: Vec<usize>,
    ends: Vec<usize>,
    dur: Vec<u32>,
    cap: Vec<u32>,
    /// req[task * r + res]
    req: Vec<u32>,
    succ: Vec<Vec<usize>>,
    pred: Vec<Vec<usize>>,
    es: Vec<u32>,   // CPM earliest start
    tail: Vec<u32>, // CPM minimum work strictly after completion
    horizon: u32,
    lower_bound: u32,
}

impl Rcpsp {
    fn recognize(m: &Model) -> Option<Self> {
        let n = m.intervals.len();
        if n < 2 || !m.lists.is_empty() || !m.routes.is_empty() || m.objectives.len() != 1 {
            return None;
        }
        if m.vars.len() != 2 * n {
            return None;
        }
        let (obj_root, false) = m.objectives[0] else {
            return None;
        };
        let obj_args = call(m, obj_root, "max")?;

        let mut node_to_var = vec![NIL; m.nodes.len()];
        for (idx, v) in m.vars.iter().enumerate() {
            node_to_var[v.node] = idx;
        }
        let mut starts = Vec::with_capacity(n);
        let mut ends = Vec::with_capacity(n);
        let mut start_to_task = vec![NIL; m.nodes.len()];
        let mut end_to_task = vec![NIL; m.nodes.len()];
        let mut horizon = u32::MAX;
        for (i, &(a, z)) in m.intervals.iter().enumerate() {
            let (sv, ev) = (node_to_var[a], node_to_var[z]);
            if sv == NIL
                || ev == NIL
                || m.vars[sv].real
                || m.vars[ev].real
                || m.vars[sv].lo != 0.0
                || m.vars[ev].lo != 0.0
            {
                return None;
            }
            horizon = horizon.min(m.vars[ev].hi as u32);
            starts.push(sv);
            ends.push(ev);
            start_to_task[a] = i;
            end_to_task[z] = i;
        }

        let mut obj_seen = vec![false; n];
        for &arg in obj_args {
            let t = end_to_task[arg];
            if t == NIL {
                return None;
            }
            obj_seen[t] = true;
        }

        let mut dur = vec![None; n];
        let mut succ = vec![Vec::new(); n];
        let mut pred = vec![Vec::new(); n];
        let mut cap = Vec::new();
        let mut res_weights: Vec<Vec<u32>> = Vec::new();

        for &cid in &m.constraints {
            if let Op::Constant(v) = m.nodes[cid].op {
                if v == 1.0 {
                    continue;
                }
                return None;
            }
            match &m.nodes[cid].op {
                Op::Cumulative(c_val, weights) => {
                    if c_val.fract() != 0.0
                        || *c_val < 0.0
                        || *c_val > 1e9
                        || weights.len() != n
                        || m.nodes[cid].args.len() != 2 * n
                    {
                        return None;
                    }
                    let mut w_row = vec![0u32; n];
                    for (k, &w) in weights.iter().enumerate() {
                        let a = m.nodes[cid].args[2 * k];
                        let z = m.nodes[cid].args[2 * k + 1];
                        let t = start_to_task[a];
                        if t == NIL
                            || end_to_task[z] != t
                            || w.fract() != 0.0
                            || !(0.0..=1e9).contains(&w)
                        {
                            return None;
                        }
                        w_row[t] = w as u32;
                    }
                    cap.push(*c_val as u32);
                    res_weights.push(w_row);
                }
                Op::Call(op) if op == "==" && m.nodes[cid].args.len() == 2 => {
                    let (a, b) = (m.nodes[cid].args[0], m.nodes[cid].args[1]);
                    let mut ok = false;
                    for (lhs, rhs) in [(a, b), (b, a)] {
                        if let Some(&[en, sn]) = call(m, lhs, "-")
                            && let Op::Constant(d) = m.nodes[rhs].op
                            && d.fract() == 0.0
                            && (0.0..=1e9).contains(&d)
                        {
                            let t = end_to_task[en];
                            if t != NIL && start_to_task[sn] == t {
                                dur[t] = Some(d as u32);
                                ok = true;
                                break;
                            }
                        }
                    }
                    if !ok {
                        return None;
                    }
                }
                Op::Call(op) if op == "<=" && m.nodes[cid].args.len() == 2 => {
                    let (a, b) = (m.nodes[cid].args[0], m.nodes[cid].args[1]);
                    if start_to_task[a] != NIL && start_to_task[a] == end_to_task[b] {
                        continue; // intrinsic start <= end
                    }
                    let t1 = end_to_task[a];
                    let t2 = start_to_task[b];
                    if t1 == NIL || t2 == NIL || t1 == t2 {
                        return None;
                    }
                    if !succ[t1].contains(&t2) {
                        succ[t1].push(t2);
                        pred[t2].push(t1);
                    }
                }
                _ => return None,
            }
        }

        if cap.is_empty() || dur.iter().any(Option::is_none) {
            return None;
        }
        let dur: Vec<u32> = dur.into_iter().map(Option::unwrap).collect();
        // Verify every sink task appears in makespan objective.
        for i in 0..n {
            if succ[i].is_empty() && !obj_seen[i] {
                return None;
            }
        }
        let r_count = cap.len();
        let mut req = vec![0u32; n * r_count];
        for (ri, row) in res_weights.iter().enumerate() {
            for (i, &w) in row.iter().enumerate() {
                if w > cap[ri] && dur[i] > 0 {
                    return None;
                }
                req[i * r_count + ri] = w;
            }
        }

        // Topological sort + CPM forward/backward pass!
        let mut indeg: Vec<usize> = pred.iter().map(Vec::len).collect();
        let mut topo = Vec::with_capacity(n);
        for (i, &d) in indeg.iter().enumerate() {
            if d == 0 {
                topo.push(i);
            }
        }
        let mut q = 0;
        let mut es = vec![0u32; n];
        let mut cpm_lb = 0u32;
        while q < topo.len() {
            let u = topo[q];
            q += 1;
            let fin = es[u].saturating_add(dur[u]);
            cpm_lb = cpm_lb.max(fin);
            for &v in &succ[u] {
                if fin > es[v] {
                    es[v] = fin;
                }
                indeg[v] -= 1;
                if indeg[v] == 0 {
                    topo.push(v);
                }
            }
        }
        if topo.len() != n {
            return None;
        }
        let mut tail = vec![0u32; n];
        for &u in topo.iter().rev() {
            let mut t = 0u32;
            for &v in &succ[u] {
                t = t.max(dur[v].saturating_add(tail[v]));
            }
            tail[u] = t;
        }

        // Global & Release-Tail Window Energetic Resource Lower Bounds (100% mathematically sound!).
        let mut lower_bound = cpm_lb;
        let mut r_vals: Vec<u32> = es.clone();
        r_vals.sort_unstable();
        r_vals.dedup();
        let mut q_vals: Vec<u32> = tail.clone();
        q_vals.sort_unstable();
        q_vals.dedup();
        for (ri, &c) in cap.iter().enumerate() {
            if c == 0 {
                continue;
            }
            let total_energy: u64 = (0..n)
                .map(|i| dur[i] as u64 * req[i * r_count + ri] as u64)
                .sum();
            lower_bound = lower_bound.max(total_energy.div_ceil(c as u64) as u32);
            for &rt in &r_vals {
                for &qt in &q_vals {
                    let energy: u64 = (0..n)
                        .filter(|&i| es[i] >= rt && tail[i] >= qt)
                        .map(|i| dur[i] as u64 * req[i * r_count + ri] as u64)
                        .sum();
                    if energy > 0 {
                        let b = rt
                            .saturating_add(energy.div_ceil(c as u64) as u32)
                            .saturating_add(qt);
                        lower_bound = lower_bound.max(b);
                    }
                }
            }
        }

        let sum_dur: u32 = dur.iter().copied().fold(0u32, u32::saturating_add);
        let eff_horizon = horizon.min(sum_dur.max(1));

        Some(Self {
            n,
            r: r_count,
            starts,
            ends,
            dur,
            cap,
            req,
            succ,
            pred,
            es,
            tail,
            horizon: eff_horizon,
            lower_bound,
        })
    }

    /// Serial Schedule Generation Scheme (SSGS) with compact integer resource time profiles.
    fn decode_ssgs(&self, order: &[usize], st: &mut [u32], usage: &mut [u32]) -> u32 {
        let h = self.horizon as usize + 1;
        usage.fill(0);
        let mut cmax = 0u32;
        for &u in order {
            let mut t = 0u32;
            for &p in &self.pred[u] {
                t = t.max(st[p] + self.dur[p]);
            }
            let d = self.dur[u];
            if d > 0 {
                let mut cur = t as usize;
                'find: loop {
                    if cur + d as usize > h {
                        break;
                    }
                    let mut ok = true;
                    for ri in 0..self.r {
                        let w = self.req[u * self.r + ri];
                        if w == 0 {
                            continue;
                        }
                        let lim = self.cap[ri] - w;
                        let base = ri * h;
                        for step in 0..d as usize {
                            if usage[base + cur + step] > lim {
                                cur += step + 1;
                                ok = false;
                                break;
                            }
                        }
                        if !ok {
                            break;
                        }
                    }
                    if ok {
                        t = cur as u32;
                        for ri in 0..self.r {
                            let w = self.req[u * self.r + ri];
                            if w == 0 {
                                continue;
                            }
                            let base = ri * h;
                            for step in 0..d as usize {
                                usage[base + cur + step] += w;
                            }
                        }
                        break 'find;
                    }
                }
            }
            st[u] = t;
            cmax = cmax.max(t + d);
        }
        cmax
    }

    /// Li & Willis (1992) Forward-Backward Improvement (Double Justification FBI):
    /// Right-shifts every task in decreasing finish order against makespan T,
    /// then left-shifts every task in increasing right-shifted start order!
    /// Never worsens makespan and preserves 100% precedence + cumulative feasibility.
    fn fbi(
        &self,
        st: &mut [u32],
        mut cmax: u32,
        usage: &mut [u32],
        rev_order: &mut Vec<usize>,
    ) -> u32 {
        let h = self.horizon as usize + 1;
        let mut right_st = vec![0u32; self.n];
        for _round in 0..4 {
            let before = cmax;
            // 1. Backward pass (right-justify within [0, cmax]): sort by decreasing finish time!
            rev_order.clear();
            rev_order.extend(0..self.n);
            rev_order.sort_unstable_by(|&a, &b| (st[b] + self.dur[b]).cmp(&(st[a] + self.dur[a])));
            // Ensure reverse topological validity: compute finish-sorted reverse order cleanly.
            // Since `st` is already a valid schedule, decreasing finish time (`st[i] + dur[i]`)
            // satisfies `fin[succ] >= fin[pred]` when `dur[succ] > 0`; break zero-dur ties by reverse topo!
            let mut rem_succ: Vec<usize> = self.succ.iter().map(Vec::len).collect();
            let mut b_order = Vec::with_capacity(self.n);
            let mut placed = vec![false; self.n];
            for _ in 0..self.n {
                let mut best = NIL;
                let mut best_fin = 0u32;
                for &u in rev_order.iter() {
                    if !placed[u] && rem_succ[u] == 0 {
                        let fin = st[u] + self.dur[u];
                        if best == NIL || fin > best_fin {
                            best = u;
                            best_fin = fin;
                        }
                    }
                }
                placed[best] = true;
                b_order.push(best);
                for &p in &self.pred[best] {
                    rem_succ[p] -= 1;
                }
            }

            // Schedule backward from mirrored horizon `cmax`!
            usage.fill(0);
            for &u in &b_order {
                let mut latest_end = cmax;
                for &s in &self.succ[u] {
                    latest_end = latest_end.min(right_st[s]);
                }
                let d = self.dur[u];
                let mut end_t = latest_end as usize;
                if d > 0 {
                    while end_t >= d as usize {
                        let s_t = end_t - d as usize;
                        let mut ok = true;
                        for ri in 0..self.r {
                            let w = self.req[u * self.r + ri];
                            if w == 0 {
                                continue;
                            }
                            let lim = self.cap[ri] - w;
                            let base = ri * h;
                            for step in (0..d as usize).rev() {
                                if usage[base + s_t + step] > lim {
                                    end_t = s_t + step;
                                    ok = false;
                                    break;
                                }
                            }
                            if !ok {
                                break;
                            }
                        }
                        if ok {
                            for ri in 0..self.r {
                                let w = self.req[u * self.r + ri];
                                if w == 0 {
                                    continue;
                                }
                                let base = ri * h;
                                for step in 0..d as usize {
                                    usage[base + s_t + step] += w;
                                }
                            }
                            break;
                        }
                    }
                }
                right_st[u] = (end_t as u32).saturating_sub(d);
            }

            // 2. Forward pass (left-justify in increasing right_st order, respecting precedences)!
            let mut rem_pred: Vec<usize> = self.pred.iter().map(Vec::len).collect();
            let mut f_order = Vec::with_capacity(self.n);
            placed.fill(false);
            for _ in 0..self.n {
                let mut best = NIL;
                let mut best_s = u32::MAX;
                for u in 0..self.n {
                    if !placed[u] && rem_pred[u] == 0 && right_st[u] < best_s {
                        best_s = right_st[u];
                        best = u;
                    }
                }
                placed[best] = true;
                f_order.push(best);
                for &s in &self.succ[best] {
                    rem_pred[s] -= 1;
                }
            }
            cmax = self.decode_ssgs(&f_order, st, usage);
            if cmax >= before {
                break;
            }
        }
        cmax
    }

    /// Parallel Schedule Generation Scheme (PSGS): advances time `t` to next event and dispatches
    /// highest-priority eligible tasks first (complementary to SSGS; Hartmann 2002 self-adapting GA).
    fn decode_psgs(&self, order: &[usize], st: &mut [u32], usage: &mut [u32]) -> u32 {
        let n = self.n;
        let h = self.horizon as usize + 1;
        usage.fill(0);
        let mut rank = vec![0usize; n];
        for (idx, &u) in order.iter().enumerate() {
            rank[u] = idx;
        }
        let mut rem_pred: Vec<usize> = self.pred.iter().map(Vec::len).collect();
        let mut done = vec![false; n];
        let mut fin_t = vec![0u32; n];
        let mut scheduled = 0usize;
        let mut t = 0u32;
        let mut cmax = 0u32;
        let mut active_ends: Vec<u32> = Vec::with_capacity(n);

        while scheduled < n {
            // Collect all precedence-ready tasks whose predecessors finished <= t, sorted by order rank.
            let mut elig: Vec<usize> = (0..n)
                .filter(|&u| {
                    !done[u] && rem_pred[u] == 0 && self.pred[u].iter().all(|&p| fin_t[p] <= t)
                })
                .collect();
            elig.sort_unstable_by_key(|&u| rank[u]);

            let mut started_any = false;
            for u in elig {
                let d = self.dur[u];
                let fits = if d == 0 {
                    true
                } else if (t + d) as usize > h {
                    false
                } else {
                    let mut ok = true;
                    for ri in 0..self.r {
                        let w = self.req[u * self.r + ri];
                        if w == 0 {
                            continue;
                        }
                        let lim = self.cap[ri] - w;
                        let base = ri * h + t as usize;
                        for step in 0..d as usize {
                            if usage[base + step] > lim {
                                ok = false;
                                break;
                            }
                        }
                        if !ok {
                            break;
                        }
                    }
                    ok
                };
                if fits {
                    st[u] = t;
                    fin_t[u] = t + d;
                    done[u] = true;
                    scheduled += 1;
                    cmax = cmax.max(t + d);
                    if d > 0 {
                        for ri in 0..self.r {
                            let w = self.req[u * self.r + ri];
                            if w == 0 {
                                continue;
                            }
                            let base = ri * h + t as usize;
                            for step in 0..d as usize {
                                usage[base + step] += w;
                            }
                        }
                        active_ends.push(t + d);
                    }
                    for &v in &self.succ[u] {
                        rem_pred[v] -= 1;
                    }
                    started_any = true;
                }
            }
            if scheduled == n {
                break;
            }
            if !started_any {
                // Advance time to earliest completion strictly > t!
                let next_t = active_ends
                    .iter()
                    .copied()
                    .filter(|&e| e > t)
                    .min()
                    .unwrap_or(t + 1);
                t = next_t;
                active_ends.retain(|&e| e > t);
            }
        }
        cmax
    }

    /// Generate a precedence-feasible activity list from priority key vector `keys` (smaller = earlier).
    fn topo_from_keys(&self, keys: &[f64]) -> Vec<usize> {
        let mut rem: Vec<usize> = self.pred.iter().map(Vec::len).collect();
        let mut ready: Vec<usize> = (0..self.n).filter(|&i| rem[i] == 0).collect();
        let mut out = Vec::with_capacity(self.n);
        while !ready.is_empty() {
            let pick = (0..ready.len())
                .min_by(|&a, &b| keys[ready[a]].total_cmp(&keys[ready[b]]))
                .unwrap();
            let u = ready.swap_remove(pick);
            out.push(u);
            for &v in &self.succ[u] {
                rem[v] -= 1;
                if rem[v] == 0 {
                    ready.push(v);
                }
            }
        }
        out
    }

    /// Exact Time-Tabling + Energetic Propagation Branch-and-Bound refutation for `C_max <= cap`.
    fn prove_impossible(
        &self,
        cap: u32,
        budget: &mut u64,
        deadline: Option<crate::time::Instant>,
    ) -> Option<bool> {
        if self.n > 64 || cap > 512 {
            return None;
        }
        let n = self.n;
        let es0 = self.es.clone();
        let mut lf0 = vec![cap; n];
        for i in 0..n {
            lf0[i] = cap.saturating_sub(self.tail[i]);
            if es0[i].saturating_add(self.dur[i]) > lf0[i] {
                return Some(true);
            }
        }

        fn prop(rcpsp: &Rcpsp, es: &mut [u32], lf: &mut [u32], cap: u32) -> bool {
            let n = rcpsp.n;
            let r_cnt = rcpsp.r;
            let h = cap as usize + 1;
            let mut compulsory = vec![0u32; r_cnt * h];
            for _ in 0..20 {
                let mut changed = false;
                // 1. Precedence tightening.
                for u in 0..n {
                    let du = rcpsp.dur[u];
                    if es[u].saturating_add(du) > lf[u] {
                        return false;
                    }
                    for &v in &rcpsp.succ[u] {
                        let nes = es[u].saturating_add(du);
                        if nes > es[v] {
                            es[v] = nes;
                            changed = true;
                        }
                        let nlf = lf[v].saturating_sub(rcpsp.dur[v]);
                        if nlf < lf[u] {
                            lf[u] = nlf;
                            changed = true;
                        }
                        if es[v].saturating_add(rcpsp.dur[v]) > lf[v]
                            || es[u].saturating_add(du) > lf[u]
                        {
                            return false;
                        }
                    }
                }
                // 2. Time-Tabling: build compulsory parts [lst, ect) where lst = lf - dur < es + dur = ect!
                compulsory.fill(0);
                for u in 0..n {
                    let du = rcpsp.dur[u];
                    if du == 0 {
                        continue;
                    }
                    let lst = lf[u].saturating_sub(du);
                    let ect = es[u].saturating_add(du);
                    if lst < ect {
                        for ri in 0..r_cnt {
                            let w = rcpsp.req[u * r_cnt + ri];
                            if w == 0 {
                                continue;
                            }
                            let base = ri * h;
                            for t in lst as usize..ect as usize {
                                compulsory[base + t] += w;
                                if compulsory[base + t] > rcpsp.cap[ri] {
                                    return false;
                                }
                            }
                        }
                    }
                }
                // 3. Tighten es[u] and lf[u] against compulsory profile (subtracting u's own compulsory part)!
                for u in 0..n {
                    let du = rcpsp.dur[u];
                    if du == 0 {
                        continue;
                    }
                    let own_s = lf[u].saturating_sub(du);
                    let own_e = es[u].saturating_add(du);
                    // Push es[u] right if [es, es+du) exceeds capacity.
                    let mut s = es[u] as usize;
                    let max_s = lf[u].saturating_sub(du) as usize;
                    while s <= max_s {
                        let mut ok = true;
                        for ri in 0..r_cnt {
                            let w = rcpsp.req[u * r_cnt + ri];
                            if w == 0 {
                                continue;
                            }
                            let base = ri * h;
                            for step in 0..du as usize {
                                let t = s + step;
                                let own =
                                    if own_s < own_e && t >= own_s as usize && t < own_e as usize {
                                        w
                                    } else {
                                        0
                                    };
                                if compulsory[base + t] - own + w > rcpsp.cap[ri] {
                                    s = t + 1;
                                    ok = false;
                                    break;
                                }
                            }
                            if !ok {
                                break;
                            }
                        }
                        if ok {
                            break;
                        }
                    }
                    if s > max_s {
                        return false;
                    }
                    if s as u32 > es[u] {
                        es[u] = s as u32;
                        changed = true;
                    }
                }
                if !changed {
                    break;
                }
            }
            true
        }

        fn dfs(
            rcpsp: &Rcpsp,
            es: &mut [u32],
            lf: &mut [u32],
            cap: u32,
            budget: &mut u64,
            deadline: Option<crate::time::Instant>,
        ) -> Option<bool> {
            if *budget == 0
                || ((*budget & 7) == 0
                    && deadline.is_some_and(|dl| crate::time::Instant::now() >= dl))
            {
                return None;
            }
            *budget -= 1;
            if !prop(rcpsp, es, lf, cap) {
                return Some(true);
            }
            // Pick unfixed task (es + dur < lf) with earliest es and smallest slack.
            let mut pick = None;
            let mut best_key = (u32::MAX, u32::MAX);
            for i in 0..rcpsp.n {
                let slack = lf[i].saturating_sub(es[i].saturating_add(rcpsp.dur[i]));
                if slack > 0 {
                    let key = (es[i], slack);
                    if key < best_key {
                        best_key = key;
                        pick = Some(i);
                    }
                }
            }
            let Some(u) = pick else {
                return Some(false); // All tasks fixed and feasible!
            };
            // Binary branch: either start at es[u] (lf[u] = es[u] + dur[u]) or start >= es[u] + 1!
            let (mut es1, mut lf1) = (es.to_vec(), lf.to_vec());
            lf1[u] = es1[u] + rcpsp.dur[u];
            match dfs(rcpsp, &mut es1, &mut lf1, cap, budget, deadline) {
                Some(true) => {}
                other => return other,
            }
            let (mut es2, mut lf2) = (es.to_vec(), lf.to_vec());
            es2[u] += 1;
            dfs(rcpsp, &mut es2, &mut lf2, cap, budget, deadline)
        }

        let (mut es, mut lf) = (es0, lf0);
        dfs(self, &mut es, &mut lf, cap, budget, deadline)
    }

    fn materialize(&self, m: &Model, st: &[u32]) -> Vec<f64> {
        let mut x = vec![0.0; m.vars.len()];
        for i in 0..self.n {
            x[self.starts[i]] = st[i] as f64;
            x[self.ends[i]] = (st[i] + self.dur[i]) as f64;
        }
        x
    }
}

pub(super) fn search(run: &mut Run<'_>) -> Result<Option<bool>> {
    let Some(mut rcpsp) = Rcpsp::recognize(run.m) else {
        return Ok(None);
    };
    let n = rcpsp.n;
    let h = rcpsp.horizon as usize + 1;
    let mut rng = Rng(run.opt.seed ^ 0x243f6a8885a308d3);
    let mut usage = vec![0u32; rcpsp.r * h];
    let mut st = vec![0u32; n];
    let mut rev_order = Vec::with_capacity(n);

    // Classic priority keys: LFT (minimum latest finish), LST, MTS (most total successors), GRPW, random!
    let mut best_st = vec![0u32; n];
    let mut best_cmax = u32::MAX;
    let mut probes = 0u64;

    let deadline = run.opt.time_limit.map(|d| run.clock + d);
    let search_deadline = deadline.map(|dl| {
        let now = crate::time::Instant::now();
        if dl <= now {
            now
        } else if dl.duration_since(now) > std::time::Duration::from_millis(250) {
            dl - std::time::Duration::from_millis(120)
        } else {
            dl
        }
    });

    // Build initial diverse population via classic priority rules + randomized biased keys + SSGS/PSGS + FBI!
    let lft_keys: Vec<f64> = (0..n).map(|i| -(rcpsp.tail[i] as f64)).collect();
    let lst_keys: Vec<f64> = (0..n)
        .map(|i| -((rcpsp.tail[i] + rcpsp.dur[i]) as f64))
        .collect();
    let mts_keys: Vec<f64> = (0..n).map(|i| -(rcpsp.succ[i].len() as f64)).collect();
    let es_keys: Vec<f64> = (0..n).map(|i| rcpsp.es[i] as f64).collect();

    let hash_ord = |ord: &[usize]| -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        for &v in ord {
            h ^= v as u64;
            h = h.wrapping_mul(0x100000001b3);
        }
        h
    };
    let mut pop: Vec<(u32, bool, u64, Vec<usize>)> = Vec::with_capacity(40);
    let pop_cap = 36usize;

    let decode_and_fbi = |ord: &[usize],
                          use_psgs: bool,
                          st: &mut [u32],
                          usage: &mut [u32],
                          rev_order: &mut Vec<usize>|
     -> u32 {
        let c1 = if use_psgs {
            rcpsp.decode_psgs(ord, st, usage)
        } else {
            rcpsp.decode_ssgs(ord, st, usage)
        };
        rcpsp.fbi(st, c1, usage, rev_order)
    };

    for init_k in 0..pop_cap {
        let keys: Vec<f64> = match init_k {
            0 => lft_keys.clone(),
            1 => lst_keys.clone(),
            2 => mts_keys.clone(),
            3 => es_keys.clone(),
            _ if init_k % 4 == 0 => (0..n).map(|_| rng.unit()).collect(),
            _ => {
                let base = match init_k % 3 {
                    0 => &lft_keys,
                    1 => &lst_keys,
                    _ => &es_keys,
                };
                base.iter()
                    .map(|&v| v + (rng.unit() - 0.5) * (rcpsp.lower_bound as f64 * 0.8).max(6.0))
                    .collect()
            }
        };
        let ord = rcpsp.topo_from_keys(&keys);
        let use_psgs = init_k % 2 == 1;
        let c2 = decode_and_fbi(&ord, use_psgs, &mut st, &mut usage, &mut rev_order);
        probes += 1;
        let mut imp_ord: Vec<usize> = (0..n).collect();
        imp_ord.sort_unstable_by_key(|&i| (st[i], rcpsp.es[i]));
        if c2 < best_cmax {
            best_cmax = c2;
            best_st.copy_from_slice(&st);
        }
        let h_val = hash_ord(&imp_ord);
        pop.push((c2, use_psgs, h_val, imp_ord));
        if best_cmax <= rcpsp.lower_bound {
            break;
        }
    }

    // Hartmann (2002) Self-Adapting SSGS/PSGS Two-Point Precedence-Preserving GA + FBI + Diversity Guard!
    let max_gens = if deadline.is_some() {
        300_000
    } else {
        (run.opt.iterations as usize / 2).clamp(400, 15_000)
    };
    let mut in_child = vec![false; n];
    let mut stall = 0usize;
    for step in 0..max_gens {
        if best_cmax <= rcpsp.lower_bound {
            break;
        }
        if step & 15 == 0 && search_deadline.is_some_and(|dl| crate::time::Instant::now() >= dl) {
            break;
        }
        let pick = |rng: &mut Rng, pop: &[(u32, bool, u64, Vec<usize>)]| -> usize {
            let a = rng.index(pop.len());
            let b = rng.index(pop.len());
            if pop[a].0 <= pop[b].0 { a } else { b }
        };

        let (mut child, use_psgs) = if step % 7 == 0 || stall >= 80 {
            // Biased Random-Key LNS Perturbation around best_st (escapes deep plateaus!).
            let noise = if stall >= 80 { 0.9 } else { 0.35 };
            let keys: Vec<f64> = (0..n)
                .map(|i| {
                    if rng.unit() < noise {
                        rng.unit() * (best_cmax as f64)
                    } else {
                        best_st[i] as f64 + (rng.unit() - 0.5) * 3.0
                    }
                })
                .collect();
            if stall >= 80 {
                stall = 0;
            }
            (rcpsp.topo_from_keys(&keys), rng.index(2) == 0)
        } else {
            let i1 = pick(&mut rng, &pop);
            let i2 = pick(&mut rng, &pop);
            let p1 = &pop[i1].3;
            let p2 = &pop[i2].3;
            let gene_psgs = if rng.index(5) == 0 {
                !pop[i1].1
            } else {
                pop[i1].1
            };
            // Two-point precedence-preserving crossover (Hartmann 2002)!
            let a = rng.index(n);
            let b = rng.index(n);
            let (q1, q2) = (a.min(b), a.max(b).max(a.min(b) + 1).min(n));
            let mut ch = Vec::with_capacity(n);
            in_child.fill(false);
            for &u in &p1[..q1] {
                ch.push(u);
                in_child[u] = true;
            }
            let target_mid = q2;
            for &u in p2 {
                if ch.len() >= target_mid {
                    break;
                }
                if !in_child[u] {
                    ch.push(u);
                    in_child[u] = true;
                }
            }
            for &u in p1 {
                if !in_child[u] {
                    ch.push(u);
                    in_child[u] = true;
                }
            }
            (ch, gene_psgs)
        };

        // Precedence-safe random swap mutations (stronger diversity!).
        let mut swaps = 1 + rng.index(4);
        while swaps > 0 {
            let k = rng.index(n - 1);
            let a = child[k];
            let b = child[k + 1];
            if !rcpsp.succ[a].contains(&b) {
                child.swap(k, k + 1);
            }
            swaps -= 1;
        }

        let c2 = decode_and_fbi(&child, use_psgs, &mut st, &mut usage, &mut rev_order);
        probes += 1;
        if c2 < best_cmax {
            best_cmax = c2;
            best_st.copy_from_slice(&st);
            stall = 0;
        } else {
            stall += 1;
        }

        let mut imp_ord: Vec<usize> = (0..n).collect();
        imp_ord.sort_unstable_by_key(|&i| (st[i], rcpsp.es[i]));
        let h_val = hash_ord(&imp_ord);
        // Strictly reject duplicate chromosomes so population never collapses!
        if !pop.iter().any(|x| x.2 == h_val) {
            let worst = (0..pop.len()).max_by_key(|&i| pop[i].0).unwrap();
            if c2 <= pop[worst].0 || rng.index(8) == 0 {
                pop[worst] = (c2, use_psgs, h_val, imp_ord);
            }
        }
    }

    // Exact Time-Tabling Branch-and-Bound refutation!
    if best_cmax > rcpsp.lower_bound
        && ((best_cmax - rcpsp.lower_bound <= 18 && n <= 40) || best_cmax - rcpsp.lower_bound <= 4)
        && deadline.is_none_or(|dl| crate::time::Instant::now() < dl)
    {
        let mut budget = 25_000u64;
        while rcpsp.lower_bound < best_cmax && budget > 0 {
            if deadline.is_some_and(|dl| crate::time::Instant::now() >= dl) {
                break;
            }
            let cap = rcpsp.lower_bound;
            match rcpsp.prove_impossible(cap, &mut budget, deadline) {
                Some(true) => rcpsp.lower_bound = cap + 1,
                _ => break,
            }
        }
    }

    run.starts = 1;
    run.probes = probes;
    let x = rcpsp.materialize(run.m, &best_st);
    let values = run.m.full(&x)?;
    let score = run.m.score(&values)?;
    run.observe(&score, &x);
    if score[0] == 0.0 {
        run.bound = Some(rcpsp.lower_bound);
        return Ok(Some(best_cmax == rcpsp.lower_bound));
    }
    Ok(None)
}
