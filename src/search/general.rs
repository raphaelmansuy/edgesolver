//! Zero-cliff general metaheuristic over Kortral's O(1) bitset/abelian incremental State.
//!
//! Replaces dead-end strict hill climbing with:
//! - Structural support for arbitrary combinations of scalars, cardinalities, full permutations,
//!   AND partitioned route/machine lists mixed with any other decision families
//! - Late Acceptance Hill Climbing (LAHC, Burke & Bykov 2017) + adaptive stagnation escape
//! - Best-of-sample / first-improvement hybrid move selection with full rollback integrity
use super::{
    nlp::{ContinuousSubgraph, reverse_ad},
    *,
};
use crate::model::{Id, State};

/// Auto-discovered structural couplings directly from the compiled HXM DAG
/// (LocalSolver-style invariant & implication discovery, Benoist et al. 2011; Gardi et al. 2014).
struct Couplings {
    /// For each partition group index `g` and route `b`, binary var indices coupled to route `b`.
    route_bins: Vec<Vec<Vec<usize>>>,
    /// Binary variable index -> all `(group_idx, route_idx)` lists coupled to that binary.
    bin_to_routes: BTreeMap<usize, Vec<(usize, usize)>>,
    /// Pairs of binary variables sharing a constraint (for atomic 1-for-1 facility/item swaps!).
    coupled_bin_pairs: Vec<(usize, usize)>,
    /// Indices of all continuous (`v.real`) decision variables.
    real_vars: Vec<usize>,
}

fn detect_couplings(m: &Model) -> Couplings {
    let n_vars = m.vars.len();
    let mut node_to_var = vec![usize::MAX; m.nodes.len()];
    let mut is_bin_var = vec![false; n_vars];
    let mut real_vars = Vec::new();
    for (j, v) in m.vars.iter().enumerate() {
        node_to_var[v.node] = j;
        if !v.real && v.lo == 0.0 && v.hi == 1.0 && !m.initial.contains_key(&j) {
            is_bin_var[j] = true;
        }
        if v.real && !m.initial.contains_key(&j) {
            real_vars.push(j);
        }
    }

    // Map list_idx -> (group_idx, route_idx) and len_var_node -> (group_idx, route_idx).
    let mut list_owner: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    let mut len_node_owner: BTreeMap<Id, (usize, usize)> = BTreeMap::new();
    let mut route_bins: Vec<Vec<Vec<usize>>> =
        m.routes.iter().map(|g| vec![Vec::new(); g.len()]).collect();
    for (gi, g) in m.routes.iter().enumerate() {
        for (bi, &(l, lv)) in g.iter().enumerate() {
            list_owner.insert(l, (gi, bi));
            len_node_owner.insert(m.vars[lv].node, (gi, bi));
        }
    }

    let mut bin_to_routes: BTreeMap<usize, Vec<(usize, usize)>> = BTreeMap::new();
    let mut bin_pair_set: HashSet<(usize, usize)> = HashSet::new();
    let mut seen = vec![0u32; m.nodes.len()];
    let mut stamp = 0u32;
    let mut stack = Vec::new();

    for &cid in &m.constraints {
        stamp = stamp.wrapping_add(1);
        if stamp == 0 {
            seen.fill(0);
            stamp = 1;
        }
        let mut bins_in_con = Vec::new();
        let mut routes_in_con = Vec::new();
        stack.clear();
        stack.push(cid);
        seen[cid] = stamp;
        while let Some(id) = stack.pop() {
            let node = &m.nodes[id];
            let vj = node_to_var[id];
            if vj != usize::MAX && is_bin_var[vj] {
                bins_in_con.push(vj);
            }
            if let Some(&owner) = len_node_owner.get(&id)
                && !routes_in_con.contains(&owner)
            {
                routes_in_con.push(owner);
            }
            match node.op {
                Op::ListSumTable(l, _)
                | Op::ListArcSum(l, _)
                | Op::ListTwEnd(l, ..)
                | Op::ListTwLate(l, ..)
                | Op::ListMaxPrefixSum(l, _)
                | Op::ListContains(l)
                | Op::ListIndexOf(l) => {
                    if let Some(&owner) = list_owner.get(&l)
                        && !routes_in_con.contains(&owner)
                    {
                        routes_in_con.push(owner);
                    }
                }
                _ => {}
            }
            for &arg in &node.args {
                if seen[arg] != stamp {
                    seen[arg] = stamp;
                    stack.push(arg);
                }
            }
        }
        // Record route <-> binary couplings (e.g. `load_k <= cap * open[d]` or `c_k <= N * open[d]`)!
        if !bins_in_con.is_empty() && !routes_in_con.is_empty() && bins_in_con.len() <= 4 {
            for &(gi, bi) in &routes_in_con {
                for &b in &bins_in_con {
                    if !route_bins[gi][bi].contains(&b) {
                        route_bins[gi][bi].push(b);
                    }
                    let entry = bin_to_routes.entry(b).or_default();
                    if !entry.contains(&(gi, bi)) {
                        entry.push((gi, bi));
                    }
                }
            }
        }
        // Record binary-binary pairs sharing a small constraint (e.g. `sum(open) <= 2` or knapsack)!
        if bins_in_con.len() >= 2 && bins_in_con.len() <= 32 {
            bins_in_con.sort_unstable();
            bins_in_con.dedup();
            for p in 0..bins_in_con.len() {
                for q in p + 1..bins_in_con.len() {
                    bin_pair_set.insert((bins_in_con[p], bins_in_con[q]));
                }
            }
        }
    }

    let mut coupled_bin_pairs: Vec<(usize, usize)> = bin_pair_set.into_iter().collect();
    coupled_bin_pairs.sort_unstable();
    Couplings {
        route_bins,
        bin_to_routes,
        coupled_bin_pairs,
        real_vars,
    }
}

/// Append coupled binary repairs to a partition edit list:
/// - If any touched route becomes non-empty and its coupled binary is 0, set that binary to 1.
/// - If any touched route becomes empty and ALL routes sharing its coupled binary are now empty, set it to 0!
fn append_coupled_bin_edits(
    group_idx: usize,
    touched: &[usize],
    next_buckets: &[Vec<usize>],
    x: &[f64],
    couplings: &Couplings,
    edits: &mut Vec<(usize, f64)>,
) {
    let Some(rb) = couplings.route_bins.get(group_idx) else {
        return;
    };
    let mut handled: Vec<usize> = Vec::new();
    for &b in touched {
        for &bin in &rb[b] {
            if handled.contains(&bin) {
                continue;
            }
            handled.push(bin);
            if !next_buckets[b].is_empty() {
                if x[bin] < 0.5 {
                    edits.push((bin, 1.0));
                }
            } else if x[bin] > 0.5 {
                // Only close `bin` if EVERY route in this group coupled to `bin` is now empty!
                let all_empty = couplings.bin_to_routes.get(&bin).is_some_and(|list| {
                    list.iter()
                        .all(|&(gi, bi)| gi != group_idx || next_buckets[bi].is_empty())
                });
                if all_empty {
                    edits.push((bin, 0.0));
                }
            }
        }
    }
}

/// Extract variable-backed scheduling intervals `(start_var, end_var)` directly from `m.intervals`,
/// enabling duration-preserving compaction, collision-escape shifts, and atomic interval swaps inside
/// the Composable Multi-Island Engine (eliminating the specialization cliff when intervals mix with
/// routing, binaries, and nonlinear continuous physics!).
fn extract_interval_vars(m: &Model) -> Vec<(usize, usize)> {
    if m.intervals.is_empty() {
        return Vec::new();
    }
    let mut node_to_var = vec![usize::MAX; m.nodes.len()];
    for (j, v) in m.vars.iter().enumerate() {
        node_to_var[v.node] = j;
    }
    let mut out = Vec::with_capacity(m.intervals.len());
    for &(s_id, e_id) in &m.intervals {
        let sv = node_to_var[s_id];
        let ev = node_to_var[e_id];
        if sv != usize::MAX && ev != usize::MAX && sv != ev && !m.vars[sv].real && !m.vars[ev].real
        {
            out.push((sv, ev));
        }
    }
    out
}

/// Composable Interval-Island Move Operator: duration-preserving left-shift compaction,
/// collision-escape snapping to other interval endpoints, and atomic 4-endpoint pair swaps!
#[allow(clippy::too_many_arguments)]
fn polish_intervals_composable(
    m: &Model,
    ivals: &[(usize, usize)],
    x: &mut [f64],
    cache: &mut State<'_>,
    score: &mut Vec<f64>,
    run: &mut Run<'_>,
    rng: &mut Rng,
) -> Result<bool> {
    if ivals.is_empty() {
        return Ok(false);
    }
    let mut any_improved = false;
    let k = ivals.len();

    // 1. Duration-preserving left-shift compaction & endpoint-snapping moves!
    for &(sv, ev) in ivals {
        if run.done() {
            break;
        }
        let s = x[sv];
        let e = x[ev];
        let dur = (e - s).max(0.0);
        let lo_s = m.vars[sv].lo;
        let hi_e = m.vars[ev].hi;
        let mut cands: Vec<f64> = Vec::with_capacity(8);
        if s > lo_s {
            cands.push(lo_s);
            for &step in &[1.0, 2.0, 4.0, 8.0] {
                if s - step > lo_s {
                    cands.push(s - step);
                }
            }
        }
        // Snap right after a few other intervals' end times (resolves overlaps on shared resources!).
        let probes = k.min(6);
        for _ in 0..probes {
            let (_, oev) = ivals[rng.index(k)];
            let ns = x[oev];
            if ns >= lo_s && ns + dur <= hi_e && (ns - s).abs() > 0.5 {
                cands.push(ns);
            }
        }
        for ns in cands {
            let ne = ns + dur;
            if ns < lo_s || ne > hi_e {
                continue;
            }
            let edits = [(sv, ns), (ev, ne)];
            let sc = cache.trial(&edits)?;
            let better = sc < *score;
            cache.finish(better);
            if better {
                x[sv] = ns;
                x[ev] = ne;
                *score = sc;
                run.observe(score, x);
                any_improved = true;
                break;
            }
            run.observe(&sc, x);
        }
    }

    // 2. Atomic 4-endpoint pair swaps `(A <-> B)` preserving both durations!
    if k >= 2 && !run.done() {
        let tries = (k * 2).min(32);
        for _ in 0..tries {
            if run.done() {
                break;
            }
            let i = rng.index(k);
            let mut j = rng.index(k - 1);
            if j >= i {
                j += 1;
            }
            let (sv1, ev1) = ivals[i];
            let (sv2, ev2) = ivals[j];
            let (s1, e1) = (x[sv1], x[ev1]);
            let (s2, e2) = (x[sv2], x[ev2]);
            let d1 = (e1 - s1).max(0.0);
            let d2 = (e2 - s2).max(0.0);
            let (ns1, ne1, ns2, ne2) = if s1 <= s2 {
                (s1 + d2, s1 + d2 + d1, s1, s1 + d2)
            } else {
                (s2, s2 + d1, s2 + d1, s2 + d1 + d2)
            };
            if ns1 < m.vars[sv1].lo
                || ne1 > m.vars[ev1].hi
                || ns2 < m.vars[sv2].lo
                || ne2 > m.vars[ev2].hi
            {
                continue;
            }
            let edits = [(sv1, ns1), (ev1, ne1), (sv2, ns2), (ev2, ne2)];
            let sc = cache.trial(&edits)?;
            let better = sc < *score;
            cache.finish(better);
            if better {
                x[sv1] = ns1;
                x[ev1] = ne1;
                x[sv2] = ns2;
                x[ev2] = ne2;
                *score = sc;
                run.observe(score, x);
                any_improved = true;
            } else {
                run.observe(&sc, x);
            }
        }
    }
    Ok(any_improved)
}

/// Embedded Reverse-Mode AD Projected Barzilai-Borwein polishing on ALL continuous (`v.real`)
/// variables simultaneously while keeping all discrete/list/interval variables fixed!
#[allow(clippy::too_many_arguments)]
fn polish_reals_ad(
    m: &Model,
    real_vars: &[usize],
    cs_opt: Option<&ContinuousSubgraph>,
    v_buf: &mut [f64],
    adj_buf: &mut [f64],
    x: &mut [f64],
    cache: &mut State<'_>,
    score: &mut Vec<f64>,
    run: &mut Run<'_>,
) -> Result<bool> {
    if real_vars.is_empty() || m.objectives.is_empty() {
        return Ok(false);
    }
    // Fast pre-built Static Dataflow-Sliced AD polish (< 0.3ms even on 100k-var composite models!):
    if let Some(cs) = cs_opt {
        let mut trial_x = x.to_vec();
        let dl = run.opt.time_limit.map(|d| run.clock + d);
        if m.eval_into_scalar(&trial_x, v_buf).is_ok()
            && cs
                .polish(m, &mut trial_x, v_buf, adj_buf, &[], &mut [], 5, 24, dl)
                .is_ok()
        {
            let edits: Vec<(usize, f64)> = real_vars
                .iter()
                .filter_map(|&j| (trial_x[j] != x[j]).then_some((j, trial_x[j])))
                .collect();
            if !edits.is_empty() {
                let sc = cache.trial(&edits)?;
                let better = sc < *score;
                cache.finish(better);
                if better {
                    for &(j, nv) in &edits {
                        x[j] = nv;
                    }
                    *score = sc;
                    run.observe(score, x);
                    return Ok(true);
                }
                run.observe(&sc, x);
            }
        }
        return Ok(false);
    }
    let _ = reverse_ad;
    let (obj_id, maximize) = m.objectives[0];
    let obj_sign = if maximize { -1.0 } else { 1.0 };
    let mut trial_x = x.to_vec();
    let mut grad = vec![0.0; m.vars.len()];
    let mut prev_g = vec![0.0; real_vars.len()];
    let mut prev_x = vec![0.0; real_vars.len()];
    let mut step = 1.0f64;
    let mut any_improved = false;

    for iter in 0..16 {
        if run.done() {
            break;
        }
        let vals = m.full(&trial_x)?;
        // Build AD seeds: smooth objective + quadratic penalty on any violated <= / >= / == constraints!
        let mut seeds = Vec::with_capacity(1 + 2 * m.constraints.len());
        let rho = if score[0] > 0.0 { 1e3 } else { 1e2 };
        seeds.push((obj_id, obj_sign));
        for &cid in &m.constraints {
            if let Op::Call(op) = &m.nodes[cid].op
                && m.nodes[cid].args.len() == 2
            {
                let (a, b) = (m.nodes[cid].args[0], m.nodes[cid].args[1]);
                let d = vals[a] - vals[b];
                if !d.is_finite() {
                    continue;
                }
                match op.as_str() {
                    "<=" if d > 0.0 => {
                        seeds.push((a, rho * d));
                        seeds.push((b, -rho * d));
                    }
                    ">=" if d < 0.0 => {
                        seeds.push((a, rho * d));
                        seeds.push((b, -rho * d));
                    }
                    "==" if d.abs() > 1e-9 => {
                        seeds.push((a, rho * d));
                        seeds.push((b, -rho * d));
                    }
                    _ => {}
                }
            }
        }
        reverse_ad(m, &vals, &seeds, &mut grad);

        // Compute projected gradient norm and Barzilai-Borwein step size on real_vars!
        let mut pg2 = 0.0;
        let mut sy = 0.0;
        let mut ss = 0.0;
        for (idx, &j) in real_vars.iter().enumerate() {
            let v = &m.vars[j];
            let gj = grad[j];
            let p = (trial_x[j] - gj).clamp(v.lo, v.hi) - trial_x[j];
            pg2 += p * p;
            if iter > 0 {
                let s = trial_x[j] - prev_x[idx];
                let y = gj - prev_g[idx];
                ss += s * s;
                sy += s * y;
            }
        }
        if pg2 < 1e-20 || !pg2.is_finite() {
            break;
        }
        if iter == 0 {
            let avg_w: f64 = real_vars
                .iter()
                .map(|&j| m.vars[j].hi - m.vars[j].lo)
                .sum::<f64>()
                / real_vars.len() as f64;
            step = (0.05 * avg_w / pg2.sqrt()).clamp(1e-8, 1e3);
        } else if sy > 1e-20 {
            step = (ss / sy).clamp(1e-9, 1e4);
        }

        for (idx, &j) in real_vars.iter().enumerate() {
            prev_x[idx] = trial_x[j];
            prev_g[idx] = grad[j];
        }

        // Backtracking projected line search evaluated against exact incremental `State::trial`!
        let mut alpha = step;
        let mut accepted = false;
        let mut edits = Vec::with_capacity(real_vars.len());
        for _ls in 0..10 {
            edits.clear();
            for &j in real_vars {
                let v = &m.vars[j];
                let nv = (trial_x[j] - alpha * grad[j]).clamp(v.lo, v.hi);
                if nv != x[j] {
                    edits.push((j, nv));
                }
            }
            if edits.is_empty() {
                break;
            }
            let sc = cache.trial(&edits)?;
            let better = sc < *score;
            cache.finish(better);
            run.observe(&sc, x);
            if better {
                for &(j, nv) in &edits {
                    x[j] = nv;
                    trial_x[j] = nv;
                }
                *score = sc;
                run.observe(score, x);
                any_improved = true;
                accepted = true;
                break;
            }
            alpha *= 0.35;
        }
        if !accepted {
            break;
        }
    }
    Ok(any_improved)
}

/// Incremental DAG Ruin-and-Recreate on an arbitrary partitioned list group:
/// destroys `q` items and greedily re-inserts each at its exact lowest-score `(bucket, pos)`
/// using `State::trial` (automatically respecting ALL extra business/nonlinear constraints
/// AND coupled facility binary open/close implications!).
#[allow(clippy::too_many_arguments)]
fn ruin_and_recreate_partition(
    m: &Model,
    group_idx: usize,
    group: &[(usize, usize)],
    couplings: &Couplings,
    x: &mut [f64],
    cache: &mut State<'_>,
    score: &mut Vec<f64>,
    run: &mut Run<'_>,
    rng: &mut Rng,
) -> Result<bool> {
    let buckets = read_partition(m, group, x);
    let k = group.len();
    let n = m.lists[group[0].0].len();
    if n < 4 || k < 2 || k.saturating_mul(n) > 20_000 {
        return Ok(false);
    }
    let q = (2 + rng.index((n / 5).clamp(2, 5))).min(n - 1);
    // Ruin: scatter `q` randomly chosen items to random routes (maintaining a 100% valid partition at every step!).
    let mut best_buckets = buckets;
    let mut selected = Vec::with_capacity(q);
    for _ in 0..q {
        let non_empty: Vec<usize> = (0..k).filter(|&b| !best_buckets[b].is_empty()).collect();
        if non_empty.is_empty() {
            break;
        }
        let b = non_empty[rng.index(non_empty.len())];
        let p = rng.index(best_buckets[b].len());
        let item = best_buckets[b].remove(p);
        let dst = rng.index(k);
        let dst_p = rng.index(best_buckets[dst].len() + 1);
        best_buckets[dst].insert(dst_p, item);
        if !selected.contains(&item) {
            selected.push(item);
        }
    }
    if selected.is_empty() {
        return Ok(false);
    }

    let mut cur_x = x.to_vec();
    write_partition(m, group, &best_buckets, &mut cur_x);
    let mut scratch = State::new(m, &cur_x)?;

    // Recreate: greedily relocate each ruined item to its exact lowest-score `(bucket, pos)` over the full DAG!
    for item in selected {
        if run.done() {
            return Ok(false);
        }
        let Some((cur_b, cur_p)) = best_buckets
            .iter()
            .enumerate()
            .find_map(|(bi, v)| v.iter().position(|&c| c == item).map(|pi| (bi, pi)))
        else {
            continue;
        };
        best_buckets[cur_b].remove(cur_p);
        let mut best_pos: Option<(usize, usize, Vec<f64>)> = None;
        for b in 0..k {
            let len = best_buckets[b].len();
            let step = (len / 7).max(1);
            let mut pos = 0usize;
            loop {
                best_buckets[b].insert(pos, item);
                let touched: &[usize] = if b == cur_b { &[b] } else { &[cur_b, b] };
                let mut edits = partition_edits(m, group, touched, &best_buckets, &cur_x);
                append_coupled_bin_edits(
                    group_idx,
                    touched,
                    &best_buckets,
                    &cur_x,
                    couplings,
                    &mut edits,
                );
                let sc = scratch.trial(&edits)?;
                scratch.finish(false);
                best_buckets[b].remove(pos);
                if best_pos.as_ref().is_none_or(|bp| sc < bp.2) {
                    best_pos = Some((b, pos, sc));
                }
                if pos == len {
                    break;
                }
                pos = (pos + step).min(len);
            }
        }
        let (nb, np) = best_pos.map_or((cur_b, cur_p), |(b, p, _)| (b, p));
        best_buckets[nb].insert(np, item);
        let touched: &[usize] = if nb == cur_b { &[nb] } else { &[cur_b, nb] };
        let mut edits = partition_edits(m, group, touched, &best_buckets, &cur_x);
        append_coupled_bin_edits(
            group_idx,
            touched,
            &best_buckets,
            &cur_x,
            couplings,
            &mut edits,
        );
        let _ = scratch.trial(&edits)?;
        scratch.finish(true);
        for (var, val) in edits {
            cur_x[var] = val;
        }
    }

    // Apply complete diff atomically to live `cache`!
    let all_b: Vec<usize> = (0..k).collect();
    let mut final_edits = partition_edits(m, group, &all_b, &best_buckets, x);
    append_coupled_bin_edits(
        group_idx,
        &all_b,
        &best_buckets,
        x,
        couplings,
        &mut final_edits,
    );
    if final_edits.is_empty() {
        return Ok(false);
    }
    let sc = cache.trial(&final_edits)?;
    let better = sc < *score;
    cache.finish(better);
    if better {
        for (var, val) in final_edits {
            x[var] = val;
        }
        *score = sc;
        run.observe(score, x);
        Ok(true)
    } else {
        run.observe(score, x);
        Ok(false)
    }
}

pub(super) enum GenGroup {
    Scalar(usize),
    Card(Vec<usize>, usize),
    List(Vec<usize>),
    /// Partition of `0..n` across `k` partial lists `(group_idx, [(list_idx, len_var_idx)])`.
    Partition(usize, Vec<(usize, usize)>),
}

fn extract_groups(m: &Model) -> Vec<GenGroup> {
    let mut used: HashSet<usize> = HashSet::new();
    let mut out: Vec<GenGroup> = Vec::new();

    // 1. Partitioned list groups (always preserved structurally!).
    for (gi, group) in m.routes.iter().enumerate() {
        for &(l, c) in group {
            used.insert(c);
            used.extend(&m.lists[l]);
        }
        out.push(GenGroup::Partition(gi, group.clone()));
    }

    // 2. Remaining standalone full permutations / partial lists.
    // Leave standalone list length variables as Scalar groups so search can adjust them.
    for list in &m.lists {
        if list.iter().any(|i| used.contains(i)) {
            continue;
        }
        used.extend(list);
        out.push(GenGroup::List(list.clone()));
    }

    // 3. Disjoint Boolean cardinality constraints `sum(b) == p`.
    let vars: BTreeMap<_, _> = m
        .vars
        .iter()
        .enumerate()
        .filter(|(_, v)| !v.real && v.lo == 0. && v.hi == 1.)
        .map(|(k, v)| (v.node, k))
        .collect();
    for &i in &m.constraints {
        let n = &m.nodes[i];
        if !matches!(&n.op, Op::Call(s) if s == "==") {
            continue;
        }
        for (a, b) in [(0, 1), (1, 0)] {
            let lhs = &m.nodes[n.args[a]];
            if !matches!(&lhs.op, Op::Call(s) if s == "sum") {
                continue;
            }
            let Op::Constant(p) = m.nodes[n.args[b]].op else {
                continue;
            };
            if p < 0. || p.fract() != 0. || p > lhs.args.len() as f64 {
                continue;
            }
            let Some(ix) = lhs
                .args
                .iter()
                .map(|j| vars.get(j).copied())
                .collect::<Option<Vec<_>>>()
            else {
                continue;
            };
            if ix
                .iter()
                .any(|j| used.contains(j) || m.initial.contains_key(j))
                || ix.iter().collect::<HashSet<_>>().len() != ix.len()
            {
                continue;
            }
            used.extend(&ix);
            out.push(GenGroup::Card(ix, p as usize));
        }
    }

    // 4. All remaining scalar variables.
    out.extend(
        (0..m.vars.len())
            .filter(|i| !used.contains(i))
            .map(GenGroup::Scalar),
    );
    out
}

/// Write a partition assignment (`buckets[b]` holds items in list `group[b]`) into `x`.
fn write_partition(m: &Model, group: &[(usize, usize)], buckets: &[Vec<usize>], x: &mut [f64]) {
    let n = m.lists[group[0].0].len();
    let mut used = vec![false; n];
    for (b, &(l, c)) in group.iter().enumerate() {
        let items = &buckets[b];
        x[c] = items.len() as f64;
        used.fill(false);
        for &v in items {
            used[v] = true;
        }
        let rest = (0..n).filter(|&i| !used[i]);
        for (&slot, v) in m.lists[l].iter().zip(items.iter().copied().chain(rest)) {
            x[slot] = v as f64;
        }
    }
}

/// Read current partition buckets from decision vector `x`.
fn read_partition(m: &Model, group: &[(usize, usize)], x: &[f64]) -> Vec<Vec<usize>> {
    group
        .iter()
        .map(|&(l, c)| {
            let len = x[c] as usize;
            m.lists[l][..len].iter().map(|&p| x[p] as usize).collect()
        })
        .collect()
}

/// Compute minimal decision edits to transition a partition from current `x` to `next_buckets`.
fn partition_edits(
    m: &Model,
    group: &[(usize, usize)],
    touched_lists: &[usize],
    next_buckets: &[Vec<usize>],
    x: &[f64],
) -> Vec<(usize, f64)> {
    let n = m.lists[group[0].0].len();
    let mut used = vec![false; n];
    let mut edits = Vec::new();
    for &b in touched_lists {
        let (l, c) = group[b];
        let items = &next_buckets[b];
        let new_len = items.len() as f64;
        if x[c] != new_len {
            edits.push((c, new_len));
        }
        used.fill(false);
        for &v in items {
            used[v] = true;
        }
        let rest = (0..n).filter(|&i| !used[i]);
        for (&slot, v) in m.lists[l].iter().zip(items.iter().copied().chain(rest)) {
            let nv = v as f64;
            if x[slot] != nv {
                edits.push((slot, nv));
            }
        }
    }
    edits
}

impl GenGroup {
    fn init(&self, m: &Model, x: &mut [f64], rng: &mut Rng, start: usize) {
        match self {
            GenGroup::Scalar(i) => {
                let v = &m.vars[*i];
                x[*i] = if v.real {
                    v.lo + (v.hi - v.lo) * if start == 0 { 0.5 } else { rng.unit() }
                } else if start == 0 {
                    v.lo
                } else {
                    v.lo + rng.index((v.hi - v.lo) as usize + 1) as f64
                };
            }
            GenGroup::Card(ids, p) => {
                let mut ids = ids.clone();
                rng.shuffle(&mut ids);
                for &i in &ids[..*p] {
                    x[i] = 1.;
                }
            }
            GenGroup::List(ids) => {
                let mut cities = ids.clone();
                if start == 0
                    && let Some(hint) = m.hints.get(&ids[0])
                {
                    for (&i, &v) in ids.iter().zip(hint) {
                        x[i] = v as f64;
                    }
                } else {
                    rng.shuffle(&mut cities);
                    for (k, &i) in cities.iter().enumerate() {
                        x[i] = k as f64;
                    }
                }
            }
            GenGroup::Partition(_, group) => {
                let n = m.lists[group[0].0].len();
                let k = group.len();
                let mut items: Vec<usize> = (0..n).collect();
                rng.shuffle(&mut items);
                let mut buckets = vec![Vec::new(); k];
                for (idx, item) in items.into_iter().enumerate() {
                    let b = if start.is_multiple_of(2) {
                        idx % k
                    } else {
                        rng.index(k)
                    };
                    buckets[b].push(item);
                }
                write_partition(m, group, &buckets, x);
            }
        }
    }

    fn moves<'a>(
        &'a self,
        m: &'a Model,
        x: &'a [f64],
        scale: f64,
        couplings: &Couplings,
        rng: &mut Rng,
    ) -> Moves<'a> {
        let mut out: Vec<Vec<(usize, f64)>> = vec![];
        match self {
            GenGroup::Scalar(index) => {
                let i = *index;
                let v = &m.vars[i];
                let width = v.hi - v.lo;
                let mut choices = if v.real {
                    vec![
                        x[i] - width * scale,
                        x[i] + width * scale,
                        x[i] - width * scale * 0.25,
                        x[i] + width * scale * 0.25,
                        v.lo,
                        v.hi,
                    ]
                } else if width <= 32. {
                    (0..=width as usize).map(|j| v.lo + j as f64).collect()
                } else {
                    vec![
                        v.lo,
                        v.hi,
                        x[i] - 1.,
                        x[i] + 1.,
                        v.lo + rng.index(width as usize + 1) as f64,
                        (x[i] - width * scale).round(),
                        (x[i] + width * scale).round(),
                    ]
                };
                choices.retain(|&a| a >= v.lo && a <= v.hi && a != x[i]);
                out.extend(choices.into_iter().map(|a| vec![(i, a)]));
            }
            GenGroup::Card(ids, _) => {
                let (mut on, mut off): (Vec<_>, Vec<_>) =
                    ids.iter().copied().partition(|&i| x[i] == 1.);
                rng.shuffle(&mut on);
                rng.shuffle(&mut off);
                return Box::new(
                    (0..on.len() * off.len())
                        .map(move |k| vec![(on[k / off.len()], 0.), (off[k % off.len()], 1.)]),
                );
            }
            GenGroup::List(ids) => {
                let mut order: Vec<_> = (0..ids.len()).collect();
                rng.shuffle(&mut order);
                let n = order.len();
                return Box::new(
                    (0..n)
                        .flat_map(move |a| {
                            (a + 1..n).flat_map(move |b| [(a, b, false), (a, b, true)])
                        })
                        .filter_map(move |(a, b, reverse)| {
                            let i = order[a].min(order[b]);
                            let j = order[a].max(order[b]);
                            if !reverse {
                                return Some(vec![(ids[i], x[ids[j]]), (ids[j], x[ids[i]])]);
                            }
                            (j - i >= 3)
                                .then(|| (i..=j).map(|k| (ids[k], x[ids[j - (k - i)]])).collect())
                        }),
                );
            }
            GenGroup::Partition(gi, group) => {
                let mut buckets = read_partition(m, group, x);
                let k = group.len();
                let non_empty: Vec<usize> = (0..k).filter(|&b| !buckets[b].is_empty()).collect();
                if non_empty.is_empty() {
                    return Box::new(std::iter::empty());
                }
                // Generate a focused batch of 36 structural route/partition-preserving moves
                // WITH AUTOMATIC COUPLED BINARY REPAIRS (open/close warehouse/truck binaries atomically!):
                for _ in 0..36 {
                    let b1 = non_empty[rng.index(non_empty.len())];
                    let p1 = rng.index(buckets[b1].len());
                    match rng.index(6) {
                        0 if k >= 2 => {
                            let mut b2 = rng.index(k);
                            if b2 == b1 {
                                b2 = (b1 + 1) % k;
                            }
                            let item = buckets[b1].remove(p1);
                            let p2 = rng.index(buckets[b2].len() + 1);
                            buckets[b2].insert(p2, item);
                            let mut edits = partition_edits(m, group, &[b1, b2], &buckets, x);
                            append_coupled_bin_edits(
                                *gi,
                                &[b1, b2],
                                &buckets,
                                x,
                                couplings,
                                &mut edits,
                            );
                            buckets[b2].remove(p2);
                            buckets[b1].insert(p1, item);
                            if !edits.is_empty() {
                                out.push(edits);
                            }
                        }
                        1 if buckets[b1].len() >= 2 => {
                            let p2 = rng.index(buckets[b1].len());
                            if p1 != p2 {
                                let (lo, hi) = (p1.min(p2), p1.max(p2));
                                buckets[b1][lo..=hi].reverse();
                                let edits = partition_edits(m, group, &[b1], &buckets, x);
                                buckets[b1][lo..=hi].reverse();
                                if !edits.is_empty() {
                                    out.push(edits);
                                }
                            }
                        }
                        2 if non_empty.len() >= 2 => {
                            let b2 = non_empty[rng.index(non_empty.len())];
                            if b2 != b1 {
                                let p2 = rng.index(buckets[b2].len());
                                let a = buckets[b1][p1];
                                let b = buckets[b2][p2];
                                buckets[b1][p1] = b;
                                buckets[b2][p2] = a;
                                let edits = partition_edits(m, group, &[b1, b2], &buckets, x);
                                buckets[b1][p1] = a;
                                buckets[b2][p2] = b;
                                if !edits.is_empty() {
                                    out.push(edits);
                                }
                            }
                        }
                        3 if non_empty.len() >= 2 => {
                            // Inter-list 2-opt* tail exchange!
                            let b2 = non_empty[rng.index(non_empty.len())];
                            if b2 != b1 {
                                let p2 = rng.index(buckets[b2].len() + 1);
                                let t1: Vec<usize> = buckets[b1].drain(p1..).collect();
                                let t2: Vec<usize> = buckets[b2].drain(p2..).collect();
                                let l1 = buckets[b1].len();
                                let l2 = buckets[b2].len();
                                buckets[b1].extend_from_slice(&t2);
                                buckets[b2].extend_from_slice(&t1);
                                let mut edits = partition_edits(m, group, &[b1, b2], &buckets, x);
                                append_coupled_bin_edits(
                                    *gi,
                                    &[b1, b2],
                                    &buckets,
                                    x,
                                    couplings,
                                    &mut edits,
                                );
                                buckets[b1].truncate(l1);
                                buckets[b2].truncate(l2);
                                buckets[b1].extend(t1);
                                buckets[b2].extend(t2);
                                if !edits.is_empty() {
                                    out.push(edits);
                                }
                            }
                        }
                        4 if non_empty.len() >= 2 && buckets[b1].len() <= 8 => {
                            // Atomic Emptying + Coupled Facility/Truck Closure Move!
                            let b2 = non_empty[rng.index(non_empty.len())];
                            if b2 != b1 {
                                let moved: Vec<usize> = std::mem::take(&mut buckets[b1]);
                                let l2 = buckets[b2].len();
                                buckets[b2].extend_from_slice(&moved);
                                let mut edits = partition_edits(m, group, &[b1, b2], &buckets, x);
                                append_coupled_bin_edits(
                                    *gi,
                                    &[b1, b2],
                                    &buckets,
                                    x,
                                    couplings,
                                    &mut edits,
                                );
                                buckets[b2].truncate(l2);
                                buckets[b1] = moved;
                                if !edits.is_empty() {
                                    out.push(edits);
                                }
                            }
                        }
                        _ if !couplings.bin_to_routes.is_empty() => {
                            // Coupled Facility Closure / Swap: close one open facility binary and
                            // distribute ALL items from its routes to routes of other open facilities!
                            let open_bins: Vec<usize> = couplings
                                .bin_to_routes
                                .keys()
                                .copied()
                                .filter(|&b| x[b] > 0.5)
                                .collect();
                            if open_bins.len() >= 2 {
                                let b_close = open_bins[rng.index(open_bins.len())];
                                let close_routes: Vec<usize> = couplings.bin_to_routes[&b_close]
                                    .iter()
                                    .filter_map(|&(g, bi)| (g == *gi).then_some(bi))
                                    .collect();
                                let other_routes: Vec<usize> =
                                    (0..k).filter(|bi| !close_routes.contains(bi)).collect();
                                if !close_routes.is_empty() && !other_routes.is_empty() {
                                    let mut trial_b = buckets.clone();
                                    let mut touched = Vec::new();
                                    for &cr in &close_routes {
                                        if !trial_b[cr].is_empty() {
                                            touched.push(cr);
                                            let items = std::mem::take(&mut trial_b[cr]);
                                            for it in items {
                                                let dst =
                                                    other_routes[rng.index(other_routes.len())];
                                                if !touched.contains(&dst) {
                                                    touched.push(dst);
                                                }
                                                trial_b[dst].push(it);
                                            }
                                        }
                                    }
                                    if !touched.is_empty() {
                                        let mut edits =
                                            partition_edits(m, group, &touched, &trial_b, x);
                                        append_coupled_bin_edits(
                                            *gi, &touched, &trial_b, x, couplings, &mut edits,
                                        );
                                        if !edits.is_empty() {
                                            out.push(edits);
                                        }
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        rng.shuffle(&mut out);
        Box::new(out.into_iter())
    }
}

/// LocalSolver-inspired Autonomous Composite Metaheuristic over Kortral's incremental State:
/// - Auto-discovered route<->binary couplings + binary pair swaps
/// - Incremental DAG Ruin-and-Recreate on partitioned lists
/// - Embedded Reverse-Mode AD continuous polishing on mixed discrete+real models
/// - Late Acceptance Hill Climbing (LAHC) plateau escape
pub(super) fn descend(run: &mut Run<'_>) -> Result<()> {
    let mut rng = Rng(run.opt.seed);
    let groups = extract_groups(run.m);
    let couplings = detect_couplings(run.m);
    let interval_vars = extract_interval_vars(run.m);
    let mut order: Vec<_> = (0..groups.len()).collect();
    let has_real = !couplings.real_vars.is_empty();
    let has_mixed_reals = has_real && couplings.real_vars.len() < run.m.vars.len();
    let cs_opt = if has_mixed_reals {
        ContinuousSubgraph::build(run.m)
    } else {
        None
    };
    let mut ad_v_buf = if cs_opt.is_some() {
        vec![0.0; run.m.nodes.len()]
    } else {
        Vec::new()
    };
    let mut ad_adj_buf = if cs_opt.is_some() {
        vec![0.0; run.m.nodes.len()]
    } else {
        Vec::new()
    };
    let use_lahc = !run.opt.generic;
    let lahc_len: usize = 32;

    let timed = use_lahc && run.opt.time_limit.is_some();
    let mut start = 0usize;
    while (start < run.opt.starts || timed) && !run.done() {
        run.starts += 1;
        let mut x = vec![0.; run.m.vars.len()];
        if start >= 2
            && start.is_multiple_of(2)
            && !run.x.is_empty()
            && !run.m.routes.is_empty()
            && use_lahc
        {
            // Iterated Local Search (ILS): restart from current global best with targeted perturbation!
            x.copy_from_slice(&run.x);
            for g in &groups {
                if let GenGroup::Partition(_, group) = g {
                    let mut b = read_partition(run.m, group, &x);
                    let k = group.len();
                    let kicks = (run.m.lists[group[0].0].len() / 6).clamp(2, 8);
                    for _ in 0..kicks {
                        let ne: Vec<usize> = (0..k).filter(|&bi| !b[bi].is_empty()).collect();
                        if ne.is_empty() {
                            break;
                        }
                        let b1 = ne[rng.index(ne.len())];
                        let p1 = rng.index(b[b1].len());
                        let it = b[b1].remove(p1);
                        let b2 = rng.index(k);
                        let p2 = rng.index(b[b2].len() + 1);
                        b[b2].insert(p2, it);
                    }
                    write_partition(run.m, group, &b, &mut x);
                }
            }
        } else {
            for g in &groups {
                g.init(run.m, &mut x, &mut rng, start);
            }
        }
        // On composite models, ensure binaries coupled to initially non-empty routes start OPEN (`1.0`)!
        if use_lahc {
            for (&bin, routes) in &couplings.bin_to_routes {
                if !run.m.initial.contains_key(&bin)
                    && routes.iter().any(|&(gi, bi)| {
                        let (_, lv) = run.m.routes[gi][bi];
                        x[lv] > 0.0
                    })
                {
                    x[bin] = 1.0;
                }
            }
        }
        if start == 0 {
            for (&i, &v) in &run.m.initial {
                x[i] = v;
            }
        }
        start += 1;
        let mut cache = State::new(run.m, &x)?;
        let mut score = run.m.score(&cache.values)?;
        run.observe(&score, &x);
        let mut scale = 0.25;

        let mut history: Vec<Vec<f64>> = vec![score.clone(); lahc_len];
        let mut h_idx: usize = 0;
        let mut lahc_active = false;
        let mut non_improving_sweeps: usize = 0;
        let mut sweep_num: usize = 0;

        while !run.done() {
            sweep_num += 1;
            let mut moved = false;
            let mut strictly_improved = false;
            rng.shuffle(&mut order);
            for &i in &order {
                if run.done() {
                    break;
                }
                let mut accepted = None;
                let max_moves_per_group = if lahc_active { 64 } else { usize::MAX };
                for mv in groups[i]
                    .moves(run.m, &x, scale, &couplings, &mut rng)
                    .take(max_moves_per_group)
                {
                    if run.done() {
                        break;
                    }
                    let trial = cache.trial(&mv)?;
                    let strict = trial < score;
                    let accept = strict || (lahc_active && trial <= history[h_idx]);
                    cache.finish(accept);
                    if accept {
                        accepted = Some((mv, trial, strict));
                        break;
                    }
                    run.observe(&score, &x);
                }
                if let Some((mv, trial, strict)) = accepted {
                    for (k, v) in mv {
                        x[k] = v;
                    }
                    score = trial;
                    moved = true;
                    if strict {
                        strictly_improved = true;
                    }
                    run.observe(&score, &x);
                    if lahc_active {
                        if score < history[h_idx] {
                            history[h_idx].clone_from(&score);
                        }
                        h_idx = (h_idx + 1) % lahc_len;
                    }
                }
            }

            // Coupled Binary 2-Flip Swap moves on composite models (e.g. swap open warehouse under `sum(open) <= 2`!).
            if use_lahc
                && (!run.m.routes.is_empty() || has_mixed_reals)
                && !couplings.coupled_bin_pairs.is_empty()
                && !run.done()
            {
                let tries = couplings.coupled_bin_pairs.len().min(20);
                for _ in 0..tries {
                    let (a, b) =
                        couplings.coupled_bin_pairs[rng.index(couplings.coupled_bin_pairs.len())];
                    if (x[a] - x[b]).abs() > 0.5 {
                        let mv = vec![(a, 1.0 - x[a]), (b, 1.0 - x[b])];
                        let trial = cache.trial(&mv)?;
                        let strict = trial < score;
                        let accept = strict || (lahc_active && trial <= history[h_idx]);
                        cache.finish(accept);
                        if accept {
                            x[a] = mv[0].1;
                            x[b] = mv[1].1;
                            score = trial;
                            moved = true;
                            if strict {
                                strictly_improved = true;
                            }
                            run.observe(&score, &x);
                            break;
                        }
                        run.observe(&score, &x);
                    }
                }
            }

            // Composable Interval-Island Scheduling Moves (duration-preserving compaction, snapping & pair swaps)!
            if !interval_vars.is_empty()
                && sweep_num.is_multiple_of(2)
                && !run.done()
                && polish_intervals_composable(
                    run.m,
                    &interval_vars,
                    &mut x,
                    &mut cache,
                    &mut score,
                    run,
                    &mut rng,
                )?
            {
                moved = true;
                strictly_improved = true;
            }

            // Embedded Reverse-Mode AD Continuous Polish on mixed discrete+real composite models!
            if has_mixed_reals
                && sweep_num.is_multiple_of(3)
                && !run.done()
                && polish_reals_ad(
                    run.m,
                    &couplings.real_vars,
                    cs_opt.as_ref(),
                    &mut ad_v_buf,
                    &mut ad_adj_buf,
                    &mut x,
                    &mut cache,
                    &mut score,
                    run,
                )?
            {
                moved = true;
                strictly_improved = true;
            }

            // Incremental DAG Ruin-and-Recreate on composite partitioned list models!
            if use_lahc && !run.m.routes.is_empty() && sweep_num.is_multiple_of(4) && !run.done() {
                for (gi, g) in run.m.routes.iter().enumerate() {
                    if run.done() {
                        break;
                    }
                    if ruin_and_recreate_partition(
                        run.m, gi, g, &couplings, &mut x, &mut cache, &mut score, run, &mut rng,
                    )? {
                        moved = true;
                        strictly_improved = true;
                    }
                }
            }

            if strictly_improved {
                non_improving_sweeps = 0;
            } else {
                non_improving_sweeps += 1;
            }
            if !moved {
                if has_real && scale >= 1e-10 {
                    scale *= 0.5;
                    continue;
                }
                // Engage LAHC plateau escape when strict local descent stalls!
                if use_lahc && !lahc_active && groups.len() > 1 && run.opt.iterations >= 500 {
                    lahc_active = true;
                    for slot in &mut history {
                        slot.clone_from(&score);
                    }
                    non_improving_sweeps = 0;
                    continue;
                }
                break;
            }
            if lahc_active && non_improving_sweeps >= 24 {
                break;
            }
        }
        run.visits += cache.visits;
    }
    Ok(())
}
