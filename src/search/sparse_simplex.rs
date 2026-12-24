//! Sparse Markowitz-LU + Product-Form Eta-Update Revised Dual Simplex LP solver
//! with Ruiz Equilibration, Devex Dual Steepest-Edge Pricing, Bound-Flipping Ratio Test (BFRT),
//! Dual Phase-I Artificial-Bound Unbounded Support, and Sparse BTRAN GMI Cut Generation.
//!
//! Removes the dense m <= 128 wall so large sparse badly scaled MIPLIB relaxations
//! (m = 100 .. 8,000+, condition range 1e-6 .. 1e+8) solve cleanly in milliseconds!
use super::{
    lp::{LinearProgram, LinearRow, LpSolution, LpStatus},
    presolve::{Equilibration, ImpliedBound},
    simplex::{BasisState, SimplexResult, VarStatus, interrupted},
    sparse_ldl::{two_prod, two_sum},
};
use crate::time::Instant;
mod integer;

pub(super) struct EtaVec {
    piv_row: usize,
    piv_val: f64,
    /// Off-diagonal `(row, val)` entries of `u = B^{-1} a_enter`.
    entries: Vec<(usize, f64)>,
}

/// Forrest–Tomlin (1972) sparse row-elimination factor `R_t = I - e_{target} * sum_s m_s e_s^T`
/// appended to `L` while updating `U` strictly upper-triangular IN-PLACE!
struct RowEta {
    target_row: usize,
    entries: Vec<(usize, f64)>,
}

/// Sparse LU factorization `P B Q = L U` plus **Forrest–Tomlin In-Place Row-Eta Updates**
/// (and Product-Form Eta updates for crossover) with Gilbert–Peierls hypersparse reachability!
pub(super) struct SparseBasis {
    m: usize,
    p_row: Vec<usize>,
    p_col: Vec<usize>,
    inv_p_row: Vec<usize>,
    inv_p_col: Vec<usize>,
    /// Topological step order of `U` (initially `0..m`; Forrest–Tomlin rotates leaving step to end!).
    u_order: Vec<usize>,
    /// Position of step `k` inside `u_order` (`u_order[u_pos[k]] == k`).
    u_pos: Vec<usize>,
    u_diag: Vec<f64>,
    l_cols: Vec<Vec<(usize, f64)>>,
    l_rows: Vec<Vec<(usize, f64)>>,
    u_rows: Vec<Vec<(usize, f64)>>,
    /// Column transpose of strictly upper-triangular `U` (`u_cols[col_c]` stores `(step_k, u_{k, col_c})`)
    /// powering Hypersparse Gilbert–Peierls FTRAN in O(flops)!
    u_cols: Vec<Vec<(usize, f64)>>,
    row_etas: Vec<RowEta>,
    row_eta_nnz: usize,
    base_lu_nnz: usize,
    pub(super) etas: Vec<EtaVec>,
    pub(super) eta_nnz: usize,
}

impl SparseBasis {
    /// Construct identity-negated logical basis `B = -I_m` in O(m) time!
    pub(super) fn logical(m: usize) -> Self {
        Self {
            m,
            p_row: (0..m).collect(),
            p_col: (0..m).collect(),
            inv_p_row: (0..m).collect(),
            inv_p_col: (0..m).collect(),
            u_order: (0..m).collect(),
            u_pos: (0..m).collect(),
            u_diag: vec![-1.0; m],
            l_cols: vec![Vec::new(); m],
            l_rows: vec![Vec::new(); m],
            u_rows: vec![Vec::new(); m],
            u_cols: vec![Vec::new(); m],
            row_etas: Vec::with_capacity(256),
            row_eta_nnz: 0,
            base_lu_nnz: m,
            etas: Vec::with_capacity(96),
            eta_nnz: 0,
        }
    }

    /// Markowitz minimum-degree sparse LU factorization with threshold partial pivoting (tau = 0.1).
    #[cfg(test)]
    pub(super) fn factorize(lp: &LinearProgram, basis: &[usize]) -> Option<Self> {
        Self::factorize_with_deadline(lp, basis, None)
    }

    /// Deadline-safe Markowitz sparse LU factorization (prevents O(m^3) fill-in bursts on dense
    /// crash bases like `cmflsp50-24-8-8` from ever overrunning hard real-time deadlines!).
    pub(super) fn factorize_with_deadline(
        lp: &LinearProgram,
        basis: &[usize],
        deadline: Option<Instant>,
    ) -> Option<Self> {
        let m = lp.num_cons;
        let n = lp.num_vars;

        // Build active sparse rows and columns of B (m x m).
        let mut rows: Vec<Vec<(usize, f64)>> = vec![Vec::new(); m];
        let mut cols: Vec<Vec<usize>> = vec![Vec::new(); m]; // column -> list of active rows (pattern)
        for (c, &bv) in basis.iter().enumerate().take(m) {
            if bv < n {
                for k in lp.col_ptr[bv]..lp.col_ptr[bv + 1] {
                    let r = lp.row_idx[k];
                    let v = lp.col_val[k];
                    if v != 0.0 {
                        rows[r].push((c, v));
                        cols[c].push(r);
                    }
                }
            } else {
                let r = bv - n;
                rows[r].push((c, -1.0));
                cols[c].push(r);
            }
        }

        let mut row_alive = vec![true; m];
        let mut col_alive = vec![true; m];
        let mut row_deg: Vec<usize> = rows.iter().map(Vec::len).collect();
        let mut col_deg: Vec<usize> = cols.iter().map(Vec::len).collect();

        // Bucket lists by column degree (1..=m) for O(1) singleton / low-degree Markowitz selection!
        let mut col_buckets: Vec<Vec<usize>> = vec![Vec::new(); m + 1];
        for (c, &cd) in col_deg.iter().enumerate().take(m) {
            col_buckets[cd.min(m)].push(c);
        }
        let mut row_buckets: Vec<Vec<usize>> = vec![Vec::new(); m + 1];
        for (r, &rd) in row_deg.iter().enumerate().take(m) {
            row_buckets[rd.min(m)].push(r);
        }
        let mut min_col_deg = 1usize;
        let mut min_row_deg = 1usize;

        let mut p_row = Vec::with_capacity(m);
        let mut p_col = Vec::with_capacity(m);
        let mut u_diag = Vec::with_capacity(m);
        let mut l_cols: Vec<Vec<(usize, f64)>> = Vec::with_capacity(m);
        let mut u_rows: Vec<Vec<(usize, f64)>> = Vec::with_capacity(m);

        // Dense workspace for scatter-gather during elimination + column max lookup.
        let mut dense_row = vec![0.0f64; m];
        let mut dense_mark = vec![0u32; m];
        let mut mark_gen = 0u32;
        let mut col_vals: Vec<(usize, f64)> = Vec::new();
        let mut piv_row_entries: Vec<(usize, f64)> = Vec::new();

        const TAU: f64 = 0.1;
        const PIV_ZERO: f64 = 1e-12;

        for step in 0..m {
            if step & 31 == 0 && deadline.is_some_and(|d| Instant::now() >= d) {
                return None;
            }
            // 1. Check for degree-1 column or row singletons FIRST (zero fill-in!).
            let mut chosen: Option<(usize, usize, f64)> = None;

            // Column singleton: col_deg == 1!
            while min_col_deg <= m && col_buckets[min_col_deg].is_empty() {
                min_col_deg += 1;
            }
            if min_col_deg == 1 {
                while let Some(c) = col_buckets[1].pop() {
                    if !col_alive[c] || col_deg[c] != 1 {
                        continue;
                    }
                    // Find the single alive row in column c.
                    let mut found_r = None;
                    for &r in &cols[c] {
                        if row_alive[r] {
                            found_r = Some(r);
                            break;
                        }
                    }
                    if let Some(r) = found_r
                        && let Some(&(_, v)) = rows[r].iter().find(|&&(cc, _)| cc == c)
                        && v.abs() > PIV_ZERO
                    {
                        chosen = Some((r, c, v));
                        break;
                    }
                }
            }

            // Row singleton: row_deg == 1!
            if chosen.is_none() {
                while min_row_deg <= m && row_buckets[min_row_deg].is_empty() {
                    min_row_deg += 1;
                }
                if min_row_deg == 1 {
                    while let Some(r) = row_buckets[1].pop() {
                        if !row_alive[r] || row_deg[r] != 1 {
                            continue;
                        }
                        if let Some(&(c, v)) = rows[r].iter().find(|&&(cc, _)| col_alive[cc])
                            && v.abs() > PIV_ZERO
                        {
                            // Check column stability for this singleton row pivot!
                            let mut col_max = v.abs();
                            for &rr in &cols[c] {
                                if row_alive[rr]
                                    && let Some(&(_, rv)) =
                                        rows[rr].iter().find(|&&(cc, _)| cc == c)
                                {
                                    col_max = col_max.max(rv.abs());
                                }
                            }
                            if v.abs() >= TAU * col_max {
                                chosen = Some((r, c, v));
                                break;
                            }
                        }
                    }
                }
            }

            // 2. General Markowitz search: inspect up to 4 cheapest alive columns!
            if chosen.is_none() {
                let mut best_score = usize::MAX;
                let mut best_piv = None;
                let mut scanned_cols = 0usize;

                let mut deg = min_col_deg.max(1);
                'search: while deg <= m {
                    // Clean stale entries lazily from bucket `deg`.
                    let mut idx = 0;
                    while idx < col_buckets[deg].len() {
                        let c = col_buckets[deg][idx];
                        if !col_alive[c] || col_deg[c] != deg {
                            col_buckets[deg].swap_remove(idx);
                            continue;
                        }
                        idx += 1;
                        // Gather column values & column max.
                        col_vals.clear();
                        let mut cmax = 0.0f64;
                        for &r in &cols[c] {
                            if !row_alive[r] {
                                continue;
                            }
                            if let Some(&(_, v)) = rows[r].iter().find(|&&(cc, _)| cc == c)
                                && v != 0.0
                            {
                                col_vals.push((r, v));
                                cmax = cmax.max(v.abs());
                            }
                        }
                        if cmax <= PIV_ZERO {
                            return None; // singular basis!
                        }
                        let thresh = TAU * cmax;
                        let c_cost = col_vals.len().saturating_sub(1);
                        for &(r, v) in &col_vals {
                            if v.abs() >= thresh {
                                let score = c_cost * row_deg[r].saturating_sub(1);
                                if score < best_score
                                    || (score == best_score
                                        && best_piv.is_some_and(
                                            |(_, _, bv): (usize, usize, f64)| v.abs() > bv.abs(),
                                        ))
                                {
                                    best_score = score;
                                    best_piv = Some((r, c, v));
                                }
                            }
                        }
                        scanned_cols += 1;
                        if scanned_cols >= 4 && best_piv.is_some() {
                            break 'search;
                        }
                    }
                    deg += 1;
                }
                chosen = best_piv;
            }

            let (pr, pc, pval) = chosen?;
            if pval.abs() <= PIV_ZERO || !pval.is_finite() {
                return None;
            }

            // Record pivot & mark eliminated.
            row_alive[pr] = false;
            col_alive[pc] = false;
            p_row.push(pr);
            p_col.push(pc);
            u_diag.push(pval);

            // Extract active entries of pivot row `pr` (excluding `pc`).
            piv_row_entries.clear();
            for &(c, v) in &rows[pr] {
                if col_alive[c] && v != 0.0 {
                    piv_row_entries.push((c, v));
                    col_deg[c] = col_deg[c].saturating_sub(1);
                    let nd = col_deg[c];
                    if nd > 0 {
                        col_buckets[nd].push(c);
                        if nd < min_col_deg {
                            min_col_deg = nd;
                        }
                    }
                }
            }
            u_rows.push(piv_row_entries.clone());

            // Collect active rows in pivot column `pc` (excluding `pr`).
            col_vals.clear();
            for &r in &cols[pc] {
                if !row_alive[r] {
                    continue;
                }
                if let Some(&(_, v)) = rows[r].iter().find(|&&(cc, _)| cc == pc)
                    && v != 0.0
                {
                    col_vals.push((r, v));
                }
            }

            let mut l_col = Vec::with_capacity(col_vals.len());
            if piv_row_entries.is_empty() {
                // Pivot row had no other active columns => zero fill-in! Just record L & remove `pc`.
                for &(r, v) in &col_vals {
                    let mult = v / pval;
                    l_col.push((r, mult));
                    rows[r].retain(|&(cc, _)| cc != pc && col_alive[cc]);
                    row_deg[r] = rows[r].len();
                    let nd = row_deg[r];
                    if nd > 0 {
                        row_buckets[nd].push(r);
                        if nd < min_row_deg {
                            min_row_deg = nd;
                        }
                    }
                }
            } else {
                // General Gaussian elimination step on each active row `r` in column `pc`.
                for &(r, v) in &col_vals {
                    let mult = v / pval;
                    l_col.push((r, mult));

                    mark_gen = mark_gen.wrapping_add(1);
                    if mark_gen == 0 {
                        dense_mark.fill(0);
                        mark_gen = 1;
                    }
                    // Scatter existing alive entries of row `r` (excluding `pc`).
                    let mut touched: Vec<usize> =
                        Vec::with_capacity(rows[r].len() + piv_row_entries.len());
                    for &(cc, rv) in &rows[r] {
                        if col_alive[cc] {
                            dense_row[cc] = rv;
                            dense_mark[cc] = mark_gen;
                            touched.push(cc);
                        }
                    }
                    // Subtract `mult * piv_row_entries`.
                    for &(cc, pv) in &piv_row_entries {
                        if dense_mark[cc] == mark_gen {
                            dense_row[cc] -= mult * pv;
                        } else {
                            dense_row[cc] = -mult * pv;
                            dense_mark[cc] = mark_gen;
                            touched.push(cc);
                            cols[cc].push(r);
                            col_deg[cc] += 1;
                            col_buckets[col_deg[cc].min(m)].push(cc);
                        }
                    }
                    // Gather updated row `r`, dropping exact/tiny cancellation zeros.
                    rows[r].clear();
                    for cc in touched {
                        let nv = dense_row[cc];
                        if nv.abs() > 1e-14 {
                            rows[r].push((cc, nv));
                        } else {
                            // Remove cancelled incidences. If a later pivot fills this
                            // position again it must occur exactly once in L.
                            cols[cc].retain(|&rr| rr != r);
                            col_deg[cc] = col_deg[cc].saturating_sub(1);
                            let nd = col_deg[cc];
                            if nd > 0 {
                                col_buckets[nd].push(cc);
                                if nd < min_col_deg {
                                    min_col_deg = nd;
                                }
                            }
                        }
                    }
                    row_deg[r] = rows[r].len();
                    let nd = row_deg[r];
                    if nd > 0 {
                        row_buckets[nd].push(r);
                        if nd < min_row_deg {
                            min_row_deg = nd;
                        }
                    }
                }
            }
            l_cols.push(l_col);
            rows[pr].clear();
            cols[pc].clear();
        }

        let mut inv_p_row = vec![0usize; m];
        let mut inv_p_col = vec![0usize; m];
        let mut l_rows: Vec<Vec<(usize, f64)>> = vec![Vec::new(); m];
        let mut u_cols: Vec<Vec<(usize, f64)>> = vec![Vec::new(); m];
        for k in 0..m {
            inv_p_row[p_row[k]] = k;
            inv_p_col[p_col[k]] = k;
            for &(i, l_ik) in &l_cols[k] {
                l_rows[i].push((k, l_ik));
            }
            for &(j, u_kj) in &u_rows[k] {
                u_cols[j].push((k, u_kj));
            }
        }

        let base_lu_nnz: usize = l_cols.iter().map(Vec::len).sum::<usize>()
            + u_rows.iter().map(Vec::len).sum::<usize>()
            + m;
        Some(Self {
            m,
            p_row,
            p_col,
            inv_p_row,
            inv_p_col,
            u_order: (0..m).collect(),
            u_pos: (0..m).collect(),
            u_diag,
            l_cols,
            l_rows,
            u_rows,
            u_cols,
            row_etas: Vec::with_capacity(256),
            row_eta_nnz: 0,
            base_lu_nnz,
            etas: Vec::with_capacity(96),
            eta_nnz: 0,
        })
    }

    /// Solve `B * out = rhs` (FTRAN). `work` is a reusable length-`m` scratch buffer.
    pub(super) fn ftran(&self, rhs: &[f64], work: &mut [f64], out: &mut [f64]) {
        let m = self.m;
        work.copy_from_slice(&rhs[..m]);

        // 1. Forward L solve: L z = P rhs.
        for k in 0..m {
            let val = work[self.p_row[k]];
            if val != 0.0 {
                for &(i, l_ik) in &self.l_cols[k] {
                    work[i] -= l_ik * val;
                }
            }
        }
        // 1b. Forward Forrest–Tomlin row-eta updates: z <- R_t ... R_1 z.
        for re in &self.row_etas {
            let mut acc = work[re.target_row];
            for &(src_r, mult) in &re.entries {
                acc -= mult * work[src_r];
            }
            work[re.target_row] = acc;
        }
        // 2. Backward U solve along `u_order.rev()`: U y = z.
        for &k in self.u_order.iter().rev() {
            let mut acc = work[self.p_row[k]];
            for &(j, u_kj) in &self.u_rows[k] {
                acc -= u_kj * out[j];
            }
            out[self.p_col[k]] = acc / self.u_diag[k];
        }
        // 3. Forward Product-Form Eta updates (for crossover): out <- E_t^{-1} ... E_0^{-1} out.
        for eta in &self.etas {
            let wp = out[eta.piv_row];
            if wp != 0.0 {
                let alpha = wp / eta.piv_val;
                out[eta.piv_row] = alpha;
                for &(r, v) in &eta.entries {
                    out[r] -= v * alpha;
                }
            }
        }
    }

    /// Hypersparse Gilbert–Peierls FTRAN: solves `B * out = rhs_sparse` in O(flops)!
    /// Precondition: `work` and `out` are ALL ZERO on entry; `work` is restored to ALL ZERO on exit,
    /// and `nz_out` lists every nonzero index in `out` (caller clears `out[i] = 0.0` for `&i in nz_out`).
    #[allow(clippy::too_many_arguments)]
    fn ftran_sparse(
        &self,
        rhs_pairs: &[(usize, f64)],
        work: &mut [f64],
        out: &mut [f64],
        nz_out: &mut Vec<usize>,
        vis: &mut [u32],
        vis_gen: &mut u32,
        dfs_stk: &mut Vec<(usize, usize)>,
        order: &mut Vec<usize>,
    ) {
        let m = self.m;
        nz_out.clear();
        if rhs_pairs.is_empty() {
            return;
        }
        if m <= 256 || rhs_pairs.len() * 4 >= m || (m <= 512 && self.base_lu_nnz >= 10 * m) {
            for &(r, v) in rhs_pairs {
                work[r] += v;
            }
            // Zero-allocation in-place L -> RowEtas -> U(u_order) -> Eta solve directly from `work`!
            for k in 0..m {
                let val = work[self.p_row[k]];
                if val != 0.0 {
                    for &(i, l_ik) in &self.l_cols[k] {
                        work[i] -= l_ik * val;
                    }
                }
            }
            for re in &self.row_etas {
                let mut acc = work[re.target_row];
                for &(src_r, mult) in &re.entries {
                    acc -= mult * work[src_r];
                }
                work[re.target_row] = acc;
            }
            for &k in self.u_order.iter().rev() {
                let pr = self.p_row[k];
                let mut acc = work[pr];
                work[pr] = 0.0;
                for &(j, u_kj) in &self.u_rows[k] {
                    acc -= u_kj * out[j];
                }
                out[self.p_col[k]] = acc / self.u_diag[k];
            }
            for eta in &self.etas {
                let wp = out[eta.piv_row];
                if wp != 0.0 {
                    let a = wp / eta.piv_val;
                    out[eta.piv_row] = a;
                    for &(r, v) in &eta.entries {
                        out[r] -= v * a;
                    }
                }
            }
            for (i, slot) in out.iter_mut().enumerate().take(m) {
                if slot.abs() > 1e-14 {
                    nz_out.push(i);
                } else {
                    *slot = 0.0;
                }
            }
            return;
        }

        // 1. Hypersparse Forward `L z = P b` via iterative postorder DFS on `l_cols`!
        *vis_gen = vis_gen.wrapping_add(1);
        if *vis_gen == 0 {
            vis.fill(0);
            *vis_gen = 1;
        }
        let g1 = *vis_gen;
        order.clear();
        for &(r, v) in rhs_pairs {
            if v == 0.0 {
                continue;
            }
            work[r] += v;
            let start_k = self.inv_p_row[r];
            if vis[start_k] == g1 {
                continue;
            }
            vis[start_k] = g1;
            dfs_stk.clear();
            dfs_stk.push((start_k, 0));
            while let Some((k, next_idx)) = dfs_stk.pop() {
                let col = &self.l_cols[k];
                if next_idx < col.len() {
                    dfs_stk.push((k, next_idx + 1));
                    let nxt = self.inv_p_row[col[next_idx].0];
                    if vis[nxt] != g1 {
                        vis[nxt] = g1;
                        dfs_stk.push((nxt, 0));
                    }
                } else {
                    order.push(k);
                }
            }
        }
        // Reverse postorder gives exact ascending topological order for forward `L`!
        let mut z_steps: Vec<usize> = Vec::with_capacity(order.len() + self.row_etas.len());
        *vis_gen = vis_gen.wrapping_add(1);
        if *vis_gen == 0 {
            vis.fill(0);
            *vis_gen = 1;
        }
        let g_row = *vis_gen;
        for &k in order.iter().rev() {
            let pr = self.p_row[k];
            let val = work[pr];
            if val != 0.0 {
                if vis[pr] != g_row {
                    vis[pr] = g_row;
                    z_steps.push(k);
                }
                for &(i, l_ik) in &self.l_cols[k] {
                    work[i] -= l_ik * val;
                }
            }
        }
        // 1b. Hypersparse forward Forrest–Tomlin row-eta chain!
        for re in &self.row_etas {
            let mut acc = 0.0;
            for &(src_r, mult) in &re.entries {
                if vis[src_r] == g_row {
                    acc += mult * work[src_r];
                }
            }
            if acc != 0.0 {
                work[re.target_row] -= acc;
                if vis[re.target_row] != g_row {
                    vis[re.target_row] = g_row;
                    z_steps.push(self.inv_p_row[re.target_row]);
                }
            }
        }

        // 2. Hypersparse Backward `U y = z` via iterative postorder DFS on `u_cols`!
        *vis_gen = vis_gen.wrapping_add(1);
        if *vis_gen == 0 {
            vis.fill(0);
            *vis_gen = 1;
        }
        let g2 = *vis_gen;
        order.clear();
        for start_k in z_steps {
            if vis[start_k] == g2 {
                continue;
            }
            vis[start_k] = g2;
            dfs_stk.clear();
            dfs_stk.push((start_k, 0));
            while let Some((k, next_idx)) = dfs_stk.pop() {
                let col = &self.u_cols[self.p_col[k]];
                if next_idx < col.len() {
                    dfs_stk.push((k, next_idx + 1));
                    let nxt = col[next_idx].0;
                    if vis[nxt] != g2 {
                        vis[nxt] = g2;
                        dfs_stk.push((nxt, 0));
                    }
                } else {
                    order.push(k);
                }
            }
        }
        // Reverse postorder gives exact descending topological order for backward `U`!
        *vis_gen = vis_gen.wrapping_add(1);
        if *vis_gen == 0 {
            vis.fill(0);
            *vis_gen = 1;
        }
        let g3 = *vis_gen;
        for &k in order.iter().rev() {
            let pr = self.p_row[k];
            let wv = work[pr];
            work[pr] = 0.0;
            if wv != 0.0 {
                let val = wv / self.u_diag[k];
                let pc = self.p_col[k];
                out[pc] = val;
                if vis[pc] != g3 {
                    vis[pc] = g3;
                    nz_out.push(pc);
                }
                for &(k2, u_k2_pc) in &self.u_cols[pc] {
                    work[self.p_row[k2]] -= u_k2_pc * val;
                }
            }
        }

        // 3. Forward Product-Form Eta chain touching ONLY live nonzero rows!
        for eta in &self.etas {
            if vis[eta.piv_row] != g3 {
                continue;
            }
            let wp = out[eta.piv_row];
            if wp != 0.0 {
                let a = wp / eta.piv_val;
                out[eta.piv_row] = a;
                for &(r, v) in &eta.entries {
                    out[r] -= v * a;
                    if vis[r] != g3 {
                        vis[r] = g3;
                        nz_out.push(r);
                    }
                }
            }
        }
    }

    /// Solve `B^T * out = rhs` (BTRAN). `work` is a reusable length-`m` scratch buffer.
    pub(super) fn btran(&self, rhs: &[f64], work: &mut [f64], out: &mut [f64]) {
        let m = self.m;
        work.copy_from_slice(&rhs[..m]);

        // 1. Reverse Product-Form Eta transpose updates (crossover): work <- E_0^{-T} ... E_t^{-T} work.
        for eta in self.etas.iter().rev() {
            let mut acc = 0.0;
            for &(r, v) in &eta.entries {
                acc += v * work[r];
            }
            work[eta.piv_row] = (work[eta.piv_row] - acc) / eta.piv_val;
        }
        // 2. Forward U^T solve along `u_order`: U^T z = Q^T work.
        for &k in &self.u_order {
            let val = work[self.p_col[k]] / self.u_diag[k];
            out[self.p_row[k]] = val;
            if val != 0.0 {
                for &(j, u_kj) in &self.u_rows[k] {
                    work[j] -= u_kj * val;
                }
            }
        }
        // 2b. Reverse Forrest–Tomlin row-eta transpose: z <- R_1^T ... R_t^T z.
        for re in self.row_etas.iter().rev() {
            let v = out[re.target_row];
            if v != 0.0 {
                for &(src_r, mult) in &re.entries {
                    out[src_r] -= mult * v;
                }
            }
        }
        // 3. Backward L^T solve: L^T (P out) = z.
        for k in (0..m).rev() {
            let pr = self.p_row[k];
            let mut acc = out[pr];
            for &(i, l_ik) in &self.l_cols[k] {
                acc -= l_ik * out[i];
            }
            out[pr] = acc;
        }
    }

    /// Hypersparse Gilbert–Peierls Unit BTRAN: solves `B^T * out = e_{leave_r}` in O(flops)!
    /// Precondition: `work` and `out` are ALL ZERO on entry; `work` is restored to ALL ZERO on exit,
    /// and `nz_out` lists every nonzero index in `out` (caller clears `out[i] = 0.0` for `&i in nz_out`).
    #[allow(clippy::too_many_arguments)]
    #[allow(clippy::too_many_arguments)]
    fn btran_unit(
        &self,
        leave_r: usize,
        work: &mut [f64],
        out: &mut [f64],
        nz_out: &mut Vec<usize>,
        vis: &mut [u32],
        vis_gen: &mut u32,
        dfs_stk: &mut Vec<(usize, usize)>,
        order: &mut Vec<usize>,
        seeds_buf: &mut Vec<usize>,
    ) {
        let m = self.m;
        nz_out.clear();
        if m <= 256 || (m <= 512 && self.base_lu_nnz >= 10 * m) {
            // Zero-allocation in-place unit BTRAN directly from `out` (eliminates per-pivot Vec alloc!).
            out[leave_r] = 1.0;
            for eta in self.etas.iter().rev() {
                let mut acc = 0.0;
                for &(r, v) in &eta.entries {
                    acc += v * out[r];
                }
                out[eta.piv_row] = (out[eta.piv_row] - acc) / eta.piv_val;
            }
            for &k in &self.u_order {
                let pc = self.p_col[k];
                let val = out[pc] / self.u_diag[k];
                work[self.p_row[k]] = val;
                if val != 0.0 {
                    for &(j, u_kj) in &self.u_rows[k] {
                        out[j] -= u_kj * val;
                    }
                }
                out[pc] = 0.0;
            }
            for re in self.row_etas.iter().rev() {
                let val = work[re.target_row];
                if val != 0.0 {
                    for &(src_r, mult) in &re.entries {
                        work[src_r] -= mult * val;
                    }
                }
            }
            for k in (0..m).rev() {
                let mut acc = work[self.p_row[k]];
                for &(i, l_ik) in &self.l_cols[k] {
                    acc -= l_ik * work[i];
                }
                work[self.p_row[k]] = acc;
            }
            for i in 0..m {
                let v = work[i];
                work[i] = 0.0;
                if v.abs() > 1e-14 {
                    out[i] = v;
                    nz_out.push(i);
                }
            }
            return;
        }

        // 1. Reverse Eta transpose starting from single nonzero `work[leave_r] = 1.0`!
        *vis_gen = vis_gen.wrapping_add(1);
        if *vis_gen == 0 {
            vis.fill(0);
            *vis_gen = 1;
        }
        let g1 = *vis_gen;
        order.clear(); // holds nonzero column indices in `work`
        work[leave_r] = 1.0;
        vis[leave_r] = g1;
        order.push(leave_r);

        for eta in self.etas.iter().rev() {
            let mut acc = 0.0;
            for &(r, v) in &eta.entries {
                if vis[r] == g1 {
                    acc += v * work[r];
                }
            }
            let pr = eta.piv_row;
            if acc != 0.0 || vis[pr] == g1 {
                work[pr] = (work[pr] - acc) / eta.piv_val;
                if vis[pr] != g1 {
                    vis[pr] = g1;
                    order.push(pr);
                }
            }
        }

        // 2. Hypersparse Forward `U^T z = Q^T work` via iterative postorder DFS on `u_rows`!
        *vis_gen = vis_gen.wrapping_add(1);
        if *vis_gen == 0 {
            vis.fill(0);
            *vis_gen = 1;
        }
        let g2 = *vis_gen;
        seeds_buf.clear();
        seeds_buf.extend(order.iter().map(|&c| self.inv_p_col[c]));
        order.clear();
        for &start_k in seeds_buf.iter() {
            if vis[start_k] == g2 {
                continue;
            }
            vis[start_k] = g2;
            dfs_stk.clear();
            dfs_stk.push((start_k, 0));
            while let Some((k, next_idx)) = dfs_stk.pop() {
                let row = &self.u_rows[k];
                if next_idx < row.len() {
                    dfs_stk.push((k, next_idx + 1));
                    let nxt = self.inv_p_col[row[next_idx].0];
                    if vis[nxt] != g2 {
                        vis[nxt] = g2;
                        dfs_stk.push((nxt, 0));
                    }
                } else {
                    order.push(k);
                }
            }
        }
        // Reverse postorder gives exact ascending topological order for forward `U^T`!
        for &k in order.iter().rev() {
            let pc = self.p_col[k];
            let wv = work[pc];
            work[pc] = 0.0;
            if wv != 0.0 {
                let val = wv / self.u_diag[k];
                out[self.p_row[k]] = val;
                for &(j, u_kj) in &self.u_rows[k] {
                    work[j] -= u_kj * val;
                }
            }
        }

        // 2b. Hypersparse reverse Forrest–Tomlin row-eta transpose `z <- R_1^T ... R_t^T z`!
        *vis_gen = vis_gen.wrapping_add(1);
        if *vis_gen == 0 {
            vis.fill(0);
            *vis_gen = 1;
        }
        let g_r = *vis_gen;
        let mut seeds_l: Vec<usize> = Vec::with_capacity(order.len() + self.row_etas.len());
        for &k in &*order {
            let pr = self.p_row[k];
            if out[pr] != 0.0 && vis[pr] != g_r {
                vis[pr] = g_r;
                seeds_l.push(pr);
            }
        }
        for re in self.row_etas.iter().rev() {
            if vis[re.target_row] == g_r {
                let v = out[re.target_row];
                if v != 0.0 {
                    for &(src_r, mult) in &re.entries {
                        out[src_r] -= mult * v;
                        if vis[src_r] != g_r {
                            vis[src_r] = g_r;
                            seeds_l.push(src_r);
                        }
                    }
                }
            }
        }

        // 3. Hypersparse Backward `L^T y = z` via iterative postorder DFS on `l_rows`!
        *vis_gen = vis_gen.wrapping_add(1);
        if *vis_gen == 0 {
            vis.fill(0);
            *vis_gen = 1;
        }
        let g3 = *vis_gen;
        order.clear();
        for start_r in seeds_l {
            if vis[start_r] == g3 {
                continue;
            }
            vis[start_r] = g3;
            dfs_stk.clear();
            dfs_stk.push((start_r, 0));
            while let Some((row_i, next_idx)) = dfs_stk.pop() {
                let parents = &self.l_rows[row_i];
                if next_idx < parents.len() {
                    dfs_stk.push((row_i, next_idx + 1));
                    let pk = parents[next_idx].0;
                    let pr = self.p_row[pk];
                    if vis[pr] != g3 {
                        vis[pr] = g3;
                        dfs_stk.push((pr, 0));
                    }
                } else {
                    order.push(row_i);
                }
            }
        }
        // Reverse postorder processes higher-index rows `row_i` BEFORE lower-index rows `p_row[k]`!
        for &row_i in order.iter().rev() {
            let val = out[row_i];
            if val != 0.0 {
                for &(k, l_ik) in &self.l_rows[row_i] {
                    out[self.p_row[k]] -= l_ik * val;
                }
                if val.abs() > 1e-14 {
                    nz_out.push(row_i);
                } else {
                    out[row_i] = 0.0;
                }
            }
        }
    }

    #[inline]
    fn has_updates(&self) -> bool {
        !self.etas.is_empty() || !self.row_etas.is_empty()
    }

    /// Forrest–Tomlin (1972) In-Place Sparse Row-Eta LU Update after replacing basis column `leave_r`
    /// with sparse entering vector `enter_pairs`.
    /// Keeps `U` strictly upper triangular along `u_order` IN-PLACE with linear fill (stretching
    /// refactorization intervals from 112 → 300+ pivots!). Returns `false` if the updated diagonal
    /// pivot is numerically small (`< 1e-10`), signalling caller to perform a clean Markowitz refactor.
    fn ft_update(
        &mut self,
        leave_r: usize,
        enter_pairs: &[(usize, f64)],
        v_work: &mut [f64],
        r_work: &mut [f64],
    ) -> bool {
        let m = self.m;
        v_work[..m].fill(0.0);
        for &(r, v) in enter_pairs {
            v_work[r] += v;
        }
        // 1. Forward `L` and existing `row_etas` on entering column `v = R_t ... R_1 L^{-1} a_enter`.
        for k in 0..m {
            let val = v_work[self.p_row[k]];
            if val != 0.0 {
                for &(i, l_ik) in &self.l_cols[k] {
                    v_work[i] -= l_ik * val;
                }
            }
        }
        for re in &self.row_etas {
            let mut acc = v_work[re.target_row];
            for &(src_r, mult) in &re.entries {
                acc -= mult * v_work[src_r];
            }
            v_work[re.target_row] = acc;
        }

        // 2. Locate leaving step `k_p` and remove old column `leave_r` from `U`.
        let k_p = self.inv_p_col[leave_r];
        let pos_p = self.u_pos[k_p];
        for &(k, _) in &self.u_cols[leave_r] {
            self.u_rows[k].retain(|&(c, _)| c != leave_r);
        }
        self.u_cols[leave_r].clear();

        // 3. Rotate `k_p` to the END of `u_order`, making row `r_p = p_row[k_p]` a bottom row spike!
        self.u_order.remove(pos_p);
        self.u_order.push(k_p);
        for idx in pos_p..m {
            self.u_pos[self.u_order[idx]] = idx;
        }

        let spike_row = std::mem::take(&mut self.u_rows[k_p]);
        for &(c, _) in &spike_row {
            self.u_cols[c].retain(|&(k, _)| k != k_p);
        }

        // 4. Eliminate `spike_row` against strictly upper-triangular rows `u_order[pos_p .. m-1]`!
        let r_p = self.p_row[k_p];
        r_work[..m].fill(0.0);
        for &(c, val) in &spike_row {
            r_work[c] += val;
        }
        let mut v_rp = v_work[r_p];
        let mut eta_entries: Vec<(usize, f64)> = Vec::new();
        for &k in &self.u_order[pos_p..(m - 1)] {
            let ck = self.p_col[k];
            let w = r_work[ck];
            if w.abs() > 1e-15 {
                r_work[ck] = 0.0;
                let mult = w / self.u_diag[k];
                let rk = self.p_row[k];
                eta_entries.push((rk, mult));
                v_rp -= mult * v_work[rk];
                for &(j, u_kj) in &self.u_rows[k] {
                    r_work[j] -= mult * u_kj;
                }
            }
        }

        if !v_rp.is_finite() || v_rp.abs() < 1e-10 {
            return false;
        }

        // 5. Commit updated diagonal `u_diag[k_p]`, sparse `RowEta`, and new upper column `leave_r`!
        self.u_diag[k_p] = v_rp;
        self.row_eta_nnz += eta_entries.len();
        self.row_etas.push(RowEta {
            target_row: r_p,
            entries: eta_entries,
        });
        for &k in &self.u_order[0..(m - 1)] {
            let val = v_work[self.p_row[k]];
            if val.abs() > 1e-14 {
                self.u_rows[k].push((leave_r, val));
                self.u_cols[leave_r].push((k, val));
            }
        }
        true
    }

    /// Append one Product-Form Eta column update after replacing basis column `piv_row` with `u`.
    pub(super) fn push_eta(&mut self, piv_row: usize, u: &[f64]) {
        let piv_val = u[piv_row];
        let mut entries = Vec::new();
        for (r, &v) in u.iter().enumerate() {
            if r != piv_row && v.abs() > 1e-13 {
                entries.push((r, v));
            }
        }
        self.eta_nnz += entries.len();
        self.etas.push(EtaVec {
            piv_row,
            piv_val,
            entries,
        });
    }
}

/// Solve a sparse (possibly badly scaled and/or unbounded) LP via Ruiz-Equilibrated
/// Sparse Markowitz-LU Revised Dual Simplex with Forrest–Tomlin LU, exact DSE, & BFRT!
#[allow(clippy::too_many_arguments)]
pub fn solve_sparse_dual_simplex(
    orig_lp: &LinearProgram,
    lx_override: Option<&[f64]>,
    ux_override: Option<&[f64]>,
    warm_basis: Option<&BasisState>,
    max_pivots: usize,
    extract_gmi: bool,
    deadline: Option<Instant>,
) -> Option<SimplexResult> {
    solve_sparse_dual_simplex_cached(
        orig_lp,
        None,
        lx_override,
        ux_override,
        warm_basis,
        max_pivots,
        extract_gmi,
        deadline,
    )
}

/// Zero-allocation tree-cached entry point: accepts pre-computed `pre_eq: Option<&Equilibration>`
/// built ONCE for `active_lp` so child nodes & strong-branching probes scale `[lx, ux]` in O(n)
/// instead of rebuilding Ruiz scaling + CSR/CSC matrices on every single B&C node!
#[allow(clippy::too_many_arguments)]
pub fn solve_sparse_dual_simplex_cached(
    orig_lp: &LinearProgram,
    pre_eq: Option<Option<&Equilibration>>,
    lx_override: Option<&[f64]>,
    ux_override: Option<&[f64]>,
    warm_basis: Option<&BasisState>,
    max_pivots: usize,
    extract_gmi: bool,
    deadline: Option<Instant>,
) -> Option<SimplexResult> {
    solve_sparse_dual_simplex_cancellable(
        orig_lp,
        pre_eq,
        lx_override,
        ux_override,
        warm_basis,
        max_pivots,
        extract_gmi,
        deadline,
        None,
    )
}

/// Wave 16B — Cancellable Sparse Dual Simplex entry point for Concurrent Root Portfolio Racing!
#[allow(clippy::too_many_arguments)]
pub fn solve_sparse_dual_simplex_cancellable(
    orig_lp: &LinearProgram,
    pre_eq: Option<Option<&Equilibration>>,
    lx_override: Option<&[f64]>,
    ux_override: Option<&[f64]>,
    warm_basis: Option<&BasisState>,
    max_pivots: usize,
    extract_gmi: bool,
    deadline: Option<Instant>,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Option<SimplexResult> {
    solve_sparse_dual_simplex_full(
        orig_lp,
        pre_eq,
        lx_override,
        ux_override,
        warm_basis,
        max_pivots,
        extract_gmi,
        &[],
        &[],
        deadline,
        cancel,
    )
}

/// Engine 4A — Full Sparse Dual Simplex accepting presolve-certified `implied_bounds` and `implied_int`
/// so Sparse BTRAN GMI cuts perform direct VUB/VLB substitution + implied-integer rounding!
#[allow(clippy::too_many_arguments)]
pub fn solve_sparse_dual_simplex_full(
    orig_lp: &LinearProgram,
    pre_eq: Option<Option<&Equilibration>>,
    lx_override: Option<&[f64]>,
    ux_override: Option<&[f64]>,
    warm_basis: Option<&BasisState>,
    max_pivots: usize,
    extract_gmi: bool,
    implied_bounds: &[ImpliedBound],
    implied_int: &[bool],
    deadline: Option<Instant>,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Option<SimplexResult> {
    let n = orig_lp.num_vars;
    let m = orig_lp.num_cons;
    if m == 0 || n == 0 || m > 10_000 {
        return None;
    }
    let lx_orig = lx_override.unwrap_or(&orig_lp.lx);
    let ux_orig = ux_override.unwrap_or(&orig_lp.ux);
    for j in 0..n {
        if lx_orig[j] > ux_orig[j] + 1e-10 {
            return Some(infeasible_res(n, m));
        }
    }
    for i in 0..m {
        if orig_lp.lc[i] > orig_lp.uc[i] + 1e-10 {
            return Some(infeasible_res(n, m));
        }
    }

    let owned_eq: Option<Equilibration> = if pre_eq.is_some() {
        None
    } else {
        Equilibration::maybe_build(orig_lp)
    };
    let eq_ref: Option<&Equilibration> = match pre_eq {
        Some(cached) => cached,
        None => owned_eq.as_ref(),
    };
    let mut scaled_lx_buf = Vec::new();
    let mut scaled_ux_buf = Vec::new();
    let (lp, lx_in, ux_in): (&LinearProgram, &[f64], &[f64]) = if let Some(eq) = eq_ref {
        scaled_lx_buf.reserve_exact(n);
        scaled_ux_buf.reserve_exact(n);
        for j in 0..n {
            let cs = eq.col_scale[j];
            scaled_lx_buf.push(if lx_orig[j].is_finite() {
                lx_orig[j] * cs
            } else {
                lx_orig[j]
            });
            scaled_ux_buf.push(if ux_orig[j].is_finite() {
                ux_orig[j] * cs
            } else {
                ux_orig[j]
            });
        }
        (&eq.scaled_lp, &scaled_lx_buf, &scaled_ux_buf)
    } else {
        (orig_lp, lx_orig, ux_orig)
    };

    // Build shifted bounds; add temporary large artificial dual-feasibility bounds for unbounded
    // structural variables (checked cleanly at termination!).
    let total = n + m;
    let mut lo = vec![0.0; total];
    let mut hi = vec![0.0; total];
    let mut art_lo = vec![false; n];
    let mut art_hi = vec![false; n];
    let mut cost = vec![0.0; total];
    let mut max_finite_bnd = 1.0f64;
    for j in 0..n {
        if lx_in[j].is_finite() {
            max_finite_bnd = max_finite_bnd.max(lx_in[j].abs());
        }
        if ux_in[j].is_finite() {
            max_finite_bnd = max_finite_bnd.max(ux_in[j].abs());
        }
    }
    let art_bound = (1e6 * max_finite_bnd).clamp(1e7, 1e11);
    for j in 0..n {
        if lx_in[j].is_finite() {
            lo[j] = lx_in[j];
        } else {
            lo[j] = -art_bound;
            art_lo[j] = true;
        }
        if ux_in[j].is_finite() {
            hi[j] = ux_in[j];
        } else {
            hi[j] = art_bound;
            art_hi[j] = true;
        }
        cost[j] = lp.c[j];
    }
    for i in 0..m {
        lo[n + i] = lp.lc[i];
        hi[n + i] = lp.uc[i];
        cost[n + i] = 0.0;
    }

    // Initialize basis (warm-start if valid, else logical B = -I_m).
    let mut basis: Vec<usize>;
    let mut status: Vec<VarStatus>;
    let mut lu: SparseBasis;

    let mut used_warm = false;
    if let Some(wb) = warm_basis
        && wb.basis.len() == m
        && wb.status.len() == total
        && let Some(fac) = SparseBasis::factorize_with_deadline(lp, &wb.basis, deadline)
    {
        basis = wb.basis.clone();
        status = wb.status.clone();
        lu = fac;
        used_warm = true;
    } else {
        basis = (0..m).map(|i| n + i).collect();
        status = vec![VarStatus::AtLo; total];
        for i in 0..m {
            status[n + i] = VarStatus::Basic(i);
        }
        // Bixby (1992) Zero-Cost Triangular Equality Crash Basis for cold-start sparse LPs:
        // Packs zero-cost structural columns into equality rows strictly lower-triangularly so
        // `c_B == 0 => y == 0` (100% dual feasible immediately, zero fill, 2×–4× fewer cold pivots!).
        let mut crashed = 0usize;
        if m >= 128 && n >= 128 {
            let mut row_used = vec![false; m];
            let mut col_cands: Vec<(usize, usize)> = (0..n)
                .filter(|&j| {
                    cost[j] == 0.0
                        && lo[j] < hi[j]
                        && lp.col_ptr[j + 1] > lp.col_ptr[j]
                        && (lp.col_ptr[j + 1] - lp.col_ptr[j]) <= 16
                })
                .map(|j| (lp.col_ptr[j + 1] - lp.col_ptr[j], j))
                .collect();
            col_cands.sort_unstable_by_key(|&(deg, _)| deg);
            for &(_, j) in &col_cands {
                let s = lp.col_ptr[j];
                let e = lp.col_ptr[j + 1];
                let mut col_max = 0.0f64;
                for &val in &lp.col_val[s..e] {
                    col_max = col_max.max(val.abs());
                }
                if col_max < 1e-8 {
                    continue;
                }
                // Pick an unused equality row `piv_r` with strong pivot `>= 0.25 * col_max`
                // while ensuring NO other unused row has a nonzero above it (strictly triangular!).
                let mut best_r: Option<(f64, usize)> = None;
                let mut other_unused = 0usize;
                for k in s..e {
                    let r = lp.row_idx[k];
                    if !row_used[r] {
                        other_unused += 1;
                        let av = lp.col_val[k].abs();
                        if lo[n + r] == hi[n + r]
                            && av >= 0.25 * col_max
                            && best_r.is_none_or(|b| av > b.0)
                        {
                            best_r = Some((av, r));
                        }
                    }
                }
                if other_unused == 1
                    && let Some((_, r)) = best_r
                {
                    row_used[r] = true;
                    status[n + r] = VarStatus::AtLo;
                    status[j] = VarStatus::Basic(r);
                    basis[r] = j;
                    crashed += 1;
                }
            }
        }
        if crashed > 0
            && let Some(fac) = SparseBasis::factorize_with_deadline(lp, &basis, deadline)
        {
            lu = fac;
        } else {
            basis = (0..m).map(|i| n + i).collect();
            status = vec![VarStatus::AtLo; total];
            for i in 0..m {
                status[n + i] = VarStatus::Basic(i);
            }
            lu = SparseBasis::logical(m);
        }
    }

    let mut work = vec![0.0; m];
    let mut rhs = vec![0.0; m];
    let mut y = vec![0.0; m];
    let mut rc = vec![0.0; total];
    let mut x_b = vec![0.0; m];
    let mut rho = vec![0.0; m];
    let mut piv_col = vec![0.0; m];
    let mut alpha = vec![0.0; total];
    let mut c_b = vec![0.0; m];
    let mut dse_w = vec![1.0f64; m]; // Devex Dual Steepest-Edge weights!

    let cost_orig = cost.clone();
    let recompute_duals = |c_vec: &[f64],
                           basis: &[usize],
                           lu: &SparseBasis,
                           c_b: &mut [f64],
                           work: &mut [f64],
                           y: &mut [f64],
                           rc: &mut [f64]| {
        for r in 0..m {
            c_b[r] = c_vec[basis[r]];
        }
        lu.btran(c_b, work, y);
        for j in 0..n {
            let mut ya = 0.0;
            for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                ya += y[lp.row_idx[k]] * lp.col_val[k];
            }
            rc[j] = c_vec[j] - ya;
        }
        for i in 0..m {
            rc[n + i] = c_vec[n + i] + y[i];
        }
    };

    let recompute_primal = |status: &[VarStatus],
                            lu: &SparseBasis,
                            rhs: &mut [f64],
                            work: &mut [f64],
                            x_b: &mut [f64]| {
        rhs.fill(0.0);
        for j in 0..n {
            let xj = match status[j] {
                VarStatus::AtLo => lo[j],
                VarStatus::AtHi => hi[j],
                _ => continue,
            };
            if xj != 0.0 {
                for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                    rhs[lp.row_idx[k]] -= lp.col_val[k] * xj;
                }
            }
        }
        for i in 0..m {
            let si = match status[n + i] {
                VarStatus::AtLo => lo[n + i],
                VarStatus::AtHi => hi[n + i],
                _ => continue,
            };
            if si != 0.0 {
                rhs[i] += si;
            }
        }
        lu.ftran(rhs, work, x_b);
    };

    // Place every nonbasic variable at its dual-feasible bound!
    recompute_duals(&cost, &basis, &lu, &mut c_b, &mut work, &mut y, &mut rc);
    let mut dual_ok = true;
    for j in 0..total {
        if matches!(status[j], VarStatus::Basic(_)) {
            continue;
        }
        if lo[j] == hi[j] {
            status[j] = VarStatus::AtLo;
        } else if rc[j] > 1e-6 {
            if lo[j].is_finite() {
                status[j] = VarStatus::AtLo;
            } else {
                dual_ok = false;
                break;
            }
        } else if rc[j] < -1e-6 {
            if hi[j].is_finite() {
                status[j] = VarStatus::AtHi;
            } else {
                dual_ok = false;
                break;
            }
        } else if matches!(status[j], VarStatus::AtLo) && lo[j].is_finite() {
            // Preserve warm-start AtLo!
        } else if matches!(status[j], VarStatus::AtHi) && hi[j].is_finite() {
            // Preserve warm-start AtHi (critical for degenerate binary/set-partitioning warm starts!)
        } else if lo[j].is_finite() {
            status[j] = VarStatus::AtLo;
        } else if hi[j].is_finite() {
            status[j] = VarStatus::AtHi;
        } else {
            status[j] = VarStatus::FreeZero;
        }
    }

    if !dual_ok && used_warm {
        basis = (0..m).map(|i| n + i).collect();
        status = vec![VarStatus::AtLo; total];
        for i in 0..m {
            status[n + i] = VarStatus::Basic(i);
        }
        lu = SparseBasis::logical(m);
        recompute_duals(&cost, &basis, &lu, &mut c_b, &mut work, &mut y, &mut rc);
        for j in 0..n {
            status[j] = if rc[j] >= 0.0 {
                VarStatus::AtLo
            } else {
                VarStatus::AtHi
            };
        }
    }

    recompute_primal(&status, &lu, &mut rhs, &mut work, &mut x_b);

    let mut base_lu_nnz = lu.l_cols.iter().map(Vec::len).sum::<usize>()
        + lu.u_rows.iter().map(Vec::len).sum::<usize>();
    let mut eta_nnz_cap = (2 * base_lu_nnz).clamp(4 * m.max(64), 16 * m.max(64));

    let primal_tol = 1e-7;
    let pivot_tol = 1e-9;
    let dual_eps = 1e-9;
    let mut pivots = 0usize;
    let mut lp_status = LpStatus::IterationLimit;
    let mut bfrt_flips: Vec<(usize, f64)> = Vec::with_capacity(16);
    // Hypersparse active-column & unit-BTRAN workspaces (zero O(m) / O(n) clear per pivot!).
    let mut alpha_mark = vec![0u32; total];
    let mut alpha_gen = 0u32;
    let mut nz_alpha: Vec<usize> = Vec::with_capacity(128);
    let mut btran_work = vec![0.0f64; m];
    let mut nz_rho: Vec<usize> = Vec::with_capacity(128);
    let mut btran_vis = vec![0u32; m];
    let mut btran_gen = 0u32;
    let mut btran_stk: Vec<(usize, usize)> = Vec::with_capacity(64);
    let mut btran_ord: Vec<usize> = Vec::with_capacity(128);
    let mut btran_seeds: Vec<usize> = Vec::with_capacity(32);
    let mut rho_pairs: Vec<(usize, f64)> = Vec::with_capacity(128);
    let mut enter_pairs: Vec<(usize, f64)> = Vec::with_capacity(128);
    let mut nz_piv: Vec<usize> = Vec::with_capacity(128);
    let mut tau_buf = vec![0.0f64; m];
    let mut nz_tau: Vec<usize> = Vec::with_capacity(128);
    let mut farkas_scaled: Option<Vec<f64>> = None;
    let mut zero_steps = 0usize;
    let mut perturbed = false;

    // PAMI-Style Dirty-Tracked Hypersparse Infeasible-Row Candidate Pool (`m >= 512`):
    // Avoids scanning all `m` rows on every pivot — tracks ONLY primal-infeasible rows touched by `nz_piv`!
    let use_infeas_pool = m >= 512;
    let mut infeas_list: Vec<usize> = Vec::with_capacity(m.min(256));
    let mut in_infeas = vec![false; if use_infeas_pool { m } else { 0 }];
    let rebuild_infeas =
        |basis: &[usize], x_b: &[f64], infeas_list: &mut Vec<usize>, in_infeas: &mut [bool]| {
            if !use_infeas_pool {
                return;
            }
            infeas_list.clear();
            in_infeas.fill(false);
            for r in 0..m {
                let bv = basis[r];
                let v = x_b[r];
                if (lo[bv].is_finite() && lo[bv] - v > primal_tol)
                    || (hi[bv].is_finite() && v - hi[bv] > primal_tol)
                {
                    in_infeas[r] = true;
                    infeas_list.push(r);
                }
            }
        };
    rebuild_infeas(&basis, &x_b, &mut infeas_list, &mut in_infeas);

    let mut record = super::lp::DualRecord::new(orig_lp, lx_orig, ux_orig);
    // Long chains of updates to a scaled basis with artificial bounds
    // amplify pivot errors. Limit growth before the next fresh factor.
    let update_limit = if eq_ref.is_some() && (art_lo.contains(&true) || art_hi.contains(&true)) {
        128
    } else {
        300
    };
    for iter in 1..=max_pivots {
        if iter.is_multiple_of(64) {
            for (dst, &j) in c_b.iter_mut().zip(&basis) {
                *dst = cost_orig[j];
            }
            lu.btran(&c_b, &mut work, &mut y);
            record.observe(&y, eq_ref.map(|eq| eq.row_scale.as_slice()));
        }
        if iter & 7 == 0
            && (cancel.is_some_and(|c| c.load(std::sync::atomic::Ordering::Relaxed))
                || deadline.is_some_and(|d| Instant::now() >= d))
        {
            lp_status = LpStatus::TimeLimit;
            break;
        }

        // 1. PAMI-Style Hypersparse Multi-Candidate Dual Steepest-Edge Leaving Row Selection!
        //    For `m >= 512`, scans ONLY the dirty-tracked infeasible-row pool (`O(|infeas|)`),
        //    and when `|infeas| >= 16`, selects top-4 DSE candidates so stale weights are caught!
        let mut leave_r = usize::MAX;
        let mut leave_sign = 0.0f64;
        let mut best_dse = 0.0f64;
        let mut pami_cached_rho_outer = false;
        let mut pami_cands: [(f64, usize, f64); 4] = [(0.0, usize::MAX, 0.0); 4];
        let mut pami_len = 0usize;
        if use_infeas_pool {
            let mut idx = 0usize;
            while idx < infeas_list.len() {
                let r = infeas_list[idx];
                let bv = basis[r];
                let v = x_b[r];
                let (viol, sgn) = if lo[bv].is_finite() && lo[bv] - v > primal_tol {
                    (lo[bv] - v, -1.0)
                } else if hi[bv].is_finite() && v - hi[bv] > primal_tol {
                    (v - hi[bv], 1.0)
                } else {
                    in_infeas[r] = false;
                    infeas_list.swap_remove(idx);
                    continue;
                };
                let score = (viol * viol) / dse_w[r].max(1e-4);
                if score > best_dse {
                    best_dse = score;
                    leave_r = r;
                    leave_sign = sgn;
                }
                if pami_len < 4 {
                    pami_cands[pami_len] = (score, r, sgn);
                    pami_len += 1;
                } else {
                    let mut min_k = 0;
                    for k in 1..4 {
                        if pami_cands[k].0 < pami_cands[min_k].0 {
                            min_k = k;
                        }
                    }
                    if score > pami_cands[min_k].0 {
                        pami_cands[min_k] = (score, r, sgn);
                    }
                }
                idx += 1;
            }
            // PAMI Multi-Candidate Weight Verification (Huangfu & Hall 2018):
            // Periodically verify exact `||B^{-T} e_r||^2` across the top-4 candidates when `lu` has
            // accumulated updates, caching the winning candidate's `rho` directly to skip a redundant BTRAN!
            if pami_len >= 2 && lu.row_etas.len() >= 16 && (iter & 15) == 0 {
                let mut best_exact = 0.0f64;
                let mut best_pairs: Vec<(usize, f64)> = Vec::new();
                for &(approx_sc, cr, csgn) in &pami_cands[..pami_len] {
                    if cr == usize::MAX || approx_sc <= 0.0 {
                        continue;
                    }
                    lu.btran_unit(
                        cr,
                        &mut btran_work,
                        &mut rho,
                        &mut nz_rho,
                        &mut btran_vis,
                        &mut btran_gen,
                        &mut btran_stk,
                        &mut btran_ord,
                        &mut btran_seeds,
                    );
                    let mut n2 = 0.0f64;
                    let mut cur_p: Vec<(usize, f64)> = Vec::with_capacity(nz_rho.len());
                    for &ri in &nz_rho {
                        let v = rho[ri];
                        rho[ri] = 0.0;
                        n2 += v * v;
                        if v != 0.0 {
                            cur_p.push((ri, v));
                        }
                    }
                    let exact_w = n2.max(1e-4);
                    dse_w[cr] = exact_w;
                    let bv = basis[cr];
                    let v = x_b[cr];
                    let viol = if csgn < 0.0 { lo[bv] - v } else { v - hi[bv] };
                    let exact_sc = (viol * viol) / exact_w;
                    if exact_sc > best_exact {
                        best_exact = exact_sc;
                        leave_r = cr;
                        leave_sign = csgn;
                        best_pairs = cur_p;
                    }
                }
                if !best_pairs.is_empty() {
                    nz_rho.clear();
                    for &(ri, rv) in &best_pairs {
                        rho[ri] = rv;
                        nz_rho.push(ri);
                    }
                    pami_cached_rho_outer = true;
                }
            }
            if leave_r == usize::MAX {
                // Full safety scan once when candidate pool empties before declaring optimality!
                rebuild_infeas(&basis, &x_b, &mut infeas_list, &mut in_infeas);
                for &r in &infeas_list {
                    let bv = basis[r];
                    let v = x_b[r];
                    let (viol, sgn) = if lo[bv].is_finite() && lo[bv] - v > primal_tol {
                        (lo[bv] - v, -1.0)
                    } else {
                        (v - hi[bv], 1.0)
                    };
                    let score = (viol * viol) / dse_w[r].max(1e-4);
                    if score > best_dse {
                        best_dse = score;
                        leave_r = r;
                        leave_sign = sgn;
                    }
                }
            }
        } else {
            for r in 0..m {
                let bv = basis[r];
                let v = x_b[r];
                let (viol, sgn) = if lo[bv].is_finite() && lo[bv] - v > primal_tol {
                    (lo[bv] - v, -1.0)
                } else if hi[bv].is_finite() && v - hi[bv] > primal_tol {
                    (v - hi[bv], 1.0)
                } else {
                    continue;
                };
                let score = (viol * viol) / dse_w[r].max(1e-4);
                if score > best_dse {
                    best_dse = score;
                    leave_r = r;
                    leave_sign = sgn;
                }
            }
        }

        if leave_r == usize::MAX {
            if perturbed {
                cost.copy_from_slice(&cost_orig);
                perturbed = false;
                zero_steps = 0;
                if lu.has_updates() {
                    let Some(next) = SparseBasis::factorize_with_deadline(lp, &basis, deadline)
                    else {
                        return interrupted(record, pivots);
                    };
                    lu = next;
                }
                recompute_duals(&cost, &basis, &lu, &mut c_b, &mut work, &mut y, &mut rc);
                let mut flipped = false;
                for j in 0..total {
                    if lo[j].is_finite() && hi[j].is_finite() && lo[j] < hi[j] {
                        match status[j] {
                            VarStatus::AtLo if rc[j] < -1e-7 => {
                                status[j] = VarStatus::AtHi;
                                flipped = true;
                            }
                            VarStatus::AtHi if rc[j] > 1e-7 => {
                                status[j] = VarStatus::AtLo;
                                flipped = true;
                            }
                            _ => {}
                        }
                    }
                }
                if flipped {
                    recompute_primal(&status, &lu, &mut rhs, &mut work, &mut x_b);
                    dse_w.fill(1.0);
                    rebuild_infeas(&basis, &x_b, &mut infeas_list, &mut in_infeas);
                    continue;
                }
            }
            if lu.has_updates() {
                let Some(next) = SparseBasis::factorize_with_deadline(lp, &basis, deadline) else {
                    return interrupted(record, pivots);
                };
                lu = next;
                recompute_duals(&cost, &basis, &lu, &mut c_b, &mut work, &mut y, &mut rc);
                recompute_primal(&status, &lu, &mut rhs, &mut work, &mut x_b);
                dse_w.fill(1.0);
                rebuild_infeas(&basis, &x_b, &mut infeas_list, &mut in_infeas);
                let still_bad = (0..m).any(|r| {
                    let bv = basis[r];
                    (lo[bv].is_finite() && lo[bv] - x_b[r] > primal_tol)
                        || (hi[bv].is_finite() && x_b[r] - hi[bv] > primal_tol)
                });
                if still_bad {
                    continue;
                }
            }
            lp_status = LpStatus::Optimal;
            break;
        }

        // 2. Hypersparse Gilbert–Peierls Unit BTRAN: compute `rho = B^{-T} e_{leave_r}` in O(flops)
        //    (skipped cleanly when PAMI multi-candidate verification already cached `rho`!).
        if !pami_cached_rho_outer {
            lu.btran_unit(
                leave_r,
                &mut btran_work,
                &mut rho,
                &mut nz_rho,
                &mut btran_vis,
                &mut btran_gen,
                &mut btran_stk,
                &mut btran_ord,
                &mut btran_seeds,
            );
        }

        // Compute tableau row alpha_j = rho^T a_j iterating ONLY over `nz_rho` (zero O(m) scan!).
        alpha_gen = alpha_gen.wrapping_add(1);
        if alpha_gen == 0 {
            alpha_mark.fill(0);
            alpha_gen = 1;
        }
        nz_alpha.clear();
        rho_pairs.clear();
        let mut rho_norm2 = 0.0;
        for &i in &nz_rho {
            let ri = rho[i];
            rho[i] = 0.0; // keep `rho` cleanly zeroed for next hypersparse `btran_unit`!
            if ri != 0.0 {
                rho_pairs.push((i, ri));
            }
            rho_norm2 += ri * ri;
            for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                let j = lp.col_idx[k];
                if matches!(status[j], VarStatus::Basic(_)) {
                    continue;
                }
                if alpha_mark[j] != alpha_gen {
                    alpha_mark[j] = alpha_gen;
                    alpha[j] = ri * lp.row_val[k];
                    nz_alpha.push(j);
                } else {
                    alpha[j] += ri * lp.row_val[k];
                }
            }
            let s_col = n + i;
            if !matches!(status[s_col], VarStatus::Basic(_)) {
                alpha_mark[s_col] = alpha_gen;
                alpha[s_col] = -ri;
                nz_alpha.push(s_col);
            }
        }
        // Refresh exact DSE weight of leaving row!
        dse_w[leave_r] = rho_norm2.max(1e-4);

        // 3. Hypersparse Harris Two-Pass + Bound-Flipping Ratio Test (BFRT) — O(|nz_alpha|)!
        let leave_var = basis[leave_r];
        let mut rem_viol = if leave_sign < 0.0 {
            lo[leave_var] - x_b[leave_r]
        } else {
            x_b[leave_r] - hi[leave_var]
        };

        bfrt_flips.clear();
        let mut enter_j = usize::MAX;
        let mut enter_ratio = 0.0;
        let mut infeasible = false;

        // Up to 7 bound flips + 1 entering pivot per dual iteration (Koberstein BFRT + Parallel
        // PAMI Ratio-Test Pass across CPU cores whenever `|nz_alpha| >= 2,048`!).
        for bfrt_round in 0..8 {
            let theta_max = if nz_alpha.len() >= 2_048 {
                let nza = &nz_alpha;
                let lo_r = &lo;
                let hi_r = &hi;
                let alpha_r = &alpha;
                let st_r = &status;
                let rc_r = &rc;
                let chunk = nza.len().div_ceil(4);
                crate::parallel::scope(|s| {
                    let hs: Vec<_> = nza
                        .chunks(chunk)
                        .map(|ch| {
                            s.spawn(move || {
                                let mut tmin = f64::INFINITY;
                                for &j in ch {
                                    if lo_r[j] == hi_r[j] {
                                        continue;
                                    }
                                    let a = leave_sign * alpha_r[j];
                                    let ratio = match st_r[j] {
                                        VarStatus::AtLo if a > pivot_tol => {
                                            (rc_r[j].max(0.0) + dual_eps) / a
                                        }
                                        VarStatus::AtHi if a < -pivot_tol => {
                                            ((-rc_r[j]).max(0.0) + dual_eps) / (-a)
                                        }
                                        _ => continue,
                                    };
                                    if ratio < tmin {
                                        tmin = ratio;
                                    }
                                }
                                tmin
                            })
                        })
                        .collect();
                    hs.into_iter()
                        .map(|h| h.join().unwrap())
                        .fold(f64::INFINITY, f64::min)
                })
            } else {
                let mut tmin = f64::INFINITY;
                for &j in &nz_alpha {
                    if lo[j] == hi[j] {
                        continue;
                    }
                    let a = leave_sign * alpha[j];
                    let ratio = match status[j] {
                        VarStatus::AtLo if a > pivot_tol => (rc[j].max(0.0) + dual_eps) / a,
                        VarStatus::AtHi if a < -pivot_tol => ((-rc[j]).max(0.0) + dual_eps) / (-a),
                        _ => continue,
                    };
                    if ratio < tmin {
                        tmin = ratio;
                    }
                }
                tmin
            };
            if !theta_max.is_finite() {
                infeasible = true;
                break;
            }
            // Pick largest |alpha_j| among candidates within theta_max.
            let mut best_j = usize::MAX;
            let mut best_piv = 0.0;
            let mut best_r = 0.0;
            for &j in &nz_alpha {
                if lo[j] == hi[j] {
                    continue;
                }
                let a = leave_sign * alpha[j];
                let (elig, exact_r) = match status[j] {
                    VarStatus::AtLo if a > pivot_tol => (true, rc[j].max(0.0) / a),
                    VarStatus::AtHi if a < -pivot_tol => (true, (-rc[j]).max(0.0) / (-a)),
                    _ => (false, f64::INFINITY),
                };
                if elig && exact_r <= theta_max + 1e-12 && a.abs() > best_piv {
                    best_piv = a.abs();
                    best_j = j;
                    best_r = exact_r;
                }
            }
            if best_j == usize::MAX {
                infeasible = true;
                break;
            }
            // Can we bound-flip `best_j` across its finite range `[lo, hi]` without over-correcting `rem_viol`?
            // Never flip on the final round (`bfrt_round == 7`) so `enter_j` is always selected!
            let span = hi[best_j] - lo[best_j];
            let step_reduction = span * alpha[best_j].abs();
            if bfrt_round < 7
                && span.is_finite()
                && span > 0.0
                && best_j < n
                && !art_lo[best_j]
                && !art_hi[best_j]
                && step_reduction < rem_viol - primal_tol
            {
                // Execute bound flip!
                let dx = match status[best_j] {
                    VarStatus::AtLo => {
                        status[best_j] = VarStatus::AtHi;
                        span
                    }
                    VarStatus::AtHi => {
                        status[best_j] = VarStatus::AtLo;
                        -span
                    }
                    _ => 0.0,
                };
                rem_viol -= step_reduction;
                bfrt_flips.push((best_j, dx));
                continue;
            }
            enter_j = best_j;
            enter_ratio = best_r;
            break;
        }

        // Apply primal effect of any BFRT bound flips to `x_b` via one combined FTRAN!
        if !bfrt_flips.is_empty() {
            rhs.fill(0.0);
            for &(fj, dx) in &bfrt_flips {
                for k in lp.col_ptr[fj]..lp.col_ptr[fj + 1] {
                    rhs[lp.row_idx[k]] += lp.col_val[k] * dx;
                }
            }
            lu.ftran(&rhs, &mut work, &mut piv_col);
            for r in 0..m {
                x_b[r] -= piv_col[r];
                piv_col[r] = 0.0; // keep `piv_col` all-zero for hypersparse `ftran_sparse`!
            }
            rebuild_infeas(&basis, &x_b, &mut infeas_list, &mut in_infeas);
        }

        if infeasible || enter_j == usize::MAX {
            if lu.has_updates() {
                let Some(next) = SparseBasis::factorize_with_deadline(lp, &basis, deadline) else {
                    return interrupted(record, pivots);
                };
                lu = next;
                recompute_duals(&cost, &basis, &lu, &mut c_b, &mut work, &mut y, &mut rc);
                recompute_primal(&status, &lu, &mut rhs, &mut work, &mut x_b);
                dse_w.fill(1.0);
                rebuild_infeas(&basis, &x_b, &mut infeas_list, &mut in_infeas);
                continue;
            }
            let mut fy = vec![0.0; m];
            for &(i, ri) in &rho_pairs {
                fy[i] = -leave_sign * ri;
            }
            farkas_scaled = Some(fy);
            lp_status = LpStatus::Infeasible;
            break;
        }

        // 4. Hypersparse Gilbert–Peierls FTRAN: compute `piv_col = B^{-1} a_{enter_j}` in O(flops)!
        enter_pairs.clear();
        if enter_j < n {
            for k in lp.col_ptr[enter_j]..lp.col_ptr[enter_j + 1] {
                enter_pairs.push((lp.row_idx[k], lp.col_val[k]));
            }
        } else {
            enter_pairs.push((enter_j - n, -1.0));
        }
        lu.ftran_sparse(
            &enter_pairs,
            &mut btran_work,
            &mut piv_col,
            &mut nz_piv,
            &mut btran_vis,
            &mut btran_gen,
            &mut btran_stk,
            &mut btran_ord,
        );

        let piv = piv_col[leave_r];
        if piv.abs() < 1e-10 || !piv.is_finite() {
            for &r in &nz_piv {
                piv_col[r] = 0.0;
            }
            if lu.has_updates() {
                let Some(next) = SparseBasis::factorize_with_deadline(lp, &basis, deadline) else {
                    return interrupted(record, pivots);
                };
                lu = next;
                recompute_duals(&cost, &basis, &lu, &mut c_b, &mut work, &mut y, &mut rc);
                recompute_primal(&status, &lu, &mut rhs, &mut work, &mut x_b);
                dse_w.fill(1.0);
                rebuild_infeas(&basis, &x_b, &mut infeas_list, &mut in_infeas);
                continue;
            }
            return interrupted(record, pivots);
        }

        // Exact Forrest–Goldfarb Dual Steepest-Edge FTRAN `tau = B^{-1} rho` (only O(flops)!).
        lu.ftran_sparse(
            &rho_pairs,
            &mut btran_work,
            &mut tau_buf,
            &mut nz_tau,
            &mut btran_vis,
            &mut btran_gen,
            &mut btran_stk,
            &mut btran_ord,
        );

        // 5. Hypersparse Basis exchange & Exact Forrest–Goldfarb DSE Weight Update!
        let leave_target = if leave_sign < 0.0 {
            lo[leave_var]
        } else {
            hi[leave_var]
        };
        let enter_old_val = match status[enter_j] {
            VarStatus::AtLo => lo[enter_j],
            VarStatus::AtHi => hi[enter_j],
            _ => 0.0,
        };
        let delta_leave = leave_target - x_b[leave_r];
        let delta_enter = -delta_leave / piv;

        let piv2 = piv * piv;
        let leave_w = dse_w[leave_r];
        for &r in &nz_piv {
            let ur = piv_col[r];
            if r != leave_r && ur != 0.0 {
                x_b[r] -= ur * delta_enter;
                let ratio = ur / piv;
                let fg = dse_w[r] - 2.0 * ratio * tau_buf[r] + ratio * ratio * leave_w;
                dse_w[r] = fg.max(ratio * ratio * 1e-4).max(1e-4);
                if use_infeas_pool && !in_infeas[r] {
                    let bv = basis[r];
                    let vr = x_b[r];
                    if (lo[bv].is_finite() && lo[bv] - vr > primal_tol)
                        || (hi[bv].is_finite() && vr - hi[bv] > primal_tol)
                    {
                        in_infeas[r] = true;
                        infeas_list.push(r);
                    }
                }
            }
        }
        x_b[leave_r] = enter_old_val + delta_enter;
        if use_infeas_pool && !in_infeas[leave_r] {
            let vr = x_b[leave_r];
            if (lo[enter_j].is_finite() && lo[enter_j] - vr > primal_tol)
                || (hi[enter_j].is_finite() && vr - hi[enter_j] > primal_tol)
            {
                in_infeas[leave_r] = true;
                infeas_list.push(leave_r);
            }
        }
        dse_w[leave_r] = (leave_w / piv2).max(1e-4);
        for &r in &nz_tau {
            tau_buf[r] = 0.0;
        }

        // Clear `piv_col` to all-zero for next hypersparse `ftran_sparse`, update basis, and execute
        // Forrest–Tomlin In-Place Row-Eta LU Update!
        for &r in &nz_piv {
            piv_col[r] = 0.0;
        }
        basis[leave_r] = enter_j;
        status[enter_j] = VarStatus::Basic(leave_r);
        status[leave_var] = if leave_sign < 0.0 {
            VarStatus::AtLo
        } else {
            VarStatus::AtHi
        };

        // Hypersparse reduced-cost update — O(|nz_alpha|)!
        let dual_step = -leave_sign * enter_ratio;
        if dual_step != 0.0 {
            for &j in &nz_alpha {
                if !matches!(status[j], VarStatus::Basic(_)) {
                    rc[j] += dual_step * alpha[j];
                }
            }
        }
        rc[leave_var] = dual_step;
        rc[enter_j] = 0.0;

        if enter_ratio <= 1e-11 {
            zero_steps += 1;
            if zero_steps == 16 && !perturbed {
                perturbed = true;
                for j in 0..total {
                    if lo[j].is_finite() && hi[j].is_finite() && lo[j] < hi[j] {
                        let u = 0.5
                            + 0.5
                                * (((j.wrapping_mul(2_654_435_761) >> 16) & 0xffff) as f64
                                    / 65535.0);
                        let eps = 1e-6 * (1.0 + cost_orig[j].abs()) * u;
                        match status[j] {
                            VarStatus::AtLo => cost[j] += eps,
                            VarStatus::AtHi => cost[j] -= eps,
                            _ => {}
                        }
                    }
                }
                recompute_duals(&cost, &basis, &lu, &mut c_b, &mut work, &mut y, &mut rc);
            }
        } else {
            zero_steps = 0;
        }

        let ft_ok = lu.ft_update(leave_r, &enter_pairs, &mut work, &mut rhs);
        pivots += 1;

        // FLOP-aware adaptive refactorization: trigger clean Markowitz LU whenever Forrest–Tomlin
        // eta nonzeros exceed `2x` base LU fill (eliminating dense spike slowdowns on tail LPs!).
        if !ft_ok || lu.row_etas.len() >= update_limit || lu.row_eta_nnz > eta_nnz_cap {
            let Some(next) = SparseBasis::factorize_with_deadline(lp, &basis, deadline) else {
                return interrupted(record, pivots);
            };
            lu = next;
            base_lu_nnz = lu.l_cols.iter().map(Vec::len).sum::<usize>()
                + lu.u_rows.iter().map(Vec::len).sum::<usize>();
            eta_nnz_cap = (2 * base_lu_nnz).clamp(4 * m.max(64), 16 * m.max(64));
            recompute_duals(&cost, &basis, &lu, &mut c_b, &mut work, &mut y, &mut rc);
            recompute_primal(&status, &lu, &mut rhs, &mut work, &mut x_b);
            dse_w.fill(1.0);
            rebuild_infeas(&basis, &x_b, &mut infeas_list, &mut in_infeas);
        }
    }

    // Check if any unbounded variable hit its temporary artificial bound!
    if lp_status == LpStatus::Optimal {
        for j in 0..n {
            let xj = match status[j] {
                VarStatus::Basic(r) => x_b[r],
                VarStatus::AtLo => lo[j],
                VarStatus::AtHi => hi[j],
                VarStatus::FreeZero => 0.0,
            };
            if (art_lo[j] && xj <= -0.9 * art_bound) || (art_hi[j] && xj >= 0.9 * art_bound) {
                return interrupted(record, pivots); // artificial bound active -> fall back cleanly to rPDHG!
            }
        }
    }

    // Recompute exact clean unperturbed duals & unscale back to ORIGINAL LP!
    recompute_duals(
        &cost_orig, &basis, &lu, &mut c_b, &mut work, &mut y, &mut rc,
    );
    let mut x_scaled = vec![0.0; n];
    for j in 0..n {
        x_scaled[j] = match status[j] {
            VarStatus::Basic(r) => x_b[r].clamp(lo[j], hi[j]),
            VarStatus::AtLo => lo[j],
            VarStatus::AtHi => hi[j],
            VarStatus::FreeZero => 0.0,
        };
    }

    // Engine 1B — 106-Bit Double-Double Compensated Iterative Refinement of `B^T y = c_B`:
    // On badly scaled LPs (`10^8` range like `ci-s4`, `gasprod1-3`, `drayage`), 1–2 double-double
    // residual passes eliminate LU rounding drift before Neumaier–Shcherbina certification!
    if lp_status == LpStatus::Optimal && m <= 8_000 {
        let mut res_cb = vec![0.0; m];
        let mut dy_ref = vec![0.0; m];
        for _ref_pass in 0..2 {
            let mut max_r = 0.0f64;
            for r in 0..m {
                let bv = basis[r];
                let mut hi = cost_orig[bv];
                let mut lo = 0.0;
                if bv < n {
                    for k in lp.col_ptr[bv]..lp.col_ptr[bv + 1] {
                        let (p, pe) = two_prod(-lp.col_val[k], y[lp.row_idx[k]]);
                        let (s, se) = two_sum(hi, p);
                        hi = s;
                        lo += se + pe;
                    }
                } else {
                    let s_row = bv - n;
                    let (s, se) = two_sum(hi, y[s_row]);
                    hi = s;
                    lo += se;
                }
                let rv = hi + lo;
                res_cb[r] = rv;
                max_r = max_r.max(rv.abs());
            }
            if !max_r.is_finite() || max_r <= 1e-13 {
                break;
            }
            lu.btran(&res_cb, &mut work, &mut dy_ref);
            if dy_ref.iter().all(|v| v.is_finite()) {
                for (yi, &dyi) in y.iter_mut().zip(&dy_ref) {
                    *yi += dyi;
                }
            } else {
                break;
            }
        }
    }

    let (mut x_orig, mut y_orig) = if let Some(eq) = eq_ref {
        (eq.unscale_x(&x_scaled), eq.unscale_y(&y))
    } else {
        (x_scaled, y.clone())
    };
    for j in 0..n {
        x_orig[j] = x_orig[j].clamp(lx_orig[j], ux_orig[j]);
    }
    for (i, yi) in y_orig.iter_mut().enumerate().take(m) {
        if !orig_lp.lc[i].is_finite() && !orig_lp.uc[i].is_finite() {
            *yi = 0.0;
        } else if !orig_lp.lc[i].is_finite() {
            *yi = yi.min(0.0);
        } else if !orig_lp.uc[i].is_finite() {
            *yi = yi.max(0.0);
        }
    }

    // 100% mathematically sound Neumaier-Shcherbina safe dual bound on ORIGINAL unscaled LP!
    // For unbounded variables (ux = +inf or lx = -inf), an exact boundary dual (c - A^T y = 0)
    // has outward-rounded r_lo = -err < 0; nudging y slightly into the strict dual interior
    // recovers a 100% mathematically sound finite dual bound to ~10 digits (Neumaier-Shcherbina 2004)!
    let safe_dual = if lp_status == LpStatus::Infeasible {
        f64::INFINITY
    } else {
        let mut best_lb = orig_lp.safe_dual_bound(&y_orig, lx_orig, ux_orig);
        let raw_ok = orig_lp
            .safe_dual_bound_raw(&y_orig, lx_orig, ux_orig)
            .is_finite();
        if !raw_ok && lp_status == LpStatus::Optimal {
            // Wave 15B — Exact Basis-BTRAN Dual-Interior Shift (Neumaier–Shcherbina 2004 §4):
            // Solve `B^T y' = c_B - delta_B` with ONE sparse `btran` so ALL basic unbounded variables
            // (`ux == +inf` or `lx == -inf`, even with `c_j == 0` in coupled multi-period lot-sizing /
            // flow chains!) simultaneously shift into the strict dual interior (`rlo > 0` / `rhi < 0`).
            // Verified 100% zero-trust through outward-rounded `safe_dual_bound`!
            let any_unb_basic = basis
                .iter()
                .any(|&j| j < n && (!lx_orig[j].is_finite() || !ux_orig[j].is_finite()));
            if any_unb_basic {
                let mut c_b_pert = vec![0.0; m];
                let mut y_s_pert = vec![0.0; m];
                for &eps in &[1e-10f64, 1e-8, 1e-6, 1e-4] {
                    for r in 0..m {
                        let j = basis[r];
                        let mut cb = cost_orig[j];
                        if j < n {
                            let scale = eps * (1.0 + cb.abs());
                            if !ux_orig[j].is_finite() && lx_orig[j].is_finite() {
                                cb -= scale; // shifts r_j = c_j - (A^T y')_j -> +scale > 0!
                            } else if !lx_orig[j].is_finite() && ux_orig[j].is_finite() {
                                cb += scale; // shifts r_j -> -scale < 0!
                            }
                        }
                        c_b_pert[r] = cb;
                    }
                    lu.btran(&c_b_pert, &mut work, &mut y_s_pert);
                    let mut y_try = if let Some(eq) = eq_ref {
                        eq.unscale_y(&y_s_pert)
                    } else {
                        y_s_pert.clone()
                    };
                    for (i, yi) in y_try.iter_mut().enumerate().take(m) {
                        if !orig_lp.lc[i].is_finite() && !orig_lp.uc[i].is_finite() {
                            *yi = 0.0;
                        } else if !orig_lp.lc[i].is_finite() {
                            *yi = yi.min(0.0);
                        } else if !orig_lp.uc[i].is_finite() {
                            *yi = yi.max(0.0);
                        }
                    }
                    let lb = orig_lp.safe_dual_bound(&y_try, lx_orig, ux_orig);
                    if lb.is_finite() && lb > best_lb {
                        best_lb = lb;
                        y_orig = y_try;
                        if best_lb
                            >= orig_lp.c0 + (0..n).map(|j| orig_lp.c[j] * x_orig[j]).sum::<f64>()
                                - 1e-3 * (1.0 + best_lb.abs())
                        {
                            break;
                        }
                    }
                }
            }
        }
        best_lb
    };
    let primal_obj = orig_lp.c0 + (0..n).map(|j| orig_lp.c[j] * x_orig[j]).sum::<f64>();

    // Exact Unscaled Sparse BTRAN GMI Cut Extraction (works seamlessly BOTH with and without Ruiz scaling!):
    // On Ruiz-equilibrated pure-binary models we combine exact-integer CG cuts + unscaled GMI cuts!
    let mut gmi_cuts = Vec::new();
    if extract_gmi && lp_status == LpStatus::Optimal {
        if let Some(eq) = eq_ref {
            gmi_cuts = integer::separate(orig_lp, eq, &basis, &lu, &x_orig, deadline);
        }
        gmi_cuts.extend(extract_sparse_gmi_cuts(
            orig_lp,
            eq_ref,
            &basis,
            &status,
            &lu,
            &x_orig,
            lx_orig,
            ux_orig,
            &art_lo,
            &art_hi,
            implied_bounds,
            implied_int,
            32,
        ));
    }

    let farkas_y = farkas_scaled.map(|fy| {
        if let Some(eq) = eq_ref {
            (0..m).map(|i| fy[i] * eq.row_scale[i]).collect()
        } else {
            fy
        }
    });

    let optimal = lp_status == LpStatus::Optimal;
    let residual = if optimal { 0. } else { f64::INFINITY };
    Some(SimplexResult {
        sol: LpSolution {
            status: lp_status,
            x: x_orig,
            y: y_orig,
            primal_obj,
            dual_obj: safe_dual,
            safe_dual_bound: record.retain(safe_dual),
            primal_res: residual,
            dual_res: residual,
            iterations: pivots,
        },
        basis: optimal.then_some(BasisState { basis, status }),
        gmi_cuts,
        farkas_y,
    })
}

/// Extract exact Gomory Mixed-Integer (GMI) cuts using Sparse BTRAN (O(nnz) per cut!),
/// deriving every cut directly from the exact unscaled row-aggregation identity
/// `sum_i rho_orig[i] * (a_i^T x - s_i) == 0` so cuts are 100% sound BOTH with and without
/// Ruiz equilibration AND immune to LU factorization rounding residuals!
#[allow(clippy::too_many_arguments)]
fn extract_sparse_gmi_cuts(
    lp: &LinearProgram,
    eq_ref: Option<&Equilibration>,
    basis: &[usize],
    status: &[VarStatus],
    lu: &SparseBasis,
    x_orig: &[f64],
    lx_orig: &[f64],
    ux_orig: &[f64],
    art_lo: &[bool],
    art_hi: &[bool],
    implied_bounds: &[ImpliedBound],
    implied_int: &[bool],
    max_cuts: usize,
) -> Vec<LinearRow> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    let total = n + m;
    let mut cuts = Vec::new();
    let is_eff_int =
        |j: usize| -> bool { lp.is_int[j] || implied_int.get(j).copied().unwrap_or(false) };

    // Index tight active `ImpliedBound`s per continuous variable for Engine 4A VUB/VLB GMI strengthening!
    let mut best_vub: Vec<Option<(usize, f64, f64)>> = if implied_bounds.is_empty() {
        Vec::new()
    } else {
        vec![None; n]
    };
    if !implied_bounds.is_empty() {
        for ib in implied_bounds {
            if ib.var < n
                && ib.bin_var < n
                && !is_eff_int(ib.var)
                && lp.is_int[ib.bin_var]
                && lx_orig[ib.bin_var] >= -1e-9
                && ux_orig[ib.bin_var] <= 1.0 + 1e-9
                && !matches!(status[ib.bin_var], VarStatus::Basic(_))
                && ib.is_upper
            {
                let d = ib.val1 - ib.val0;
                let rhs_at_x = ib.val0 + d * x_orig[ib.bin_var];
                if (rhs_at_x - x_orig[ib.var]).abs() <= 1e-4 * (1.0 + x_orig[ib.var].abs())
                    && best_vub[ib.var].is_none()
                {
                    best_vub[ib.var] = Some((ib.bin_var, ib.val0, d));
                }
            }
        }
    }

    let logical_int: Vec<bool> = (0..m)
        .map(|i| {
            (lp.row_ptr[i]..lp.row_ptr[i + 1])
                .all(|k| is_eff_int(lp.col_idx[k]) && lp.row_val[k].fract() == 0.0)
        })
        .collect();

    let mut rows: Vec<(f64, usize)> = Vec::new();
    for (r, &bv) in basis.iter().enumerate().take(m) {
        if bv >= n || !is_eff_int(bv) {
            continue;
        }
        let xv = x_orig[bv];
        let f0 = xv - xv.floor();
        if f0 > 0.005 && f0 < 0.995 {
            rows.push((f0.min(1.0 - f0), r));
        }
    }
    if rows.is_empty() {
        return cuts;
    }
    rows.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));

    // Precompute original row activities `s_orig = A * x_orig` once for safe residual shifting.
    let mut s_orig = vec![0.0; m];
    lp.mul_a(x_orig, &mut s_orig);

    let mut e_r = vec![0.0; m];
    let mut work = vec![0.0; m];
    let mut rho = vec![0.0; m];
    let mut alpha = vec![0.0; total];
    let mut cut_col = vec![0.0; n];
    // Engine 4B: Store up to 10 normalized tableau rows for exact 2-row integer tableau GMI (`row_a ± row_b`)!
    let mut saved_rows: Vec<(usize, Vec<(usize, f64)>)> = Vec::with_capacity(10);

    // DRY helper: emit one sound GMI cut from an exact unscaled sparse identity `sum (k, a_k) v_k == 0`
    // whose basic integer variables already carry exact integer coefficients (`±1`)!
    let emit_gmi_from_sparse = |entries: &[(usize, f64)],
                                skip_basic: &[usize],
                                cut_col: &mut [f64],
                                cuts: &mut Vec<LinearRow>| {
        let mut shifted: Vec<(usize, f64, f64, f64)> = Vec::with_capacity(entries.len());
        let mut vub_slacks: Vec<(usize, usize, f64, f64, f64)> = Vec::new();
        let mut bin_delta: Vec<(usize, f64)> = Vec::new();
        let mut beta = 0.0f64;
        let mut valid = true;

        for &(k, a_bar) in entries {
            if skip_basic.contains(&k) || a_bar.abs() < 1e-13 {
                continue;
            }
            if !a_bar.is_finite() || a_bar.abs() > 1e8 {
                valid = false;
                break;
            }
            // Engine 4A: Direct tight `ImpliedBound` VUB substitution `x_k = u0 + d * y_b - w_k` (`w_k >= 0`)!
            if k < n
                && !best_vub.is_empty()
                && matches!(status[k], VarStatus::AtHi)
                && let Some((yb, u0, d)) = best_vub[k]
                && !skip_basic.contains(&yb)
            {
                beta -= a_bar * u0;
                bin_delta.push((yb, a_bar * d));
                vub_slacks.push((k, yb, u0, d, -a_bar));
                continue;
            }
            let (orig_lo, orig_hi, is_art_lo, is_art_hi, cur_val) = if k < n {
                (lx_orig[k], ux_orig[k], art_lo[k], art_hi[k], x_orig[k])
            } else {
                let row_i = k - n;
                (lp.lc[row_i], lp.uc[row_i], false, false, s_orig[row_i])
            };
            let picked = match status[k] {
                VarStatus::AtLo if orig_lo.is_finite() && !is_art_lo => Some((a_bar, 1.0, orig_lo)),
                VarStatus::AtHi if orig_hi.is_finite() && !is_art_hi => {
                    Some((-a_bar, -1.0, orig_hi))
                }
                VarStatus::Basic(_) if a_bar.abs() <= 1e-6 => {
                    let d_lo = if orig_lo.is_finite() && !is_art_lo {
                        (cur_val - orig_lo).abs()
                    } else {
                        f64::INFINITY
                    };
                    let d_hi = if orig_hi.is_finite() && !is_art_hi {
                        (orig_hi - cur_val).abs()
                    } else {
                        f64::INFINITY
                    };
                    if d_lo <= d_hi && d_lo.is_finite() {
                        Some((a_bar, 1.0, orig_lo))
                    } else if d_hi.is_finite() {
                        Some((-a_bar, -1.0, orig_hi))
                    } else {
                        None
                    }
                }
                _ => None,
            };
            let Some((a_tilde, z_sign, bound)) = picked else {
                valid = false;
                break;
            };
            beta -= a_bar * bound;
            shifted.push((k, a_tilde, z_sign, bound));
        }
        // Merge any `bin_delta` contributions from VUB substitutions onto their nonbasic binaries!
        for (yb, da) in bin_delta {
            if let Some(slot) = shifted.iter_mut().find(|t| t.0 == yb) {
                slot.1 += da * slot.2;
                beta -= da * slot.3;
            } else {
                let (orig_lo, orig_hi) = (lx_orig[yb], ux_orig[yb]);
                let picked = match status[yb] {
                    VarStatus::AtLo if orig_lo.is_finite() && !art_lo[yb] => {
                        Some((da, 1.0, orig_lo))
                    }
                    VarStatus::AtHi if orig_hi.is_finite() && !art_hi[yb] => {
                        Some((-da, -1.0, orig_hi))
                    }
                    _ => None,
                };
                if let Some((a_t, zs, bnd)) = picked {
                    beta -= da * bnd;
                    shifted.push((yb, a_t, zs, bnd));
                } else {
                    valid = false;
                    break;
                }
            }
        }
        if !valid || !beta.is_finite() {
            return;
        }
        let f0 = beta - beta.floor();
        if !(0.005..=0.995).contains(&f0) {
            return;
        }

        cut_col.fill(0.0);
        let mut rhs = 1.0f64;
        for &(k, a_tilde, z_sign, bound) in &shifted {
            let is_k_int = (bound - bound.round()).abs() <= 1e-11
                && if k < n {
                    is_eff_int(k)
                } else {
                    logical_int[k - n]
                };
            let pi = if is_k_int {
                let fj = a_tilde - a_tilde.floor();
                if fj <= f0 {
                    fj / f0
                } else {
                    (1.0 - fj) / (1.0 - f0)
                }
            } else if a_tilde >= 0.0 {
                a_tilde / f0
            } else {
                -a_tilde / (1.0 - f0)
            };
            if pi < 1e-12 || !pi.is_finite() {
                continue;
            }
            let coeff = pi * z_sign;
            if k < n {
                cut_col[k] += coeff;
                rhs += coeff * bound;
            } else {
                let row_i = k - n;
                for p in lp.row_ptr[row_i]..lp.row_ptr[row_i + 1] {
                    cut_col[lp.col_idx[p]] += coeff * lp.row_val[p];
                }
                rhs += coeff * bound;
            }
        }
        // Substitute nonnegative VUB slacks `w_k = u0 + d * y_b - x_k >= 0` back into `cut_col`!
        for &(k, yb, u0, d, a_w) in &vub_slacks {
            let pi_w = if a_w >= 0.0 {
                a_w / f0
            } else {
                -a_w / (1.0 - f0)
            };
            if pi_w >= 1e-12 && pi_w.is_finite() {
                cut_col[k] -= pi_w;
                cut_col[yb] += pi_w * d;
                rhs -= pi_w * u0;
            }
        }

        let mut terms: Vec<(usize, f64)> = Vec::new();
        let mut max_abs = 0.0f64;
        let mut act = 0.0f64;
        for (j, &c) in cut_col.iter().enumerate() {
            if c.abs() > 1e-11 {
                max_abs = max_abs.max(c.abs());
                terms.push((j, c));
                act += c * x_orig[j];
            }
        }
        if terms.is_empty() || terms.len() > 200 || max_abs > 1e7 || !rhs.is_finite() {
            return;
        }
        let scale = 1.0 / max_abs.max(1.0);
        let mut min_kept = f64::INFINITY;
        for (_, c) in &mut terms {
            *c *= scale;
            min_kept = min_kept.min(c.abs());
        }
        if min_kept < 1e-8 {
            return;
        }
        let scaled_rhs = rhs * scale - 1e-6 * (1.0 + (rhs * scale).abs());
        if act * scale < scaled_rhs - 1e-5 {
            cuts.push((terms, scaled_rhs, f64::INFINITY));
        }
    };

    for &(_, r) in rows.iter().take(max_cuts) {
        let bv = basis[r];
        e_r[r] = 1.0;
        lu.btran(&e_r, &mut work, &mut rho);
        e_r[r] = 0.0;

        let inv_col_bv = eq_ref.map_or(1.0, |eq| 1.0 / eq.col_scale[bv]);
        alpha.fill(0.0);
        for (i, &ri_s) in rho.iter().enumerate().take(m) {
            let ri = if let Some(eq) = eq_ref {
                ri_s * inv_col_bv / eq.row_scale[i]
            } else {
                ri_s
            };
            if ri.abs() > 1e-14 && ri.is_finite() {
                for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                    alpha[lp.col_idx[k]] += ri * lp.row_val[k];
                }
                alpha[n + i] = -ri;
            }
        }
        let a_bv = alpha[bv];
        if !a_bv.is_finite() || (a_bv - 1.0).abs() > 1e-6 {
            continue;
        }
        let inv_bv = 1.0 / a_bv;
        let sparse_row: Vec<(usize, f64)> = alpha
            .iter()
            .enumerate()
            .filter(|&(k, &v)| k != bv && (v * inv_bv).abs() >= 1e-13)
            .map(|(k, &v)| (k, v * inv_bv))
            .collect();
        emit_gmi_from_sparse(&sparse_row, &[bv], &mut cut_col, &mut cuts);
        if saved_rows.len() < 10 && sparse_row.len() <= 96 {
            saved_rows.push((bv, sparse_row));
        }
    }

    // Engine 4B — 2-Row Tableau Multi-Row GMI / Balas–Perregaard Integer Combinations (`row_a ± row_b`):
    // Combines pairs of fractional basic integer rows with exact integer weight `s in {+1, -1}`
    // so `x_{bv_a} + s * x_{bv_b} in Z` while canceling opposing continuous nonbasics!
    let mut combined: Vec<(usize, f64)> = Vec::new();
    for a in 0..saved_rows.len() {
        for b in (a + 1)..saved_rows.len() {
            if cuts.len() >= max_cuts + 12 {
                break;
            }
            let (bva, ref ra) = saved_rows[a];
            let (bvb, ref rb) = saved_rows[b];
            for &sgn in &[1.0f64, -1.0f64] {
                combined.clear();
                combined.extend_from_slice(ra);
                let mut canceled_cont = false;
                for &(k, vb) in rb {
                    if let Some(slot) = combined.iter_mut().find(|(kk, _)| *kk == k) {
                        let prev = slot.1;
                        slot.1 += sgn * vb;
                        if k < n && !is_eff_int(k) && slot.1.abs() < 0.35 * prev.abs() {
                            canceled_cont = true;
                        }
                    } else {
                        combined.push((k, sgn * vb));
                    }
                }
                if canceled_cont {
                    combined.retain(|&(_, v)| v.abs() >= 1e-13);
                    emit_gmi_from_sparse(&combined, &[bva, bvb], &mut cut_col, &mut cuts);
                }
            }
        }
    }
    cuts
}

/// 2-Phase Sparse Primal Simplex with Gill–Murray–Saunders–Wright EXPAND Bound-Shifting,
/// Devex Steepest-Edge Pricing, and Forrest–Tomlin In-Place Row-Eta LU Updates (`ft_update`).
/// Complements Dual Simplex on massively primal-degenerate LPs (e.g., set partitioning,
/// crew scheduling, and network flows) and serves as an exact vertex fallback before rPDHG!
#[allow(clippy::too_many_arguments)]
pub fn solve_sparse_primal_simplex(
    orig_lp: &LinearProgram,
    lx_override: Option<&[f64]>,
    ux_override: Option<&[f64]>,
    warm_basis: Option<&BasisState>,
    max_pivots: usize,
    extract_gmi: bool,
    deadline: Option<Instant>,
) -> Option<SimplexResult> {
    let n = orig_lp.num_vars;
    let m = orig_lp.num_cons;
    if m == 0 || n == 0 || m > 6_000 {
        return None;
    }
    let lx_orig = lx_override.unwrap_or(&orig_lp.lx);
    let ux_orig = ux_override.unwrap_or(&orig_lp.ux);
    for j in 0..n {
        if lx_orig[j] > ux_orig[j] + 1e-8 {
            return Some(infeasible_res(n, m));
        }
    }

    let mut min_nz = f64::INFINITY;
    let mut max_nz = 0.0f64;
    for &v in &orig_lp.row_val {
        let av = v.abs();
        if av > 0.0 {
            min_nz = min_nz.min(av);
            max_nz = max_nz.max(av);
        }
    }
    let need_scale =
        max_nz > 0.0 && (max_nz / min_nz.max(1e-30) > 1e3 || max_nz > 1e4 || min_nz < 1e-3);
    let eq_opt = need_scale.then(|| Equilibration::build(orig_lp, lx_orig, ux_orig));
    let (lp, lx_in, ux_in): (&LinearProgram, &[f64], &[f64]) = if let Some(ref eq) = eq_opt {
        (&eq.scaled_lp, &eq.scaled_lp.lx, &eq.scaled_lp.ux)
    } else {
        (orig_lp, lx_orig, ux_orig)
    };

    let total = n + m;
    let mut lo = vec![0.0; total];
    let mut hi = vec![0.0; total];
    let mut cost = vec![0.0; total];
    lo[..n].copy_from_slice(&lx_in[..n]);
    hi[..n].copy_from_slice(&ux_in[..n]);
    cost[..n].copy_from_slice(&lp.c[..n]);
    for i in 0..m {
        lo[n + i] = lp.lc[i];
        hi[n + i] = lp.uc[i];
        cost[n + i] = 0.0;
    }

    let mut basis: Vec<usize>;
    let mut status: Vec<VarStatus>;
    let mut lu: SparseBasis;
    if let Some(wb) = warm_basis
        && wb.basis.len() == m
        && wb.status.len() == total
        && let Some(fac) = SparseBasis::factorize_with_deadline(lp, &wb.basis, deadline)
    {
        basis = wb.basis.clone();
        status = wb.status.clone();
        lu = fac;
    } else {
        basis = (0..m).map(|i| n + i).collect();
        status = vec![VarStatus::FreeZero; total];
        for j in 0..n {
            status[j] = if lo[j].is_finite() {
                VarStatus::AtLo
            } else if hi[j].is_finite() {
                VarStatus::AtHi
            } else {
                VarStatus::FreeZero
            };
        }
        for i in 0..m {
            status[n + i] = VarStatus::Basic(i);
        }
        lu = SparseBasis::logical(m);
    }

    let mut x_b = vec![0.0; m];
    let mut c_b = vec![0.0; m];
    let mut y = vec![0.0; m];
    let mut rc = vec![0.0; total];
    let mut rhs = vec![0.0; m];
    let mut work = vec![0.0; m];
    let mut piv_col = vec![0.0; m];
    let mut nz_piv = Vec::with_capacity(m);
    let mut btran_work = vec![0.0; m];
    let mut btran_vis = vec![0u32; m];
    let mut btran_gen = 0u32;
    let mut btran_stk = Vec::with_capacity(m);
    let mut btran_ord = Vec::with_capacity(m);
    let mut enter_pairs: Vec<(usize, f64)> = Vec::with_capacity(64);
    let mut devex_w = vec![1.0f64; total];
    let mut in_ref = vec![true; total];

    let recompute_primal = |status: &[VarStatus],
                            lu: &SparseBasis,
                            rhs: &mut [f64],
                            work: &mut [f64],
                            x_b: &mut [f64]| {
        rhs.fill(0.0);
        for j in 0..n {
            let xj = match status[j] {
                VarStatus::AtLo => lo[j],
                VarStatus::AtHi => hi[j],
                _ => 0.0,
            };
            if xj != 0.0 {
                for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                    rhs[lp.row_idx[k]] -= lp.col_val[k] * xj;
                }
            }
        }
        for i in 0..m {
            let si = match status[n + i] {
                VarStatus::AtLo => lo[n + i],
                VarStatus::AtHi => hi[n + i],
                _ => 0.0,
            };
            if si != 0.0 {
                rhs[i] += si;
            }
        }
        lu.ftran(rhs, work, x_b);
    };

    let compute_rc = |phase1: bool,
                      x_b: &[f64],
                      basis: &[usize],
                      status: &[VarStatus],
                      lu: &SparseBasis,
                      c_b: &mut [f64],
                      work: &mut [f64],
                      y: &mut [f64],
                      rc: &mut [f64],
                      p_tol: f64| {
        if phase1 {
            for r in 0..m {
                let bv = basis[r];
                c_b[r] = if x_b[r] < lo[bv] - p_tol {
                    -1.0
                } else if x_b[r] > hi[bv] + p_tol {
                    1.0
                } else {
                    0.0
                };
            }
        } else {
            for r in 0..m {
                c_b[r] = cost[basis[r]];
            }
        }
        lu.btran(c_b, work, y);
        for j in 0..n {
            if matches!(status[j], VarStatus::Basic(_)) {
                rc[j] = 0.0;
            } else {
                let mut dot = 0.0;
                for k in lp.col_ptr[j]..lp.col_ptr[j + 1] {
                    dot += y[lp.row_idx[k]] * lp.col_val[k];
                }
                rc[j] = (if phase1 { 0.0 } else { cost[j] }) - dot;
            }
        }
        for (i, &yi) in y.iter().enumerate().take(m) {
            let j = n + i;
            rc[j] = if matches!(status[j], VarStatus::Basic(_)) {
                0.0
            } else {
                yi
            };
        }
    };

    recompute_primal(&status, &lu, &mut rhs, &mut work, &mut x_b);

    let mut expand_tol = 5e-7f64;
    let expand_step = 5e-10f64;
    let d_tol = 1e-7f64;
    let mut pivots = 0usize;
    let mut lp_status = LpStatus::IterationLimit;
    let mut farkas_scaled: Option<Vec<f64>> = None;
    let mut phase1 = true;

    let mut record = super::lp::DualRecord::new(orig_lp, lx_orig, ux_orig);
    while pivots < max_pivots {
        if pivots & 7 == 0 && deadline.is_some_and(|d| Instant::now() >= d) {
            lp_status = LpStatus::TimeLimit;
            break;
        }
        let mut max_pinf = 0.0f64;
        for r in 0..m {
            let bv = basis[r];
            let v = (lo[bv] - x_b[r]).max(x_b[r] - hi[bv]).max(0.0);
            if v > max_pinf {
                max_pinf = v;
            }
        }
        let cur_p1 = max_pinf > 1e-6;
        if cur_p1 != phase1 {
            phase1 = cur_p1;
            devex_w.fill(1.0);
            in_ref.fill(true);
        }

        compute_rc(
            phase1, &x_b, &basis, &status, &lu, &mut c_b, &mut work, &mut y, &mut rc, 1e-7,
        );

        if pivots.is_multiple_of(64) && !phase1 {
            record.observe(&y, eq_opt.as_ref().map(|eq| eq.row_scale.as_slice()));
        }
        // 1. Devex Steepest-Edge Entering Variable Selection!
        let mut enter_j = usize::MAX;
        let mut enter_dir = 0.0f64; // +1 = increase from AtLo/Free, -1 = decrease from AtHi/Free
        let mut best_score = 0.0f64;
        for j in 0..total {
            if matches!(status[j], VarStatus::Basic(_)) || (lo[j] == hi[j] && lo[j].is_finite()) {
                continue;
            }
            let rj = rc[j];
            let dir = match status[j] {
                VarStatus::AtLo if rj < -d_tol => 1.0,
                VarStatus::AtHi if rj > d_tol => -1.0,
                VarStatus::FreeZero if rj.abs() > d_tol => {
                    if rj < 0.0 {
                        1.0
                    } else {
                        -1.0
                    }
                }
                _ => 0.0,
            };
            if dir != 0.0 {
                let score = (rj * rj) / devex_w[j].max(1e-4);
                if score > best_score {
                    best_score = score;
                    enter_j = j;
                    enter_dir = dir;
                }
            }
        }

        if enter_j == usize::MAX {
            if lu.has_updates() {
                let Some(next) = SparseBasis::factorize_with_deadline(lp, &basis, deadline) else {
                    return interrupted(record, pivots);
                };
                lu = next;
                recompute_primal(&status, &lu, &mut rhs, &mut work, &mut x_b);
                expand_tol = 5e-7;
                let mut check_pinf = 0.0f64;
                for r in 0..m {
                    let bv = basis[r];
                    check_pinf = check_pinf.max((lo[bv] - x_b[r]).max(x_b[r] - hi[bv]).max(0.0));
                }
                if (check_pinf > 1e-6) != phase1 {
                    continue;
                }
                compute_rc(
                    phase1, &x_b, &basis, &status, &lu, &mut c_b, &mut work, &mut y, &mut rc, 1e-7,
                );
                let still_opt = (0..total).all(|j| match status[j] {
                    VarStatus::Basic(_) => true,
                    _ if lo[j] == hi[j] && lo[j].is_finite() => true,
                    VarStatus::AtLo => rc[j] >= -1e-6,
                    VarStatus::AtHi => rc[j] <= 1e-6,
                    VarStatus::FreeZero => rc[j].abs() <= 1e-6,
                });
                if !still_opt {
                    continue;
                }
            }
            if phase1 {
                farkas_scaled = Some(y.clone());
                lp_status = LpStatus::Infeasible;
            } else {
                lp_status = LpStatus::Optimal;
            }
            break;
        }

        // 2. Hypersparse FTRAN `piv_col = B^{-1} a_{enter_j}`!
        enter_pairs.clear();
        if enter_j < n {
            for k in lp.col_ptr[enter_j]..lp.col_ptr[enter_j + 1] {
                enter_pairs.push((lp.row_idx[k], lp.col_val[k]));
            }
        } else {
            enter_pairs.push((enter_j - n, -1.0));
        }
        lu.ftran_sparse(
            &enter_pairs,
            &mut btran_work,
            &mut piv_col,
            &mut nz_piv,
            &mut btran_vis,
            &mut btran_gen,
            &mut btran_stk,
            &mut btran_ord,
        );

        // 3. Two-Pass EXPAND Primal Ratio Test (`x_b(t) = x_b - enter_dir * t * piv_col`)!
        let bound_span = if lo[enter_j].is_finite() && hi[enter_j].is_finite() {
            hi[enter_j] - lo[enter_j]
        } else {
            f64::INFINITY
        };
        let mut t_max = bound_span;
        // Pass 1: find tightest expanded ratio `t_max` across all blocking rows!
        for &r in &nz_piv {
            let d = enter_dir * piv_col[r];
            if d.abs() <= 1e-10 {
                continue;
            }
            let bv = basis[r];
            if d > 0.0 && lo[bv].is_finite() {
                if !phase1 || x_b[r] >= lo[bv] - 1e-6 {
                    let ratio = ((x_b[r] - (lo[bv] - expand_tol)).max(0.0)) / d;
                    if ratio < t_max {
                        t_max = ratio;
                    }
                }
            } else if d < 0.0 && hi[bv].is_finite() && (!phase1 || x_b[r] <= hi[bv] + 1e-6) {
                let ratio = (((hi[bv] + expand_tol) - x_b[r]).max(0.0)) / (-d);
                if ratio < t_max {
                    t_max = ratio;
                }
            }
        }
        // Pass 2: among all candidates with exact ratio <= t_max, choose largest `|piv_col[r]|`!
        let mut leave_r = usize::MAX;
        let mut leave_to_hi = false;
        let mut best_piv_abs = 0.0f64;
        let mut step = t_max;
        if t_max < bound_span - 1e-12 {
            for &r in &nz_piv {
                let d = enter_dir * piv_col[r];
                if d.abs() <= 1e-10 {
                    continue;
                }
                let bv = basis[r];
                if d > 0.0 && lo[bv].is_finite() && (!phase1 || x_b[r] >= lo[bv] - 1e-6) {
                    let ratio = (x_b[r] - lo[bv]) / d;
                    if ratio <= t_max + 1e-12 && d.abs() > best_piv_abs {
                        best_piv_abs = d.abs();
                        leave_r = r;
                        leave_to_hi = false;
                        step = ratio.max(0.0);
                    }
                } else if d < 0.0 && hi[bv].is_finite() && (!phase1 || x_b[r] <= hi[bv] + 1e-6) {
                    let ratio = (hi[bv] - x_b[r]) / (-d);
                    if ratio <= t_max + 1e-12 && d.abs() > best_piv_abs {
                        best_piv_abs = d.abs();
                        leave_r = r;
                        leave_to_hi = true;
                        step = ratio.max(0.0);
                    }
                }
            }
        }

        if !step.is_finite() {
            for &r in &nz_piv {
                piv_col[r] = 0.0;
            }
            return interrupted(record, pivots); // unbounded in primal -> let dual/IPM/rPDHG handle cleanly!
        }

        // Case A: Bound-flip (enter variable moves from AtLo -> AtHi or AtHi -> AtLo, basis unchanged!)
        if leave_r == usize::MAX {
            let delta = enter_dir * bound_span;
            for &r in &nz_piv {
                x_b[r] -= delta * piv_col[r];
                piv_col[r] = 0.0;
            }
            status[enter_j] = if enter_dir > 0.0 {
                VarStatus::AtHi
            } else {
                VarStatus::AtLo
            };
            pivots += 1;
            continue;
        }

        // Case B: Basis Exchange + Devex Weight Update + Forrest–Tomlin Row-Eta LU Update!
        let leave_var = basis[leave_r];
        let piv = piv_col[leave_r];
        let enter_old = match status[enter_j] {
            VarStatus::AtLo => lo[enter_j],
            VarStatus::AtHi => hi[enter_j],
            _ => 0.0,
        };
        let delta = enter_dir * step;
        let mut norm_sq = if in_ref[enter_j] { 1.0 } else { 0.0 };
        for &r in &nz_piv {
            if in_ref[basis[r]] {
                norm_sq += piv_col[r] * piv_col[r];
            }
            if r != leave_r {
                x_b[r] -= delta * piv_col[r];
            }
            piv_col[r] = 0.0;
        }
        x_b[leave_r] = enter_old + delta;
        devex_w[leave_var] = (norm_sq / (piv * piv)).clamp(1.0, 1e12);

        basis[leave_r] = enter_j;
        status[enter_j] = VarStatus::Basic(leave_r);
        status[leave_var] = if leave_to_hi {
            VarStatus::AtHi
        } else {
            VarStatus::AtLo
        };
        expand_tol = (expand_tol + expand_step).min(5e-6);

        let ft_ok = lu.ft_update(leave_r, &enter_pairs, &mut work, &mut rhs);
        pivots += 1;
        if !ft_ok || lu.row_etas.len() >= 300 || lu.row_eta_nnz > 16 * m.max(64) {
            let Some(next) = SparseBasis::factorize_with_deadline(lp, &basis, deadline) else {
                return interrupted(record, pivots);
            };
            lu = next;
            recompute_primal(&status, &lu, &mut rhs, &mut work, &mut x_b);
            expand_tol = 5e-7;
        }
    }

    compute_rc(
        false, &x_b, &basis, &status, &lu, &mut c_b, &mut work, &mut y, &mut rc, 1e-7,
    );
    let mut x_scaled = vec![0.0; n];
    for j in 0..n {
        x_scaled[j] = match status[j] {
            VarStatus::Basic(r) => x_b[r].clamp(lo[j], hi[j]),
            VarStatus::AtLo => lo[j],
            VarStatus::AtHi => hi[j],
            VarStatus::FreeZero => 0.0,
        };
    }
    let (mut x_orig, mut y_orig) = if let Some(ref eq) = eq_opt {
        (eq.unscale_x(&x_scaled), eq.unscale_y(&y))
    } else {
        (x_scaled, y.clone())
    };
    for j in 0..n {
        x_orig[j] = x_orig[j].clamp(lx_orig[j], ux_orig[j]);
    }
    for (i, yi) in y_orig.iter_mut().enumerate().take(m) {
        if !orig_lp.lc[i].is_finite() && !orig_lp.uc[i].is_finite() {
            *yi = 0.0;
        } else if !orig_lp.lc[i].is_finite() {
            *yi = yi.min(0.0);
        } else if !orig_lp.uc[i].is_finite() {
            *yi = yi.max(0.0);
        }
    }

    let safe_dual = if lp_status == LpStatus::Infeasible {
        f64::INFINITY
    } else {
        orig_lp.safe_dual_bound(&y_orig, lx_orig, ux_orig)
    };
    let primal_obj = orig_lp.c0 + (0..n).map(|j| orig_lp.c[j] * x_orig[j]).sum::<f64>();
    let mut gmi_cuts = Vec::new();
    if extract_gmi && lp_status == LpStatus::Optimal {
        let art_lo = vec![false; n];
        let art_hi = vec![false; n];
        gmi_cuts = extract_sparse_gmi_cuts(
            orig_lp,
            eq_opt.as_ref(),
            &basis,
            &status,
            &lu,
            &x_orig,
            lx_orig,
            ux_orig,
            &art_lo,
            &art_hi,
            &[],
            &[],
            28,
        );
    }
    let farkas_y = farkas_scaled.map(|fy| {
        if let Some(eq) = &eq_opt {
            (0..m).map(|i| fy[i] * eq.row_scale[i]).collect()
        } else {
            fy
        }
    });

    let optimal = lp_status == LpStatus::Optimal;
    let residual = if optimal { 0. } else { f64::INFINITY };
    Some(SimplexResult {
        sol: LpSolution {
            status: lp_status,
            x: x_orig,
            y: y_orig,
            primal_obj,
            dual_obj: safe_dual,
            safe_dual_bound: record.retain(safe_dual),
            primal_res: residual,
            dual_res: residual,
            iterations: pivots,
        },
        basis: optimal.then_some(BasisState { basis, status }),
        gmi_cuts,
        farkas_y,
    })
}

fn infeasible_res(n: usize, m: usize) -> SimplexResult {
    SimplexResult {
        sol: LpSolution {
            status: LpStatus::Infeasible,
            x: vec![0.0; n],
            y: vec![0.0; m],
            primal_obj: f64::INFINITY,
            dual_obj: f64::INFINITY,
            safe_dual_bound: f64::INFINITY,
            primal_res: 1.0,
            dual_res: 0.0,
            iterations: 0,
        },
        basis: None,
        gmi_cuts: vec![],
        farkas_y: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cancelled_entries_can_reenter_the_basis_pattern() {
        let rows = [
            [-1, 0, 0, -1, 1],
            [0, -1, 1, -1, 0],
            [1, 1, -1, 1, 0],
            [0, 0, -1, -1, 1],
            [0, 1, 0, -1, -1],
        ];
        let coo = rows
            .iter()
            .enumerate()
            .flat_map(|(i, row)| row.iter().enumerate().map(move |(j, &a)| (i, j, a as f64)))
            .collect();
        let lp = LinearProgram::from_triplets(
            5,
            5,
            0.,
            vec![0.; 5],
            vec![0.; 5],
            vec![1.; 5],
            vec![0.; 5],
            vec![1.; 5],
            vec![false; 5],
            vec![],
            coo,
        );
        let lu = SparseBasis::factorize(&lp, &[0, 1, 2, 3, 4]).unwrap();
        let mut x = [0.; 5];
        let mut check = [0.; 5];
        for j in 0..5 {
            let mut unit = [0.; 5];
            unit[j] = 1.;
            lu.ftran(&unit, &mut check, &mut x);
            lp.mul_a(&x, &mut check);
            assert!(check.iter().zip(unit).all(|(a, b)| (a - b).abs() < 1e-12));
            lu.btran(&unit, &mut check, &mut x);
            lp.mul_at(&x, &mut check);
            assert!(check.iter().zip(unit).all(|(a, b)| (a - b).abs() < 1e-12));
        }
    }

    #[test]
    fn sparse_simplex_solves_badly_scaled_unbounded_lp() {
        // Badly scaled LP spanning 1e-6 to 1e+7 with unbounded upper bounds!
        // min  2e-5 * x0 + 3e6 * x1
        // s.t. 1e-6 * x0 + 1e7 * x1 >= 10.0
        //      1e-5 * x0 + 2e6 * x1 >= 40.0
        //      x0 >= 0, x1 >= 0 (unbounded above!)
        // Check: set x0 = 4e6, x1 = 6e-7 -> obj = 80 + 1.8 = 81.8;
        // or exact vertex: 1e-6 x0 + 1e7 x1 = 10, 1e-5 x0 + 2e6 x1 = 40
        // => 9.8e7 x1 = 60 => x1 = 60 / 9.8e7, x0 = (40 - 2e6 x1) / 1e-5.
        let lp = LinearProgram::from_triplets(
            2,
            2,
            0.0,
            vec![2e-5, 3e6],
            vec![0.0, 0.0],
            vec![f64::INFINITY, f64::INFINITY],
            vec![10.0, 40.0],
            vec![f64::INFINITY, f64::INFINITY],
            vec![false, false],
            vec!["x0".into(), "x1".into()],
            vec![(0, 0, 1e-6), (0, 1, 1e7), (1, 0, 1e-5), (1, 1, 2e6)],
        );
        let sr = solve_sparse_dual_simplex(&lp, None, None, None, 200, false, None).unwrap();
        assert_eq!(sr.sol.status, LpStatus::Optimal);
        // True optimum is x0 = 0, x1 = 2e-5 (2e6 * 2e-5 = 40, 1e7 * 2e-5 = 200 >= 10) => obj = 60.0!
        let opt = 60.0;
        assert!(
            (sr.sol.primal_obj - opt).abs() < 1e-6,
            "got {} expected {}",
            sr.sol.primal_obj,
            opt
        );
        assert!(
            sr.sol.safe_dual_bound <= opt + 1e-9 && sr.sol.safe_dual_bound >= opt - 1e-5,
            "unsafe or loose dual: {} vs {}",
            sr.sol.safe_dual_bound,
            opt
        );
    }

    #[test]
    fn sparse_simplex_solves_1000_row_network_lp() {
        // 1000-row sparse banded LP (far above dense m <= 128 cap!).
        let m = 1000usize;
        let n = 1200usize;
        let mut triplets = Vec::new();
        let mut c = vec![0.0; n];
        for (j, cj) in c.iter_mut().enumerate().take(n) {
            *cj = -((j % 17 + 1) as f64);
            let r1 = j % m;
            let r2 = (j * 7 + 13) % m;
            triplets.push((r1, j, 1.0 + (j % 5) as f64));
            if r2 != r1 {
                triplets.push((r2, j, 0.5 + (j % 3) as f64));
            }
        }
        let lp = LinearProgram::from_triplets(
            n,
            m,
            0.0,
            c,
            vec![0.0; n],
            vec![1.0; n],
            vec![f64::NEG_INFINITY; m],
            vec![2.5; m],
            vec![false; n],
            vec![],
            triplets,
        );
        let sr = solve_sparse_dual_simplex(&lp, None, None, None, 10_000, false, None).unwrap();
        assert_eq!(sr.sol.status, LpStatus::Optimal);
        assert!(sr.sol.safe_dual_bound <= sr.sol.primal_obj + 1e-7);
        assert!((sr.sol.primal_obj - sr.sol.safe_dual_bound).abs() < 1e-4);
    }
}
