//! True Conflict-Driven Clause Learning (CDCL) + Lazy Clause Generation (LCG) CP Solver!
//!
//! Brings Google OR-Tools CP-SAT-style exact combinatorial reasoning into Kortral with
//! zero external dependencies and `#![forbid(unsafe_code)]`:
//!   - 2-Watched-Literal Unit Propagation with MiniSat blocker literals
//!   - 1-UIP Conflict Analysis, LBD clause quality scoring, non-chronological backjumping
//!   - VSIDS binary max-heap variable selection + Phase Saving + Luby geometric restarts
//!   - Integer Order Encoding (`[x == v]` + `[x <= v]`) directly from Kortral's compiled DAG
//!   - Exact encodings & lazy bound-explanation propagators for:
//!       * `distinct(...)` (`Op::AllDifferent`), `!=`, `|x - y| != c` (Graph Coloring, Latin Squares, N-Queens!)
//!       * Relational & offset constraints (`x + c <= y`, `x == y`, `x < y`, `x != y`)
//!       * Arbitrary Boolean & reified expressions (`and`, `or`, `not`, `iif`)
//!       * Lazy Linear Pseudo-Boolean / Arithmetic constraints (`sum a_j x_j <= b`) with exact
//!         on-demand explanation clauses fed straight into 1-UIP conflict analysis!
//!       * Iterative clause-preserving exact optimization (`minimize max(x)` / `minimize sum a_j x_j`)!
use super::{
    lp::{LinearProgram, LpStatus},
    simplex::{BasisState, solve_dual_simplex},
    *,
};
use crate::model::{Id, Op, OpCode};
use crate::time::Instant;
use std::collections::HashMap;

const UNDEF: i8 = 0;
const TRUE: i8 = 1;
const FALSE: i8 = -1;

#[inline]
const fn pos_lit(var: usize) -> u32 {
    (var as u32) << 1
}
#[inline]
const fn neg_lit(var: usize) -> u32 {
    ((var as u32) << 1) | 1
}
#[inline]
const fn not_lit(lit: u32) -> u32 {
    lit ^ 1
}
#[inline]
const fn lit_var(lit: u32) -> usize {
    (lit >> 1) as usize
}
#[inline]
const fn lit_sign(lit: u32) -> i8 {
    if (lit & 1) == 0 { TRUE } else { FALSE }
}

#[inline]
fn lit_val_slice(assigns: &[i8], lit: u32) -> i8 {
    let a = assigns[lit_var(lit)];
    if a == UNDEF {
        UNDEF
    } else if a == lit_sign(lit) {
        TRUE
    } else {
        FALSE
    }
}

/// Binary max-heap ordered by VSIDS `activity[var]`.
#[derive(Clone)]
struct VsidsHeap {
    heap: Vec<usize>,
    pos: Vec<usize>,
}

impl VsidsHeap {
    fn new(n: usize) -> Self {
        Self {
            heap: Vec::with_capacity(n),
            pos: vec![usize::MAX; n],
        }
    }
    fn ensure_len(&mut self, n: usize) {
        if self.pos.len() < n {
            self.pos.resize(n, usize::MAX);
        }
    }
    fn sift_up(&mut self, mut i: usize, act: &[f64]) {
        let v = self.heap[i];
        let av = act[v];
        while i > 0 {
            let p = (i - 1) >> 1;
            let pv = self.heap[p];
            if act[pv] >= av {
                break;
            }
            self.heap[i] = pv;
            self.pos[pv] = i;
            i = p;
        }
        self.heap[i] = v;
        self.pos[v] = i;
    }
    fn sift_down(&mut self, mut i: usize, act: &[f64]) {
        let n = self.heap.len();
        let v = self.heap[i];
        let av = act[v];
        loop {
            let l = (i << 1) + 1;
            if l >= n {
                break;
            }
            let r = l + 1;
            let best = if r < n && act[self.heap[r]] > act[self.heap[l]] {
                r
            } else {
                l
            };
            let bv = self.heap[best];
            if av >= act[bv] {
                break;
            }
            self.heap[i] = bv;
            self.pos[bv] = i;
            i = best;
        }
        self.heap[i] = v;
        self.pos[v] = i;
    }
    fn insert(&mut self, v: usize, act: &[f64]) {
        if self.pos[v] == usize::MAX {
            let idx = self.heap.len();
            self.heap.push(v);
            self.pos[v] = idx;
            self.sift_up(idx, act);
        }
    }
    fn increase(&mut self, v: usize, act: &[f64]) {
        let idx = self.pos[v];
        if idx != usize::MAX {
            self.sift_up(idx, act);
        }
    }
    fn pop(&mut self, act: &[f64]) -> Option<usize> {
        if self.heap.is_empty() {
            return None;
        }
        let top = self.heap[0];
        self.pos[top] = usize::MAX;
        let last = self.heap.pop().unwrap();
        if !self.heap.is_empty() {
            self.heap[0] = last;
            self.pos[last] = 0;
            self.sift_down(0, act);
        }
        Some(top)
    }
}

#[derive(Clone)]
struct Clause {
    lits: Vec<u32>,
    #[allow(dead_code)]
    learned: bool,
    #[allow(dead_code)]
    lbd: u32,
}

/// Lazy integer linear constraint `sum_k coeff_k * x_{var_k} <= rhs` evaluated via order literals `[x <= v]`.
#[derive(Clone)]
struct LazyLinear {
    terms: Vec<(usize, i64)>, // (orig_int_var, coeff)
    rhs: i64,
}

/// Reified linear constraint `x_b == 1 => sum a_j x_j <= rhs` with exact LCG explanations!
#[derive(Clone)]
struct ReifLinear {
    b_var: usize,
    terms: Vec<(usize, i64)>,
    rhs: i64,
}

/// Global `Cumulative` resource constraint: tasks `i` start at `starts[i]`, run for `durs[i]`,
/// consume `dems[i]` units of renewable resource, total load at every instant `<= cap`!
#[derive(Clone)]
struct CumulativeConstraint {
    starts: Vec<usize>,
    durs: Vec<i64>,
    dems: Vec<i64>,
    cap: i64,
}

/// Encoding metadata for one original integer decision variable `x_j in [lo..=hi]`.
/// Supports BOTH dense order+one-hot (`span <= 512`) AND Huub/CP-SAT Lazy On-Demand Order Literals
/// (`lazy_le`, `O(1)` upfront memory for arbitrarily huge domains like `[0, 1_000_000_000]`)!
#[derive(Clone)]
struct IntVarEnc {
    lo: i64,
    hi: i64,
    /// `eq_var[v - lo]` = SAT variable for `[x_j == v]` (dense mode only).
    eq_var: Vec<usize>,
    /// `le_var[v - lo]` = SAT variable for `[x_j <= v]` for `v in lo..hi` (dense mode only).
    le_var: Vec<usize>,
    /// Sorted `(threshold_v, sat_var)` for `[x_j <= threshold_v]` allocated lazily on demand (lazy mode!).
    lazy_le: Vec<(i64, usize)>,
}

impl IntVarEnc {
    #[inline]
    fn is_lazy(&self) -> bool {
        self.le_var.is_empty() && self.hi > self.lo
    }
    #[inline]
    fn le_lit(&self, v: i64) -> Option<u32> {
        if v < self.lo || v >= self.hi {
            return None;
        }
        if !self.le_var.is_empty() {
            Some(pos_lit(self.le_var[(v - self.lo) as usize]))
        } else {
            self.lazy_le
                .binary_search_by_key(&v, |&(val, _)| val)
                .ok()
                .map(|idx| pos_lit(self.lazy_le[idx].1))
        }
    }
    #[inline]
    fn ge_lit(&self, v: i64) -> Option<u32> {
        if v <= self.lo || v > self.hi {
            return None;
        }
        let thr = v - 1;
        if !self.le_var.is_empty() {
            Some(neg_lit(self.le_var[(thr - self.lo) as usize]))
        } else {
            self.lazy_le
                .binary_search_by_key(&thr, |&(val, _)| val)
                .ok()
                .map(|idx| neg_lit(self.lazy_le[idx].1))
        }
    }
    #[inline]
    fn cur_lo(&self, assigns: &[i8]) -> i64 {
        let mut l = self.lo;
        if !self.le_var.is_empty() {
            for (idx, &lv) in self.le_var.iter().enumerate() {
                if assigns[lv] == FALSE {
                    l = self.lo + idx as i64 + 1;
                }
            }
        } else {
            for &(v, lv) in &self.lazy_le {
                if assigns[lv] == FALSE && v + 1 > l {
                    l = v + 1;
                }
            }
        }
        l
    }
    #[inline]
    fn cur_hi(&self, assigns: &[i8]) -> i64 {
        if !self.le_var.is_empty() {
            for (idx, &lv) in self.le_var.iter().enumerate() {
                if assigns[lv] == TRUE {
                    return self.lo + idx as i64;
                }
            }
        } else {
            for &(v, lv) in &self.lazy_le {
                if assigns[lv] == TRUE {
                    return v;
                }
            }
        }
        self.hi
    }
}

fn luby(mut i: u64) -> u64 {
    let mut size = 1u64;
    let mut seq = 0u32;
    while size < i + 1 {
        seq += 1;
        size = 2 * size + 1;
    }
    while size - 1 != i {
        size = (size - 1) >> 1;
        seq -= 1;
        i %= size;
    }
    1u64 << seq
}

/// Self-contained 2-Watched-Literal CDCL + Lazy Clause Generation Core.
#[derive(Clone)]
struct CdclSolver {
    n_vars: usize,
    clauses: Vec<Clause>,
    watches: Vec<Vec<(usize, u32)>>, // lit -> Vec<(clause_id, blocker_lit)>
    assigns: Vec<i8>,
    saved_phase: Vec<i8>,
    level: Vec<u32>,
    reason: Vec<usize>, // usize::MAX = decision / root
    trail: Vec<u32>,
    trail_lim: Vec<usize>,
    qhead: usize,
    activity: Vec<f64>,
    var_inc: f64,
    heap: VsidsHeap,
    seen: Vec<bool>,
    conflicts: u64,
    propagations: u64,
    unsat_at_root: bool,
    // Lazy Clause Generation state for integer order-encoded linear constraints:
    int_encs: Vec<IntVarEnc>,
    lazy_lin: Vec<LazyLinear>,
    /// Map from SAT var -> optional `(orig_int_var)` for triggering only incident lazy linear rows.
    sat_to_int: Vec<Option<usize>>,
    int_to_lin: Vec<Vec<usize>>,
    /// Embedded CP-SAT Dual Simplex LP Relaxation + Polymatroid AllDifferent Facets!
    lp_relax: Option<LinearProgram>,
    lp_basis: Option<BasisState>,
    /// Active upper bound on `lp_relax` objective (`obj <= lim`) during optimization search.
    lp_obj_limit: Option<i64>,
    /// Difference-Logic Theory Graph (`(u, v, c)` encoding `x_u - x_v <= c`) powering Huub-style
    /// transitive shortest-path bound propagation & 2-literal negative-cycle/chain 1-UIP clauses!
    diff_edges: Vec<(usize, usize, i64)>,
    /// Global `AllDifferent` groups for Hall-Interval Bound-Consistency LCG Propagation!
    all_diffs: Vec<Vec<usize>>,
    /// Global `Cumulative` resource constraints for Time-Table & Energetic-Reasoning LCG Propagation!
    cumulatives: Vec<CumulativeConstraint>,
    /// Global `Circuit(succ)` constraints for Tarjan/DFS Subtour-Elimination Lazy Nogood LCG!
    circuits: Vec<(Vec<usize>, i64)>, // (succ_vars, index_base: 0 or 1)
    /// Reified linear constraints `x_b == 1 => sum a_j x_j <= rhs` with exact LCG explanations!
    reif_lin: Vec<ReifLinear>,
    /// Optional DRAT proof log recording every learned 1-UIP clause in DIMACS signed-literal format!
    drat_log: Option<Vec<Vec<i32>>>,
    /// Number of deterministically allocated static SAT variables before lazy search-time literals
    /// (`ensure_le_lit`): ONLY variables `< static_vars` share identical semantics across portfolio workers!
    static_vars: usize,
}

impl CdclSolver {
    fn new() -> Self {
        Self {
            n_vars: 0,
            clauses: Vec::new(),
            watches: Vec::new(),
            assigns: Vec::new(),
            saved_phase: Vec::new(),
            level: Vec::new(),
            reason: Vec::new(),
            trail: Vec::new(),
            trail_lim: Vec::new(),
            qhead: 0,
            activity: Vec::new(),
            var_inc: 1.0,
            heap: VsidsHeap::new(0),
            seen: Vec::new(),
            conflicts: 0,
            propagations: 0,
            unsat_at_root: false,
            int_encs: Vec::new(),
            lazy_lin: Vec::new(),
            sat_to_int: Vec::new(),
            int_to_lin: Vec::new(),
            lp_relax: None,
            lp_basis: None,
            lp_obj_limit: None,
            diff_edges: Vec::new(),
            all_diffs: Vec::new(),
            cumulatives: Vec::new(),
            circuits: Vec::new(),
            reif_lin: Vec::new(),
            drat_log: None,
            static_vars: 0,
        }
    }

    /// Lazily materialize order literal `[x_{iv} <= v]` on demand (Huub/CP-SAT architecture!).
    /// Inserts exact monotonicity implications against immediate sorted neighbors so `[0, 10^9]`
    /// integer domains consume O(1) upfront RAM and O(log span) SAT literals during search!
    fn ensure_le_lit(&mut self, iv: usize, v: i64) -> Option<u32> {
        let lo = self.int_encs[iv].lo;
        let hi = self.int_encs[iv].hi;
        if v < lo || v >= hi {
            return None;
        }
        if !self.int_encs[iv].le_var.is_empty() {
            return Some(pos_lit(self.int_encs[iv].le_var[(v - lo) as usize]));
        }
        match self.int_encs[iv]
            .lazy_le
            .binary_search_by_key(&v, |&(val, _)| val)
        {
            Ok(idx) => Some(pos_lit(self.int_encs[iv].lazy_le[idx].1)),
            Err(pos) => {
                let sv = self.new_var(Some(iv));
                self.int_encs[iv].lazy_le.insert(pos, (v, sv));
                let prev_sv = if pos > 0 {
                    Some(self.int_encs[iv].lazy_le[pos - 1].1)
                } else {
                    None
                };
                let next_sv = if pos + 1 < self.int_encs[iv].lazy_le.len() {
                    Some(self.int_encs[iv].lazy_le[pos + 1].1)
                } else {
                    None
                };
                // Link `[x <= v_prev] -> [x <= v]` and `[x <= v] -> [x <= v_next]` safely!
                if let Some(psv) = prev_sv {
                    let l0 = pos_lit(sv);
                    let l1 = neg_lit(psv);
                    let cid = self.clauses.len();
                    self.clauses.push(Clause {
                        lits: vec![l0, l1],
                        learned: false,
                        lbd: 0,
                    });
                    self.watches[not_lit(l0) as usize].push((cid, l1));
                    self.watches[not_lit(l1) as usize].push((cid, l0));
                    if self.assigns[psv] == TRUE && self.assigns[sv] == UNDEF {
                        self.enqueue(l0, cid);
                    }
                }
                if let Some(nsv) = next_sv {
                    let l0 = neg_lit(sv);
                    let l1 = pos_lit(nsv);
                    let cid = self.clauses.len();
                    self.clauses.push(Clause {
                        lits: vec![l0, l1],
                        learned: false,
                        lbd: 0,
                    });
                    self.watches[not_lit(l0) as usize].push((cid, l1));
                    self.watches[not_lit(l1) as usize].push((cid, l0));
                    if self.assigns[nsv] == FALSE && self.assigns[sv] == UNDEF {
                        self.enqueue(l0, cid);
                    }
                }
                Some(pos_lit(sv))
            }
        }
    }

    #[inline]
    fn ensure_ge_lit(&mut self, iv: usize, v: i64) -> Option<u32> {
        if v <= self.int_encs[iv].lo || v > self.int_encs[iv].hi {
            None
        } else {
            self.ensure_le_lit(iv, v - 1).map(not_lit)
        }
    }

    fn new_var(&mut self, int_owner: Option<usize>) -> usize {
        let v = self.n_vars;
        self.n_vars += 1;
        self.watches.push(Vec::new());
        self.watches.push(Vec::new());
        self.assigns.push(UNDEF);
        self.saved_phase.push(FALSE);
        self.level.push(0);
        self.reason.push(usize::MAX);
        self.activity.push(0.0);
        self.seen.push(false);
        self.sat_to_int.push(int_owner);
        self.heap.ensure_len(self.n_vars);
        self.heap.insert(v, &self.activity);
        v
    }

    #[inline]
    fn lit_val(&self, lit: u32) -> i8 {
        let a = self.assigns[lit_var(lit)];
        if a == UNDEF {
            UNDEF
        } else if a == lit_sign(lit) {
            TRUE
        } else {
            FALSE
        }
    }

    #[inline]
    fn decision_level(&self) -> u32 {
        self.trail_lim.len() as u32
    }

    fn enqueue(&mut self, lit: u32, reason: usize) -> bool {
        let val = self.lit_val(lit);
        if val != UNDEF {
            return val == TRUE;
        }
        let v = lit_var(lit);
        let s = lit_sign(lit);
        self.assigns[v] = s;
        self.saved_phase[v] = s;
        self.level[v] = self.decision_level();
        self.reason[v] = reason;
        self.trail.push(lit);
        true
    }

    fn add_clause(&mut self, mut lits: Vec<u32>, learned: bool, lbd: u32) -> Option<usize> {
        if !learned {
            lits.sort_unstable();
            lits.dedup();
            // Check tautology `x v !x` and strip root-false literals!
            let mut j = 0;
            for i in 0..lits.len() {
                let l = lits[i];
                if i + 1 < lits.len() && lits[i + 1] == not_lit(l) {
                    return None; // tautology
                }
                match self.lit_val(l) {
                    TRUE if self.level[lit_var(l)] == 0 => return None,
                    FALSE if self.level[lit_var(l)] == 0 => continue,
                    _ => {
                        lits[j] = l;
                        j += 1;
                    }
                }
            }
            lits.truncate(j);
        }
        if lits.is_empty() {
            self.unsat_at_root = true;
            return None;
        }
        if lits.len() == 1 {
            if !self.enqueue(lits[0], usize::MAX) {
                self.unsat_at_root = true;
            }
            return None;
        }
        let cid = self.clauses.len();
        let (l0, l1) = (lits[0], lits[1]);
        self.clauses.push(Clause { lits, learned, lbd });
        self.watches[not_lit(l0) as usize].push((cid, l1));
        self.watches[not_lit(l1) as usize].push((cid, l0));
        Some(cid)
    }

    /// Current tightened `[cur_lo, cur_hi]` of integer variable `iv` from active order literals!
    fn cur_int_bounds(&self, iv: usize) -> (i64, i64) {
        let enc = &self.int_encs[iv];
        (enc.cur_lo(&self.assigns), enc.cur_hi(&self.assigns))
    }

    /// Lazy Clause Generation linear bound propagation on active `LazyLinear` rows!
    /// Whenever a linear row forces a new bound `[x_j <= v]` or `[x_j >= v]` (or conflict),
    /// lazily builds the EXACT minimal explanation clause and feeds it directly into CDCL!
    fn propagate_lazy_linear(&mut self, touched_int: usize) -> Option<usize> {
        let row_ids = self.int_to_lin[touched_int].clone();
        for rid in row_ids {
            let rhs = self.lazy_lin[rid].rhs;
            let n_terms = self.lazy_lin[rid].terms.len();
            let mut min_act = 0i128;
            let mut cur_lo = [0i64; 32];
            let mut cur_hi = [0i64; 32];
            if n_terms > 32 {
                continue;
            }
            for t in 0..n_terms {
                let (iv, a) = self.lazy_lin[rid].terms[t];
                let (l, h) = self.cur_int_bounds(iv);
                cur_lo[t] = l;
                cur_hi[t] = h;
                min_act += if a >= 0 {
                    (a as i128) * (l as i128)
                } else {
                    (a as i128) * (h as i128)
                };
            }
            let slack = (rhs as i128) - min_act;
            if slack < 0 {
                // Lazy conflict clause: negation of current lower/upper bounds that caused `min_act > rhs`!
                let mut expl = Vec::with_capacity(n_terms);
                for t in 0..n_terms {
                    let (iv, a) = self.lazy_lin[rid].terms[t];
                    let enc = &self.int_encs[iv];
                    if a > 0 {
                        // Used `x >= cur_lo[t]` <=> `!le(cur_lo - 1)`; negate => `le(cur_lo - 1)`!
                        if let Some(lit) = enc.le_lit(cur_lo[t] - 1) {
                            expl.push(lit);
                        }
                    } else if a < 0 {
                        // Used `x <= cur_hi[t]` <=> `le(cur_hi)`; negate => `!le(cur_hi)`!
                        if let Some(lit) = enc.ge_lit(cur_hi[t] + 1) {
                            expl.push(lit);
                        }
                    }
                }
                if expl.is_empty() {
                    self.unsat_at_root = true;
                    return Some(usize::MAX);
                }
                if expl.len() == 1 {
                    self.enqueue(expl[0], usize::MAX);
                    return Some(usize::MAX);
                }
                // Place highest-level literals at indices 0, 1 so 1-UIP conflict analysis works cleanly!
                expl.sort_by(|&a, &b| self.level[lit_var(b)].cmp(&self.level[lit_var(a)]));
                let cid = self.clauses.len();
                let (l0, l1) = (expl[0], expl[1]);
                self.clauses.push(Clause {
                    lits: expl,
                    learned: true,
                    lbd: 3,
                });
                self.watches[not_lit(l0) as usize].push((cid, l1));
                self.watches[not_lit(l1) as usize].push((cid, l0));
                return Some(cid);
            }
            // Check each term for forced bound propagation!
            for t in 0..n_terms {
                let (iv, a) = self.lazy_lin[rid].terms[t];
                if a == 0 {
                    continue;
                }
                let (new_lit, triggered) = if a > 0 {
                    let max_inc = (slack / (a as i128)) as i64;
                    let new_hi = cur_lo[t].saturating_add(max_inc);
                    if new_hi < cur_hi[t] {
                        (self.ensure_le_lit(iv, new_hi), true)
                    } else {
                        (None, false)
                    }
                } else {
                    let max_dec = (slack / ((-a) as i128)) as i64;
                    let new_lo = cur_hi[t].saturating_sub(max_dec);
                    if new_lo > cur_lo[t] {
                        (self.ensure_ge_lit(iv, new_lo), true)
                    } else {
                        (None, false)
                    }
                };
                if triggered
                    && let Some(prop_lit) = new_lit
                    && self.lit_val(prop_lit) == UNDEF
                {
                    let mut expl = Vec::with_capacity(n_terms);
                    expl.push(prop_lit);
                    for k in 0..n_terms {
                        if k == t {
                            continue;
                        }
                        let (kv, ka) = self.lazy_lin[rid].terms[k];
                        let kenc = &self.int_encs[kv];
                        if ka > 0 {
                            if let Some(l) = kenc.le_lit(cur_lo[k] - 1) {
                                expl.push(l);
                            }
                        } else if ka < 0
                            && let Some(l) = kenc.ge_lit(cur_hi[k] + 1)
                        {
                            expl.push(l);
                        }
                    }
                    if expl.len() == 1 {
                        self.enqueue(prop_lit, usize::MAX);
                    } else {
                        // Watch `expl[0]` (the propagated literal) and highest-level falsified literal `expl[1]`!
                        let mut best_k = 1usize;
                        for k in 2..expl.len() {
                            if self.level[lit_var(expl[k])] > self.level[lit_var(expl[best_k])] {
                                best_k = k;
                            }
                        }
                        expl.swap(1, best_k);
                        let cid = self.clauses.len();
                        let (l0, l1) = (expl[0], expl[1]);
                        self.clauses.push(Clause {
                            lits: expl,
                            learned: true,
                            lbd: 3,
                        });
                        self.watches[not_lit(l0) as usize].push((cid, l1));
                        self.watches[not_lit(l1) as usize].push((cid, l0));
                        self.enqueue(prop_lit, cid);
                    }
                }
            }
        }
        None
    }

    /// Hall-Interval `AllDifferent` Bound-Consistency LCG Propagator (Lopez-Ortiz / Puget):
    /// Detects any interval `[a, b]` containing `|S| >= b - a + 1` active variable domains;
    /// - If `|S| > b - a + 1`: emits minimal Hall-set 1-UIP conflict clause!
    /// - If `|S| == b - a + 1`: strips `[a, b]` from every overlapping variable outside `S` with minimal Hall explanation!
    fn propagate_all_different(&mut self) -> Option<usize> {
        if self.all_diffs.is_empty() {
            return None;
        }
        let n_groups = self.all_diffs.len();
        for g_idx in 0..n_groups {
            let k = self.all_diffs[g_idx].len();
            if !(3..=64).contains(&k) {
                continue;
            }
            let mut ivs: Vec<(usize, i64, i64)> = Vec::with_capacity(k);
            for idx in 0..k {
                let v = self.all_diffs[g_idx][idx];
                let enc = &self.int_encs[v];
                let lo = enc.cur_lo(&self.assigns);
                let hi = enc.cur_hi(&self.assigns);
                if lo > hi {
                    return None;
                }
                ivs.push((v, lo, hi));
            }
            // Sort by upper bound `hi` ascending; scan candidate Hall intervals `[lo_min, hi_r]`!
            ivs.sort_unstable_by_key(|&(_, lo, hi)| (hi, lo));
            for r in 0..k {
                let b = ivs[r].2;
                // Test distinct lower-bound anchors `a <= b` among variables ending at or before `b`!
                for l in 0..=r {
                    let a = ivs[l].1;
                    if a > b || (b - a + 1) as usize > k {
                        continue;
                    }
                    let cap = (b - a + 1) as usize;
                    let mut in_hall: Vec<usize> = Vec::with_capacity(r + 1);
                    for &(v, vlo, vhi) in &ivs[..=r] {
                        if vlo >= a && vhi <= b {
                            in_hall.push(v);
                        }
                    }
                    if in_hall.len() > cap {
                        // HALL-SET OVERFLOW CONFLICT -> minimal 1-UIP clause over `in_hall[..cap+1]`!
                        let mut expl = Vec::with_capacity((cap + 1) * 2);
                        for &v in in_hall.iter().take(cap + 1) {
                            let enc = &self.int_encs[v];
                            if let Some(l1) = enc.le_lit(a - 1) {
                                expl.push(l1);
                            }
                            if let Some(l2) = enc.ge_lit(b + 1) {
                                expl.push(l2);
                            }
                        }
                        expl.sort_unstable();
                        expl.dedup();
                        if expl.is_empty() {
                            self.unsat_at_root = true;
                            return Some(usize::MAX);
                        }
                        let max_lvl = expl
                            .iter()
                            .map(|&lt| self.level[lit_var(lt)])
                            .max()
                            .unwrap_or(0);
                        if max_lvl == 0 {
                            self.unsat_at_root = true;
                            return Some(usize::MAX);
                        }
                        if max_lvl < self.decision_level() {
                            self.cancel_until(max_lvl);
                        }
                        if expl.len() == 1 {
                            self.cancel_until(0);
                            let l0 = expl[0];
                            if self.lit_val(l0) == FALSE {
                                self.unsat_at_root = true;
                                return Some(usize::MAX);
                            }
                            self.enqueue(l0, usize::MAX);
                            return None;
                        }
                        expl.sort_by(|&x, &y| self.level[lit_var(y)].cmp(&self.level[lit_var(x)]));
                        let cid = self.clauses.len();
                        let (l0, l1) = (expl[0], expl[1]);
                        self.clauses.push(Clause {
                            lits: expl,
                            learned: true,
                            lbd: 3,
                        });
                        self.watches[not_lit(l0) as usize].push((cid, l1));
                        self.watches[not_lit(l1) as usize].push((cid, l0));
                        return Some(cid);
                    }
                    if in_hall.len() == cap && cap >= 2 && cap < k {
                        // EXACT HALL INTERVAL `[a, b]` -> propagate bounds for any outside variable overlapping `[a, b]`!
                        for &(v, vlo, vhi) in &ivs {
                            if vlo >= a && vhi <= b {
                                continue; // member of Hall set
                            }
                            let prop_lit = if vlo >= a && vlo <= b {
                                self.int_encs[v].ge_lit(b + 1)
                            } else if vhi >= a && vhi <= b {
                                self.int_encs[v].le_lit(a - 1)
                            } else {
                                None
                            };
                            if let Some(pl) = prop_lit
                                && self.lit_val(pl) == UNDEF
                            {
                                let mut expl = vec![pl];
                                for &hv in &in_hall {
                                    let enc = &self.int_encs[hv];
                                    if let Some(l1) = enc.le_lit(a - 1) {
                                        expl.push(l1);
                                    }
                                    if let Some(l2) = enc.ge_lit(b + 1) {
                                        expl.push(l2);
                                    }
                                }
                                if vlo >= a && vlo <= b {
                                    if let Some(lv) = self.int_encs[v].le_lit(a - 1) {
                                        expl.push(lv);
                                    }
                                } else if let Some(uv) = self.int_encs[v].ge_lit(b + 1) {
                                    expl.push(uv);
                                }
                                expl.sort_unstable();
                                expl.dedup();
                                if let Some(pos0) = expl.iter().position(|&x| x == pl) {
                                    expl.swap(0, pos0);
                                }
                                if expl.len() == 1 {
                                    self.enqueue(pl, usize::MAX);
                                } else {
                                    let mut best_idx = 1usize;
                                    for idx in 2..expl.len() {
                                        if self.level[lit_var(expl[idx])]
                                            > self.level[lit_var(expl[best_idx])]
                                        {
                                            best_idx = idx;
                                        }
                                    }
                                    expl.swap(1, best_idx);
                                    let cid = self.clauses.len();
                                    let (l0, l1) = (expl[0], expl[1]);
                                    self.clauses.push(Clause {
                                        lits: expl,
                                        learned: true,
                                        lbd: 3,
                                    });
                                    self.watches[not_lit(l0) as usize].push((cid, l1));
                                    self.watches[not_lit(l1) as usize].push((cid, l0));
                                    self.enqueue(pl, cid);
                                }
                            }
                        }
                    }
                }
            }
        }
        None
    }

    /// Global `Circuit(succ)` Subtour-Elimination Lazy Nogood LCG Propagator:
    /// Walks fixed successor chains `u -> succ[u]`; if ANY directed cycle has length `< n`,
    /// emits the exact minimal subtour-elimination clause `OR_{u in C} (succ[u] != next[u])`!
    fn propagate_circuit(&mut self) -> Option<usize> {
        if self.circuits.is_empty() {
            return None;
        }
        let n_circ = self.circuits.len();
        for ci in 0..n_circ {
            let (succ, base) = self.circuits[ci].clone();
            let k = succ.len();
            if k < 2 {
                continue;
            }
            let mut next_of = vec![usize::MAX; k];
            for (u, &sv) in succ.iter().enumerate() {
                let lo = self.int_encs[sv].cur_lo(&self.assigns);
                let hi = self.int_encs[sv].cur_hi(&self.assigns);
                if lo == hi {
                    let dst = lo - base;
                    if dst >= 0 && (dst as usize) < k {
                        next_of[u] = dst as usize;
                    }
                }
            }
            let mut visited = vec![0u8; k]; // 0=unseen, 1=on_stack, 2=done
            for start in 0..k {
                if visited[start] != 0 || next_of[start] == usize::MAX {
                    continue;
                }
                let mut path = Vec::new();
                let mut cur = start;
                while cur != usize::MAX && visited[cur] == 0 {
                    visited[cur] = 1;
                    path.push(cur);
                    cur = next_of[cur];
                }
                if cur != usize::MAX && visited[cur] == 1 {
                    let pos = path.iter().position(|&x| x == cur).unwrap_or(0);
                    let cyc = &path[pos..];
                    if cyc.len() < k {
                        // SUBTOUR CONFLICT -> emit exact minimal subtour nogood!
                        let mut expl = Vec::with_capacity(cyc.len() * 2);
                        for &u in cyc {
                            let sv = succ[u];
                            let val = base + next_of[u] as i64;
                            let enc = &self.int_encs[sv];
                            if !enc.eq_var.is_empty() && val >= enc.lo && val <= enc.hi {
                                expl.push(neg_lit(enc.eq_var[(val - enc.lo) as usize]));
                            } else {
                                if let Some(l1) = enc.le_lit(val - 1) {
                                    expl.push(l1);
                                }
                                if let Some(l2) = enc.ge_lit(val + 1) {
                                    expl.push(l2);
                                }
                            }
                        }
                        return self.emit_theory_conflict(expl);
                    }
                }
                for &u in &path {
                    visited[u] = 2;
                }
            }
        }
        None
    }

    /// Reified Linear LCG Propagator (`x_b == 1 => sum a_j x_j <= rhs`):
    /// - If `min_act > rhs` and `x_b` is free: forces `x_b <= 0` with exact explanation!
    /// - If `x_b == 1`: enforces `sum a_j x_j <= rhs` with `[x_b <= 0]` included in every explanation!
    fn propagate_reif_linear(&mut self) -> Option<usize> {
        if self.reif_lin.is_empty() {
            return None;
        }
        let n_r = self.reif_lin.len();
        for ri in 0..n_r {
            let ReifLinear { b_var, terms, rhs } = self.reif_lin[ri].clone();
            let b_lo = self.int_encs[b_var].cur_lo(&self.assigns);
            let b_hi = self.int_encs[b_var].cur_hi(&self.assigns);
            if b_hi == 0 {
                continue; // Reification already deactivated (`b == 0`)!
            }
            let mut min_act = 0i128;
            let mut los = Vec::with_capacity(terms.len());
            let mut his = Vec::with_capacity(terms.len());
            for &(iv, a) in &terms {
                let (l, h) = self.cur_int_bounds(iv);
                if l > h {
                    return None;
                }
                los.push(l);
                his.push(h);
                min_act += if a >= 0 {
                    (a as i128) * (l as i128)
                } else {
                    (a as i128) * (h as i128)
                };
            }
            let slack = (rhs as i128) - min_act;
            if slack < 0 {
                let mut expl = Vec::with_capacity(terms.len() + 1);
                for (t, &(iv, a)) in terms.iter().enumerate() {
                    let enc = &self.int_encs[iv];
                    if a > 0 {
                        if let Some(l) = enc.le_lit(los[t] - 1) {
                            expl.push(l);
                        }
                    } else if a < 0
                        && let Some(l) = enc.ge_lit(his[t] + 1)
                    {
                        expl.push(l);
                    }
                }
                if b_lo >= 1 {
                    // Conflict: `b == 1` AND `min_act > rhs`!
                    if let Some(bl) = self.int_encs[b_var].le_lit(0) {
                        expl.push(bl);
                    }
                    return self.emit_theory_conflict(expl);
                } else if let Some(pl) = self.ensure_le_lit(b_var, 0)
                    && self.lit_val(pl) == UNDEF
                {
                    expl.push(pl);
                    self.emit_theory_prop(pl, expl);
                }
            } else if b_lo >= 1 {
                // Active (`b == 1`): propagate forced variable bounds with `[b <= 0]` in explanation!
                for (t, &(iv, a)) in terms.iter().enumerate() {
                    if a == 0 {
                        continue;
                    }
                    let prop_opt = if a > 0 {
                        let new_hi = los[t].saturating_add((slack / (a as i128)) as i64);
                        if new_hi < his[t] {
                            self.ensure_le_lit(iv, new_hi)
                        } else {
                            None
                        }
                    } else {
                        let new_lo = his[t].saturating_sub((slack / ((-a) as i128)) as i64);
                        if new_lo > los[t] {
                            self.ensure_ge_lit(iv, new_lo)
                        } else {
                            None
                        }
                    };
                    if let Some(pl) = prop_opt
                        && self.lit_val(pl) == UNDEF
                    {
                        let mut expl = vec![pl];
                        if let Some(bl) = self.int_encs[b_var].le_lit(0) {
                            expl.push(bl);
                        }
                        for (k, &(kv, ka)) in terms.iter().enumerate() {
                            if k == t {
                                continue;
                            }
                            let enc = &self.int_encs[kv];
                            if ka > 0 {
                                if let Some(l) = enc.le_lit(los[k] - 1) {
                                    expl.push(l);
                                }
                            } else if ka < 0
                                && let Some(l) = enc.ge_lit(his[k] + 1)
                            {
                                expl.push(l);
                            }
                        }
                        self.emit_theory_prop(pl, expl);
                    }
                }
            }
        }
        None
    }

    /// Time-Table Compulsory-Part + Baptiste–Le Pape–Nuijten Energetic-Reasoning `Cumulative`
    /// LCG Propagator with exact minimal 1-UIP conflict and bound-pushing explanation clauses!
    fn propagate_cumulative(&mut self) -> Option<usize> {
        if self.cumulatives.is_empty() {
            return None;
        }
        let n_cums = self.cumulatives.len();
        for c_idx in 0..n_cums {
            let cap = self.cumulatives[c_idx].cap;
            let k = self.cumulatives[c_idx].starts.len();
            if k < 2 {
                continue;
            }
            let starts = self.cumulatives[c_idx].starts.clone();
            let durs = self.cumulatives[c_idx].durs.clone();
            let dems = self.cumulatives[c_idx].dems.clone();
            let mut est = vec![0i64; k];
            let mut lst = vec![0i64; k];
            for i in 0..k {
                let enc = &self.int_encs[starts[i]];
                est[i] = enc.cur_lo(&self.assigns);
                lst[i] = enc.cur_hi(&self.assigns);
                if est[i] > lst[i] {
                    return None;
                }
            }

            // 1. Time-Table Compulsory Parts `[lst[i], est[i] + durs[i])`!
            let mut events: Vec<(i64, i64)> = Vec::with_capacity(k * 2);
            for i in 0..k {
                let cp_s = lst[i];
                let cp_e = est[i] + durs[i];
                if cp_s < cp_e && dems[i] > 0 {
                    events.push((cp_s, dems[i]));
                    events.push((cp_e, -dems[i]));
                }
            }
            events.sort_unstable_by_key(|&(t, _)| t);
            // Build merged piecewise-constant compulsory load profile `(a, b, load)`!
            let mut profile: Vec<(i64, i64, i64)> = Vec::new();
            let mut cur_load = 0i64;
            let mut ei = 0usize;
            while ei < events.len() {
                let t = events[ei].0;
                while ei < events.len() && events[ei].0 == t {
                    cur_load += events[ei].1;
                    ei += 1;
                }
                if cur_load > cap {
                    // TIME-TABLE OVERLOAD CONFLICT at instant `t`!
                    let mut expl: Vec<u32> = Vec::new();
                    let mut acc = 0i64;
                    for i in 0..k {
                        if lst[i] <= t && t < est[i] + durs[i] && dems[i] > 0 {
                            if let Some(l1) = self.int_encs[starts[i]].le_lit(est[i] - 1) {
                                expl.push(l1);
                            }
                            if let Some(l2) = self.int_encs[starts[i]].ge_lit(lst[i] + 1) {
                                expl.push(l2);
                            }
                            acc += dems[i];
                            if acc > cap {
                                break;
                            }
                        }
                    }
                    return self.emit_theory_conflict(expl);
                }
                if ei < events.len() && cur_load > 0 {
                    profile.push((t, events[ei].0, cur_load));
                }
            }

            // Time-Table Bound Filtering: if task `j` has no compulsory part in `[a, b)` and `load + dems[j] > cap`,
            // then `s_j` cannot overlap `[a, b)` -> push `s_j >= b` or `s_j <= a - durs[j]`!
            for j in 0..k {
                let dj = durs[j];
                let rj = dems[j];
                if dj <= 0 || rj <= 0 {
                    continue;
                }
                for &(a, b, ld) in &profile {
                    if ld + rj <= cap {
                        continue;
                    }
                    // Exclude if `j` itself already contributes to `[a, b)`!
                    if lst[j] <= a && b <= est[j] + dj {
                        continue;
                    }
                    // Check earliest-start conflict: `est[j] < b && est[j] + dj > a` => push `s_j >= b`!
                    if est[j] < b && est[j] + dj > a {
                        let new_est = b;
                        if new_est > lst[j] {
                            let mut expl = Vec::new();
                            if let Some(l1) = self.int_encs[starts[j]].le_lit(est[j] - 1) {
                                expl.push(l1);
                            }
                            if let Some(l2) = self.int_encs[starts[j]].ge_lit(lst[j] + 1) {
                                expl.push(l2);
                            }
                            for i in 0..k {
                                if i != j && lst[i] <= a && b <= est[i] + durs[i] && dems[i] > 0 {
                                    if let Some(l1) = self.int_encs[starts[i]].le_lit(est[i] - 1) {
                                        expl.push(l1);
                                    }
                                    if let Some(l2) = self.int_encs[starts[i]].ge_lit(lst[i] + 1) {
                                        expl.push(l2);
                                    }
                                }
                            }
                            return self.emit_theory_conflict(expl);
                        }
                        if let Some(pl) = self.ensure_ge_lit(starts[j], new_est)
                            && self.lit_val(pl) == UNDEF
                        {
                            let mut expl = vec![pl];
                            if let Some(l1) = self.int_encs[starts[j]].le_lit(est[j] - 1) {
                                expl.push(l1);
                            }
                            for i in 0..k {
                                if i != j && lst[i] <= a && b <= est[i] + durs[i] && dems[i] > 0 {
                                    if let Some(l1) = self.int_encs[starts[i]].le_lit(est[i] - 1) {
                                        expl.push(l1);
                                    }
                                    if let Some(l2) = self.int_encs[starts[i]].ge_lit(lst[i] + 1) {
                                        expl.push(l2);
                                    }
                                }
                            }
                            self.emit_theory_prop(pl, expl);
                        }
                    }
                    // Symmetric latest-start conflict: `lst[j] < b && lst[j] + dj > a` => push `s_j <= a - dj`!
                    if lst[j] < b && lst[j] + dj > a {
                        let new_lst = a - dj;
                        if new_lst < est[j] {
                            let mut expl = Vec::new();
                            if let Some(l1) = self.int_encs[starts[j]].le_lit(est[j] - 1) {
                                expl.push(l1);
                            }
                            if let Some(l2) = self.int_encs[starts[j]].ge_lit(lst[j] + 1) {
                                expl.push(l2);
                            }
                            for i in 0..k {
                                if i != j && lst[i] <= a && b <= est[i] + durs[i] && dems[i] > 0 {
                                    if let Some(l1) = self.int_encs[starts[i]].le_lit(est[i] - 1) {
                                        expl.push(l1);
                                    }
                                    if let Some(l2) = self.int_encs[starts[i]].ge_lit(lst[i] + 1) {
                                        expl.push(l2);
                                    }
                                }
                            }
                            return self.emit_theory_conflict(expl);
                        }
                        if let Some(pl) = self.ensure_le_lit(starts[j], new_lst)
                            && self.lit_val(pl) == UNDEF
                        {
                            let mut expl = vec![pl];
                            if let Some(l2) = self.int_encs[starts[j]].ge_lit(lst[j] + 1) {
                                expl.push(l2);
                            }
                            for i in 0..k {
                                if i != j && lst[i] <= a && b <= est[i] + durs[i] && dems[i] > 0 {
                                    if let Some(l1) = self.int_encs[starts[i]].le_lit(est[i] - 1) {
                                        expl.push(l1);
                                    }
                                    if let Some(l2) = self.int_encs[starts[i]].ge_lit(lst[i] + 1) {
                                        expl.push(l2);
                                    }
                                }
                            }
                            self.emit_theory_prop(pl, expl);
                        }
                    }
                }
            }

            // 1b. Vilím (2008) Disjunctive Unary Pairwise Precedence & Not-First / Not-Last Filtering:
            //     Whenever `dems[i] + dems[j] > cap`, tasks `i` and `j` CANNOT overlap!
            //     - If `est[i] + durs[i] > lst[j]`, then `i` CANNOT precede `j` => `j` MUST precede `i`:
            //       push `s_i >= est[j] + durs[j]` AND `s_j <= lst[i] - durs[j]` with exact 3-literal LCG clauses!
            if k <= 48 {
                for i in 0..k {
                    for j in (i + 1)..k {
                        if dems[i] + dems[j] <= cap || durs[i] <= 0 || durs[j] <= 0 {
                            continue;
                        }
                        let i_before_j_ok = est[i] + durs[i] <= lst[j];
                        let j_before_i_ok = est[j] + durs[j] <= lst[i];
                        if !i_before_j_ok && !j_before_i_ok {
                            // DISJUNCTIVE OVERLOAD CONFLICT!
                            let mut expl = Vec::with_capacity(4);
                            if let Some(l) = self.int_encs[starts[i]].le_lit(est[i] - 1) {
                                expl.push(l);
                            }
                            if let Some(l) = self.int_encs[starts[i]].ge_lit(lst[i] + 1) {
                                expl.push(l);
                            }
                            if let Some(l) = self.int_encs[starts[j]].le_lit(est[j] - 1) {
                                expl.push(l);
                            }
                            if let Some(l) = self.int_encs[starts[j]].ge_lit(lst[j] + 1) {
                                expl.push(l);
                            }
                            return self.emit_theory_conflict(expl);
                        }
                        if !i_before_j_ok && est[j] + durs[j] > est[i] {
                            // `j` MUST precede `i` => push `s_i >= est[j] + durs[j]`!
                            let target = est[j] + durs[j];
                            if let Some(pl) = self.ensure_ge_lit(starts[i], target)
                                && self.lit_val(pl) == UNDEF
                            {
                                let mut expl = vec![pl];
                                if let Some(l) = self.int_encs[starts[i]].le_lit(est[i] - 1) {
                                    expl.push(l);
                                }
                                if let Some(l) = self.int_encs[starts[j]].ge_lit(lst[j] + 1) {
                                    expl.push(l);
                                }
                                if let Some(l) = self.int_encs[starts[j]].le_lit(est[j] - 1) {
                                    expl.push(l);
                                }
                                self.emit_theory_prop(pl, expl);
                            }
                        } else if !j_before_i_ok && est[i] + durs[i] > est[j] {
                            // `i` MUST precede `j` => push `s_j >= est[i] + durs[i]`!
                            let target = est[i] + durs[i];
                            if let Some(pl) = self.ensure_ge_lit(starts[j], target)
                                && self.lit_val(pl) == UNDEF
                            {
                                let mut expl = vec![pl];
                                if let Some(l) = self.int_encs[starts[j]].le_lit(est[j] - 1) {
                                    expl.push(l);
                                }
                                if let Some(l) = self.int_encs[starts[i]].ge_lit(lst[i] + 1) {
                                    expl.push(l);
                                }
                                if let Some(l) = self.int_encs[starts[i]].le_lit(est[i] - 1) {
                                    expl.push(l);
                                }
                                self.emit_theory_prop(pl, expl);
                            }
                        }
                    }
                }
            }

            // 2. Exact Baptiste–Le Pape–Nuijten Energetic Reasoning Overload Check on `[est_a, lst_b + dur_b)`!
            if k <= 32 {
                let mut t_starts: Vec<i64> = est.clone();
                t_starts.sort_unstable();
                t_starts.dedup();
                let mut t_ends: Vec<i64> = (0..k).map(|i| lst[i] + durs[i]).collect();
                t_ends.sort_unstable();
                t_ends.dedup();
                for &t1 in &t_starts {
                    for &t2 in &t_ends {
                        if t2 <= t1 {
                            continue;
                        }
                        let cap_e = (cap as i128) * ((t2 - t1) as i128);
                        let mut req_e = 0i128;
                        for i in 0..k {
                            let ov_l = (est[i] + durs[i]).min(t2) - est[i].max(t1);
                            let ov_r = (lst[i] + durs[i]).min(t2) - lst[i].max(t1);
                            let min_ov = ov_l.min(ov_r).max(0);
                            if min_ov > 0 {
                                req_e += (dems[i] as i128) * (min_ov as i128);
                            }
                        }
                        if req_e > cap_e {
                            let mut expl = Vec::new();
                            for i in 0..k {
                                let ov_l = (est[i] + durs[i]).min(t2) - est[i].max(t1);
                                let ov_r = (lst[i] + durs[i]).min(t2) - lst[i].max(t1);
                                if ov_l.min(ov_r) > 0 {
                                    if let Some(l1) = self.int_encs[starts[i]].le_lit(est[i] - 1) {
                                        expl.push(l1);
                                    }
                                    if let Some(l2) = self.int_encs[starts[i]].ge_lit(lst[i] + 1) {
                                        expl.push(l2);
                                    }
                                }
                            }
                            return self.emit_theory_conflict(expl);
                        }
                    }
                }
            }
        }
        None
    }

    fn emit_theory_conflict(&mut self, mut expl: Vec<u32>) -> Option<usize> {
        expl.sort_unstable();
        expl.dedup();
        if expl.is_empty() {
            self.unsat_at_root = true;
            return Some(usize::MAX);
        }
        let max_lvl = expl
            .iter()
            .map(|&lt| self.level[lit_var(lt)])
            .max()
            .unwrap_or(0);
        if max_lvl == 0 {
            self.unsat_at_root = true;
            return Some(usize::MAX);
        }
        if max_lvl < self.decision_level() {
            self.cancel_until(max_lvl);
        }
        if expl.len() == 1 {
            self.cancel_until(0);
            let l0 = expl[0];
            if self.lit_val(l0) == FALSE {
                self.unsat_at_root = true;
                return Some(usize::MAX);
            }
            self.enqueue(l0, usize::MAX);
            return None;
        }
        expl.sort_by(|&a, &b| self.level[lit_var(b)].cmp(&self.level[lit_var(a)]));
        let cid = self.clauses.len();
        let (l0, l1) = (expl[0], expl[1]);
        self.clauses.push(Clause {
            lits: expl,
            learned: true,
            lbd: 3,
        });
        self.watches[not_lit(l0) as usize].push((cid, l1));
        self.watches[not_lit(l1) as usize].push((cid, l0));
        Some(cid)
    }

    fn emit_theory_prop(&mut self, pl: u32, mut expl: Vec<u32>) {
        expl.sort_unstable();
        expl.dedup();
        if let Some(pos0) = expl.iter().position(|&x| x == pl) {
            expl.swap(0, pos0);
        }
        if expl.len() == 1 {
            self.enqueue(pl, usize::MAX);
            return;
        }
        let mut best_idx = 1usize;
        for idx in 2..expl.len() {
            if self.level[lit_var(expl[idx])] > self.level[lit_var(expl[best_idx])] {
                best_idx = idx;
            }
        }
        expl.swap(1, best_idx);
        let cid = self.clauses.len();
        let (l0, l1) = (expl[0], expl[1]);
        self.clauses.push(Clause {
            lits: expl,
            learned: true,
            lbd: 3,
        });
        self.watches[not_lit(l0) as usize].push((cid, l1));
        self.watches[not_lit(l1) as usize].push((cid, l0));
        self.enqueue(pl, cid);
    }

    /// Difference-Logic Theory Solver (`x_u - x_v <= c`, Huub MiniZinc-2026 architecture):
    /// Propagates transitive upper-bound chains via Bellman–Ford relaxation over active integer bounds,
    /// detecting negative cycles at level 0 and emitting exact 2-literal chain explanations directly
    /// into 1-UIP conflict learning (eliminating all intermediate variables along the chain!).
    fn propagate_diff_logic(&mut self) -> Option<usize> {
        let n = self.int_encs.len();
        if self.diff_edges.is_empty() || n == 0 {
            return None;
        }
        let mut cur_lo = Vec::with_capacity(n);
        let mut cur_hi = Vec::with_capacity(n);
        for enc in &self.int_encs {
            let l = enc.cur_lo(&self.assigns);
            let h = enc.cur_hi(&self.assigns);
            if l > h {
                return None;
            }
            cur_lo.push(l);
            cur_hi.push(h);
        }
        let mut dist = cur_hi.clone();
        // `origin[u] = (root_source_v, path_sum_c)` such that `x_u <= x_{root_source_v} + path_sum_c`!
        let mut origin: Vec<(usize, i64)> = (0..n).map(|j| (j, 0)).collect();
        let mut updated = true;
        let mut rounds = 0usize;
        while updated && rounds <= n {
            updated = false;
            rounds += 1;
            for &(u, v, c) in &self.diff_edges {
                let cand = dist[v].saturating_add(c);
                if cand < dist[u] {
                    dist[u] = cand;
                    let (src, path_c) = origin[v];
                    origin[u] = (src, path_c.saturating_add(c));
                    updated = true;
                    if src == u && origin[u].1 < 0 {
                        // Negative cycle in static difference graph -> UNSAT at root!
                        self.unsat_at_root = true;
                        return Some(usize::MAX);
                    }
                }
            }
        }
        if updated {
            // Still decreasing after `n` rounds => negative cycle exists -> UNSAT at root!
            self.unsat_at_root = true;
            return Some(usize::MAX);
        }

        for u in 0..n {
            if dist[u] < cur_lo[u] {
                let (src, _) = origin[u];
                // Exact 2-literal transitive chain conflict: `[x_u <= cur_lo[u] - 1] OR [x_src >= cur_hi[src] + 1]`!
                let mut expl = Vec::with_capacity(2);
                if let Some(l1) = self.int_encs[u].le_lit(cur_lo[u] - 1) {
                    expl.push(l1);
                }
                if src != u
                    && let Some(l2) = self.int_encs[src].ge_lit(cur_hi[src] + 1)
                {
                    expl.push(l2);
                }
                expl.sort_unstable();
                expl.dedup();
                if expl.is_empty() {
                    self.unsat_at_root = true;
                    return Some(usize::MAX);
                }
                let max_lvl = expl
                    .iter()
                    .map(|&l| self.level[lit_var(l)])
                    .max()
                    .unwrap_or(0);
                if max_lvl == 0 {
                    self.unsat_at_root = true;
                    return Some(usize::MAX);
                }
                if max_lvl < self.decision_level() {
                    self.cancel_until(max_lvl);
                }
                if expl.len() == 1 {
                    self.cancel_until(0);
                    let l0 = expl[0];
                    if self.lit_val(l0) == FALSE {
                        self.unsat_at_root = true;
                        return Some(usize::MAX);
                    }
                    self.enqueue(l0, usize::MAX);
                    return None;
                }
                expl.sort_by(|&a, &b| self.level[lit_var(b)].cmp(&self.level[lit_var(a)]));
                let cid = self.clauses.len();
                let (l0, l1) = (expl[0], expl[1]);
                self.clauses.push(Clause {
                    lits: expl,
                    learned: true,
                    lbd: 2,
                });
                self.watches[not_lit(l0) as usize].push((cid, l1));
                self.watches[not_lit(l1) as usize].push((cid, l0));
                return Some(cid);
            }
            if dist[u] < cur_hi[u] {
                let (src, _) = origin[u];
                if let Some(pl) = self.ensure_le_lit(u, dist[u])
                    && self.lit_val(pl) == UNDEF
                {
                    if let Some(reason_lit) = self.int_encs[src].ge_lit(cur_hi[src] + 1) {
                        let cid = self.clauses.len();
                        self.clauses.push(Clause {
                            lits: vec![pl, reason_lit],
                            learned: true,
                            lbd: 2,
                        });
                        self.watches[not_lit(pl) as usize].push((cid, reason_lit));
                        self.watches[not_lit(reason_lit) as usize].push((cid, pl));
                        self.enqueue(pl, cid);
                    } else {
                        self.enqueue(pl, usize::MAX);
                    }
                }
            }
        }
        None
    }

    /// Embedded CP-SAT Dual Simplex LP Propagator with Exact Farkas & Dual-Optimality 1-UIP Explanations
    /// and Reduced-Cost Bound Propagation!
    /// Returns `Some(conflict_clause_id)` on LP infeasibility or objective-cutoff contradiction.
    fn propagate_lp_relaxation(&mut self) -> Option<usize> {
        let lp = self.lp_relax.as_ref()?;
        let n = lp.num_vars;
        let m = lp.num_cons;
        if n != self.int_encs.len() {
            return None;
        }
        let mut cur_lo = vec![0i64; n];
        let mut cur_hi = vec![0i64; n];
        let mut lx = vec![0.0f64; n];
        let mut ux = vec![0.0f64; n];
        for j in 0..n {
            let enc = &self.int_encs[j];
            let lo = enc.cur_lo(&self.assigns);
            let hi = enc.cur_hi(&self.assigns);
            if lo > hi {
                return None;
            }
            cur_lo[j] = lo;
            cur_hi[j] = hi;
            lx[j] = lo as f64;
            ux[j] = hi as f64;
        }
        let sr = if lp.num_cons <= 128 {
            solve_dual_simplex(
                lp,
                Some(&lx),
                Some(&ux),
                self.lp_basis.as_ref(),
                400,
                false,
                None,
            )?
        } else {
            super::sparse_simplex::solve_sparse_dual_simplex(
                lp,
                Some(&lx),
                Some(&ux),
                self.lp_basis.as_ref(),
                600,
                false,
                None,
            )?
        };
        if sr.basis.is_some() {
            self.lp_basis = sr.basis;
        }

        // Helper: install a verified falsified explanation clause while preserving exact 1-UIP invariants!
        let install_conflict = |this: &mut Self, mut expl: Vec<u32>| -> Option<usize> {
            expl.sort_unstable();
            expl.dedup();
            if expl.is_empty() {
                this.unsat_at_root = true;
                return Some(usize::MAX);
            }
            let max_lvl = expl
                .iter()
                .map(|&l| this.level[lit_var(l)])
                .max()
                .unwrap_or(0);
            if max_lvl == 0 {
                this.unsat_at_root = true;
                return Some(usize::MAX);
            }
            if max_lvl < this.decision_level() {
                this.cancel_until(max_lvl);
            }
            if expl.len() == 1 {
                this.cancel_until(0);
                let l0 = expl[0];
                if this.lit_val(l0) == FALSE {
                    this.unsat_at_root = true;
                    return Some(usize::MAX);
                }
                this.enqueue(l0, usize::MAX);
                return None;
            }
            expl.sort_by(|&a, &b| this.level[lit_var(b)].cmp(&this.level[lit_var(a)]));
            let cid = this.clauses.len();
            let (l0, l1) = (expl[0], expl[1]);
            this.clauses.push(Clause {
                lits: expl,
                learned: true,
                lbd: 3,
            });
            this.watches[not_lit(l0) as usize].push((cid, l1));
            this.watches[not_lit(l1) as usize].push((cid, l0));
            Some(cid)
        };

        // Case 1: LP Infeasible -> verify exact Farkas ray & emit minimized 1-UIP explanation clause!
        if sr.sol.status == LpStatus::Infeasible {
            if let Some(fy) = sr.farkas_y {
                let mut r = vec![0.0f64; n];
                for &sign in &[1.0f64, -1.0f64] {
                    let mut rhs_min = 0.0f64;
                    let mut ok = true;
                    r.fill(0.0);
                    for (i, &fyi) in fy.iter().enumerate().take(m) {
                        let sy = sign * fyi;
                        if sy.abs() <= 1e-13 {
                            continue;
                        }
                        let bnd = if sy > 0.0 { lp.lc[i] } else { lp.uc[i] };
                        if !bnd.is_finite() {
                            ok = false;
                            break;
                        }
                        rhs_min += sy * bnd;
                        for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                            r[lp.col_idx[k]] += sy * lp.row_val[k];
                        }
                    }
                    if !ok || !rhs_min.is_finite() {
                        continue;
                    }
                    let mut max_loc = 0.0f64;
                    for j in 0..n {
                        max_loc += if r[j] > 0.0 {
                            r[j] * ux[j]
                        } else {
                            r[j] * lx[j]
                        };
                    }
                    let tol = 1e-5 * (1.0 + rhs_min.abs());
                    if max_loc >= rhs_min - tol {
                        continue;
                    }
                    // Minimize active bound literals greedily against global domain `[enc.lo, enc.hi]`!
                    let mut terms: Vec<(f64, usize, bool)> = Vec::new();
                    for j in 0..n {
                        let rj = r[j];
                        let enc = &self.int_encs[j];
                        if rj > 1e-12 && cur_hi[j] < enc.hi {
                            terms.push((rj * ((enc.hi - cur_hi[j]) as f64), j, false));
                        } else if rj < -1e-12 && cur_lo[j] > enc.lo {
                            terms.push(((-rj) * ((cur_lo[j] - enc.lo) as f64), j, true));
                        }
                    }
                    terms.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                    let mut cur_max = max_loc;
                    let mut expl = Vec::with_capacity(terms.len());
                    for &(gain, j, is_lo) in &terms {
                        if cur_max + gain < rhs_min - tol {
                            cur_max += gain;
                        } else if is_lo {
                            if let Some(l) = self.int_encs[j].le_lit(cur_lo[j] - 1) {
                                expl.push(l);
                            }
                        } else if let Some(l) = self.int_encs[j].ge_lit(cur_hi[j] + 1) {
                            expl.push(l);
                        }
                    }
                    return install_conflict(self, expl);
                }
            }
            return None;
        }

        // Case 2: LP Optimal with active objective upper bound `lp_obj_limit` -> Dual-Optimality Cutoff
        // & Reduced-Cost Bound Propagation!
        if sr.sol.status == LpStatus::Optimal
            && let Some(lim) = self.lp_obj_limit
        {
            let lb_val = sr.sol.safe_dual_bound;
            let lim_f = lim as f64;
            if !lb_val.is_finite() {
                return None;
            }
            // Compute exact reduced costs `rc[j] = c[j] - (A^T y)[j]` from verified dual `sr.sol.y`!
            let mut rc = lp.c.clone();
            for (i, &yi) in sr.sol.y.iter().enumerate().take(m) {
                if yi != 0.0 {
                    for k in lp.row_ptr[i]..lp.row_ptr[i + 1] {
                        rc[lp.col_idx[k]] -= yi * lp.row_val[k];
                    }
                }
            }
            if lb_val > lim_f + 1e-5 {
                // Exact Dual-Optimality Conflict Clause!
                let mut cur_lb = lb_val;
                let mut terms: Vec<(f64, usize, bool)> = Vec::new();
                for j in 0..n {
                    let rcj = rc[j];
                    let enc = &self.int_encs[j];
                    if rcj > 1e-10 && cur_lo[j] > enc.lo {
                        terms.push((rcj * ((cur_lo[j] - enc.lo) as f64), j, true));
                    } else if rcj < -1e-10 && cur_hi[j] < enc.hi {
                        terms.push(((-rcj) * ((enc.hi - cur_hi[j]) as f64), j, false));
                    }
                }
                terms.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
                let mut expl = Vec::with_capacity(terms.len());
                for &(loss, j, is_lo) in &terms {
                    if cur_lb - loss > lim_f + 1e-5 {
                        cur_lb -= loss; // drop redundant bound literal!
                    } else if is_lo {
                        if let Some(l) = self.int_encs[j].le_lit(cur_lo[j] - 1) {
                            expl.push(l);
                        }
                    } else if let Some(l) = self.int_encs[j].ge_lit(cur_hi[j] + 1) {
                        expl.push(l);
                    }
                }
                return install_conflict(self, expl);
            }

            // Reduced-Cost Bound Propagation (`gap = lim - lb_val >= 0`):
            let gap = (lim_f - lb_val).max(0.0);
            for j in 0..n {
                let rcj = rc[j];
                let prop_lit = if rcj > 1e-6 {
                    let max_inc = ((gap + 1e-6) / rcj).floor() as i64;
                    let new_hi = cur_lo[j].saturating_add(max_inc);
                    if new_hi < cur_hi[j] {
                        self.int_encs[j].le_lit(new_hi)
                    } else {
                        None
                    }
                } else if rcj < -1e-6 {
                    let max_dec = ((gap + 1e-6) / (-rcj)).floor() as i64;
                    let new_lo = cur_hi[j].saturating_sub(max_dec);
                    if new_lo > cur_lo[j] {
                        self.int_encs[j].ge_lit(new_lo)
                    } else {
                        None
                    }
                } else {
                    None
                };
                if let Some(pl) = prop_lit
                    && self.lit_val(pl) == UNDEF
                {
                    // Build exact explanation clause for reduced-cost fixing of variable `j`!
                    let mut expl = vec![pl];
                    for k in 0..n {
                        let rck = rc[k];
                        let enc = &self.int_encs[k];
                        if rck > 1e-10 && cur_lo[k] > enc.lo {
                            if let Some(l) = enc.le_lit(cur_lo[k] - 1) {
                                expl.push(l);
                            }
                        } else if rck < -1e-10
                            && cur_hi[k] < enc.hi
                            && let Some(l) = enc.ge_lit(cur_hi[k] + 1)
                        {
                            expl.push(l);
                        }
                    }
                    if expl.len() == 1 {
                        self.enqueue(pl, usize::MAX);
                    } else {
                        let mut best_k = 1usize;
                        for k in 2..expl.len() {
                            if self.level[lit_var(expl[k])] > self.level[lit_var(expl[best_k])] {
                                best_k = k;
                            }
                        }
                        expl.swap(1, best_k);
                        let cid = self.clauses.len();
                        let (l0, l1) = (expl[0], expl[1]);
                        self.clauses.push(Clause {
                            lits: expl,
                            learned: true,
                            lbd: 3,
                        });
                        self.watches[not_lit(l0) as usize].push((cid, l1));
                        self.watches[not_lit(l1) as usize].push((cid, l0));
                        self.enqueue(pl, cid);
                    }
                }
            }
        }
        None
    }

    /// 2-Watched-Literal BCP + Lazy Linear Propagation + Embedded CP-SAT Dual Simplex LP!
    /// Returns `Some(conflict_clause_id)` on conflict.
    fn propagate(&mut self) -> Option<usize> {
        loop {
            while self.qhead < self.trail.len() {
                let p = self.trail[self.qhead];
                self.qhead += 1;
                self.propagations += 1;

                let mut ws = std::mem::take(&mut self.watches[p as usize]);
                let mut keep = 0usize;
                let mut conflict = None;

                let mut i = 0;
                while i < ws.len() {
                    let (cid, blocker) = ws[i];
                    if self.lit_val(blocker) == TRUE {
                        ws[keep] = (cid, blocker);
                        keep += 1;
                        i += 1;
                        continue;
                    }
                    let false_lit = not_lit(p);
                    let cl = &mut self.clauses[cid];
                    if cl.lits[0] == false_lit {
                        cl.lits.swap(0, 1);
                    }
                    let first = cl.lits[0];
                    if first != blocker && lit_val_slice(&self.assigns, first) == TRUE {
                        ws[keep] = (cid, first);
                        keep += 1;
                        i += 1;
                        continue;
                    }
                    let mut found_new = false;
                    for k in 2..cl.lits.len() {
                        if lit_val_slice(&self.assigns, cl.lits[k]) != FALSE {
                            cl.lits.swap(1, k);
                            let new_w = not_lit(cl.lits[1]);
                            self.watches[new_w as usize].push((cid, first));
                            found_new = true;
                            break;
                        }
                    }
                    if found_new {
                        i += 1;
                        continue;
                    }
                    // Clause is unit or conflicting on `first`!
                    ws[keep] = (cid, first);
                    keep += 1;
                    if self.lit_val(first) == FALSE {
                        conflict = Some(cid);
                        i += 1;
                        while i < ws.len() {
                            ws[keep] = ws[i];
                            keep += 1;
                            i += 1;
                        }
                        break;
                    } else {
                        self.enqueue(first, cid);
                        i += 1;
                    }
                }
                ws.truncate(keep);
                self.watches[p as usize] = ws;
                if conflict.is_some() {
                    self.qhead = self.trail.len();
                    return conflict;
                }
                // Trigger lazy linear bound propagation for any integer variable touched by `p`!
                if !self.lazy_lin.is_empty()
                    && let Some(iv) = self.sat_to_int[lit_var(p)]
                    && !self.int_to_lin[iv].is_empty()
                    && let Some(cid) = self.propagate_lazy_linear(iv)
                {
                    self.qhead = self.trail.len();
                    return Some(cid);
                }
            }
            // At Boolean+Linear fixpoint: run Hall-Interval AllDifferent Bound-Consistency LCG!
            if !self.all_diffs.is_empty() && self.decision_level() <= 6 {
                let prev_trail = self.trail.len();
                if let Some(cid) = self.propagate_all_different() {
                    self.qhead = self.trail.len();
                    return Some(cid);
                }
                if self.trail.len() > prev_trail {
                    continue;
                }
            }
            // At Boolean+Linear fixpoint: run Reified Linear + Circuit Subtour + Cumulative LCG!
            if !self.reif_lin.is_empty() {
                let prev_trail = self.trail.len();
                if let Some(cid) = self.propagate_reif_linear() {
                    self.qhead = self.trail.len();
                    return Some(cid);
                }
                if self.trail.len() > prev_trail {
                    continue;
                }
            }
            if !self.circuits.is_empty() {
                let prev_trail = self.trail.len();
                if let Some(cid) = self.propagate_circuit() {
                    self.qhead = self.trail.len();
                    return Some(cid);
                }
                if self.trail.len() > prev_trail {
                    continue;
                }
            }
            if !self.cumulatives.is_empty() {
                let prev_trail = self.trail.len();
                if let Some(cid) = self.propagate_cumulative() {
                    self.qhead = self.trail.len();
                    return Some(cid);
                }
                if self.trail.len() > prev_trail {
                    continue;
                }
            }
            // At Boolean+Linear fixpoint: run Difference-Logic Theory Solver (Huub-style transitive chains)!
            if !self.diff_edges.is_empty() {
                let prev_trail = self.trail.len();
                if let Some(cid) = self.propagate_diff_logic() {
                    self.qhead = self.trail.len();
                    return Some(cid);
                }
                if self.trail.len() > prev_trail {
                    continue;
                }
            }
            // At Boolean+Linear fixpoint: run Embedded Dual Simplex LP Relaxation (levels <= 6)!
            if self.lp_relax.is_some() && self.decision_level() <= 6 {
                let prev_trail = self.trail.len();
                if let Some(cid) = self.propagate_lp_relaxation() {
                    self.qhead = self.trail.len();
                    return Some(cid);
                }
                if self.trail.len() > prev_trail {
                    continue; // cascade newly reduced-cost-propagated bounds!
                }
            }
            break;
        }
        None
    }

    fn bump_var(&mut self, v: usize) {
        self.activity[v] += self.var_inc;
        if self.activity[v] > 1e100 {
            for a in &mut self.activity {
                *a *= 1e-100;
            }
            self.var_inc *= 1e-100;
        }
        self.heap.increase(v, &self.activity);
    }

    /// 1-UIP Conflict Analysis: returns `(learned_clause, backjump_level, lbd)`.
    fn analyze(&mut self, mut confl: usize) -> (Vec<u32>, u32, u32) {
        let cur_lvl = self.decision_level();
        let mut learnt = vec![0u32]; // slot 0 reserved for asserting 1-UIP literal!
        let mut path_c = 0usize;
        let mut p = u32::MAX;
        let mut idx = self.trail.len();
        let mut to_clear: Vec<usize> = Vec::with_capacity(32);

        loop {
            let lits = self.clauses[confl].lits.clone();
            let start = if p == u32::MAX { 0 } else { 1 };
            for &q in &lits[start..] {
                let v = lit_var(q);
                let lvl = self.level[v];
                if !self.seen[v] && lvl > 0 {
                    self.bump_var(v);
                    self.seen[v] = true;
                    to_clear.push(v);
                    if lvl >= cur_lvl {
                        path_c += 1;
                    } else {
                        learnt.push(q);
                    }
                }
            }
            // Walk trail backward to next seen literal at `cur_lvl`.
            loop {
                idx -= 1;
                let tr = self.trail[idx];
                if self.seen[lit_var(tr)] {
                    p = tr;
                    break;
                }
            }
            let pv = lit_var(p);
            confl = self.reason[pv];
            self.seen[pv] = false;
            path_c -= 1;
            if path_c == 0 {
                break;
            }
        }
        learnt[0] = not_lit(p);
        for v in to_clear {
            self.seen[v] = false;
        }

        // Compute backjump level (max decision level among learnt[1..]) and move it to learnt[1]!
        let bt_lvl = if learnt.len() == 1 {
            0
        } else {
            let mut max_i = 1usize;
            let mut max_l = self.level[lit_var(learnt[1])];
            for (i, &lit) in learnt.iter().enumerate().skip(2) {
                let l = self.level[lit_var(lit)];
                if l > max_l {
                    max_l = l;
                    max_i = i;
                }
            }
            learnt.swap(1, max_i);
            max_l
        };

        // Compute Literal Block Distance (distinct decision levels in `learnt`).
        let mut lvls: Vec<u32> = learnt.iter().map(|&l| self.level[lit_var(l)]).collect();
        lvls.sort_unstable();
        lvls.dedup();
        let lbd = lvls.len() as u32;
        (learnt, bt_lvl, lbd)
    }

    fn cancel_until(&mut self, target_lvl: u32) {
        if self.decision_level() <= target_lvl {
            return;
        }
        let lim = self.trail_lim[target_lvl as usize];
        for i in (lim..self.trail.len()).rev() {
            let v = lit_var(self.trail[i]);
            self.assigns[v] = UNDEF;
            self.reason[v] = usize::MAX;
            self.heap.insert(v, &self.activity);
        }
        self.trail.truncate(lim);
        self.trail_lim.truncate(target_lvl as usize);
        self.qhead = self.trail.len();
    }

    fn pick_branch_lit(&mut self) -> Option<u32> {
        while let Some(v) = self.heap.pop(&self.activity) {
            if self.assigns[v] == UNDEF {
                return Some(if self.saved_phase[v] == TRUE {
                    pos_lit(v)
                } else {
                    neg_lit(v)
                });
            }
        }
        // Lazy On-Demand Order-Literal Bisection for huge-domain integer variables (`span > 512`)!
        // Allocates `[x <= mid]` strictly inside `[cur_lo, cur_hi)` -> O(log span) SAT vars total!
        let mut best_iv: Option<(usize, i64, i64)> = None;
        for iv in 0..self.int_encs.len() {
            let enc = &self.int_encs[iv];
            if !enc.is_lazy() {
                continue;
            }
            let lo = enc.cur_lo(&self.assigns);
            let hi = enc.cur_hi(&self.assigns);
            if lo < hi && best_iv.is_none_or(|(_, bl, bh)| (hi - lo) < (bh - bl)) {
                best_iv = Some((iv, lo, hi));
            }
        }
        if let Some((iv, lo, hi)) = best_iv {
            let mid = lo + (hi - lo) / 2;
            return self.ensure_le_lit(iv, mid);
        }
        None
    }

    /// Solve current CNF + Lazy Linear constraints under `deadline`.
    /// Optionally exchanges learned binary clauses `(l0, l1)` live with peer portfolio workers via `BoundBus`!
    fn solve(&mut self, deadline: Option<Instant>) -> Option<bool> {
        self.solve_with_bus(deadline, None)
    }

    fn solve_with_bus(
        &mut self,
        deadline: Option<Instant>,
        shared_bus: Option<&super::bound_bus::BoundBus>,
    ) -> Option<bool> {
        if self.unsat_at_root {
            return Some(false);
        }
        let mut restart_idx = 0u64;
        let mut next_restart = 100 * luby(restart_idx);
        let mut confl_since_restart = 0u64;
        let mut clause_cursor = 0usize;

        loop {
            if shared_bus.is_some_and(|b| b.is_stopped()) {
                return None;
            }
            if let Some(confl) = self.propagate() {
                self.conflicts += 1;
                confl_since_restart += 1;
                if self.decision_level() == 0 || confl == usize::MAX {
                    self.unsat_at_root = true;
                    return Some(false);
                }
                let (learnt, bt_lvl, lbd) = self.analyze(confl);
                // Live `BoundBus` 3.0 Cross-Worker Learned Clause Export (static-var binary conflicts only,
                // guaranteeing identical variable semantics across all lazy-domain portfolio workers)!
                if let Some(bus) = shared_bus
                    && learnt.len() == 2
                    && lbd <= 2
                    && lit_var(learnt[0]) < self.static_vars
                    && lit_var(learnt[1]) < self.static_vars
                {
                    let to_dimacs = |lt: u32| -> i32 {
                        let v = (lit_var(lt) + 1) as i32;
                        if (lt & 1) == 0 { v } else { -v }
                    };
                    bus.publish_binary_clause(to_dimacs(learnt[0]), to_dimacs(learnt[1]));
                }
                if let Some(ref mut log) = self.drat_log {
                    let dimacs: Vec<i32> = learnt
                        .iter()
                        .map(|&lt| {
                            let v = (lit_var(lt) + 1) as i32;
                            if (lt & 1) == 0 { v } else { -v }
                        })
                        .collect();
                    log.push(dimacs);
                }
                self.cancel_until(bt_lvl);
                if learnt.len() == 1 {
                    self.enqueue(learnt[0], usize::MAX);
                } else {
                    let asserting = learnt[0];
                    if let Some(cid) = self.add_clause(learnt, true, lbd) {
                        self.enqueue(asserting, cid);
                    }
                }
                self.var_inc *= 1.05;
                if self.var_inc > 1e100 {
                    for a in &mut self.activity {
                        *a *= 1e-100;
                    }
                    self.var_inc *= 1e-100;
                }
                if confl_since_restart >= next_restart {
                    self.cancel_until(0);
                    // Live `BoundBus` 3.0 Cross-Worker Learned Binary Clause Import at level 0!
                    if let Some(bus) = shared_bus {
                        let (new_cls, next_cur) = bus.read_binary_clauses(clause_cursor);
                        clause_cursor = next_cur;
                        for (d0, d1) in new_cls {
                            let v0 = (d0.unsigned_abs() as usize).saturating_sub(1);
                            let v1 = (d1.unsigned_abs() as usize).saturating_sub(1);
                            if v0 < self.static_vars && v1 < self.static_vars {
                                let l0 = if d0 > 0 { pos_lit(v0) } else { neg_lit(v0) };
                                let l1 = if d1 > 0 { pos_lit(v1) } else { neg_lit(v1) };
                                self.add_clause(vec![l0, l1], true, 2);
                            }
                        }
                    }
                    restart_idx += 1;
                    next_restart = 100 * luby(restart_idx);
                    confl_since_restart = 0;
                }
                if self.conflicts.is_multiple_of(256)
                    && deadline.is_some_and(|d| Instant::now() >= d)
                {
                    return None;
                }
            } else {
                if deadline.is_some_and(|d| Instant::now() >= d) {
                    return None;
                }
                let Some(lit) = self.pick_branch_lit() else {
                    return Some(true); // ALL VARIABLES ASSIGNED & SATISFIED!
                };
                self.trail_lim.push(self.trail.len());
                self.enqueue(lit, usize::MAX);
            }
        }
    }

    /// Decode current satisfying assignment back to original integer vector `x[0..n_orig]`.
    fn decode_ints(&self) -> Vec<f64> {
        self.decode_i64().into_iter().map(|v| v as f64).collect()
    }
    fn decode_i64(&self) -> Vec<i64> {
        self.int_encs
            .iter()
            .map(|enc| {
                if enc.eq_var.is_empty() {
                    return enc.cur_lo(&self.assigns);
                }
                for (k, &v) in enc.eq_var.iter().enumerate() {
                    if self.assigns[v] == TRUE {
                        return enc.lo + k as i64;
                    }
                }
                enc.lo
            })
            .collect()
    }
}

/// Extracted linear expression `c0 + sum a_j x_j` with exact `i64` integer coefficients.
struct IntAff {
    c0: i64,
    terms: Vec<(usize, i64)>,
}

impl IntAff {
    fn constant(c0: i64) -> Self {
        Self {
            c0,
            terms: Vec::new(),
        }
    }
    fn var(j: usize) -> Self {
        Self {
            c0: 0,
            terms: vec![(j, 1)],
        }
    }
    fn add(mut self, other: Self, sign: i64) -> Option<Self> {
        self.c0 = self.c0.checked_add(other.c0.checked_mul(sign)?)?;
        for (j, a) in other.terms {
            let scaled = a.checked_mul(sign)?;
            if let Some(pos) = self.terms.iter().position(|&(k, _)| k == j) {
                self.terms[pos].1 = self.terms[pos].1.checked_add(scaled)?;
                if self.terms[pos].1 == 0 {
                    self.terms.remove(pos);
                }
            } else if scaled != 0 {
                self.terms.push((j, scaled));
            }
        }
        Some(self)
    }
    fn scale(mut self, s: i64) -> Option<Self> {
        if s == 0 {
            return Some(Self::constant(0));
        }
        self.c0 = self.c0.checked_mul(s)?;
        for (_, a) in &mut self.terms {
            *a = a.checked_mul(s)?;
        }
        Some(self)
    }
}

fn extract_int_aff(m: &Model, id: Id, node_to_var: &[usize]) -> Option<IntAff> {
    let node = &m.nodes[id];
    match &node.op {
        Op::Constant(x) if x.is_finite() && x.fract() == 0.0 && x.abs() < 1e12 => {
            Some(IntAff::constant(*x as i64))
        }
        Op::Decision => {
            let j = node_to_var[id];
            (j != usize::MAX).then(|| IntAff::var(j))
        }
        Op::Dot(weights) => {
            let mut acc = IntAff::constant(0);
            for (&arg, &w) in node.args.iter().zip(weights.iter()) {
                if !w.is_finite() || w.fract() != 0.0 || w.abs() > 1e9 {
                    return None;
                }
                let a = extract_int_aff(m, arg, node_to_var)?;
                acc = acc.add(a.scale(w as i64)?, 1)?;
            }
            Some(acc)
        }
        Op::Call(op) => match *op {
            OpCode::Sum | OpCode::Add => {
                let mut acc = IntAff::constant(0);
                for &arg in &node.args {
                    acc = acc.add(extract_int_aff(m, arg, node_to_var)?, 1)?;
                }
                Some(acc)
            }
            OpCode::Sub => {
                let a = extract_int_aff(m, node.args[0], node_to_var)?;
                let b = extract_int_aff(m, node.args[1], node_to_var)?;
                a.add(b, -1)
            }
            OpCode::Neg => extract_int_aff(m, node.args[0], node_to_var)?.scale(-1),
            OpCode::Mul if node.args.len() == 2 => {
                let a = extract_int_aff(m, node.args[0], node_to_var)?;
                let b = extract_int_aff(m, node.args[1], node_to_var)?;
                if a.terms.is_empty() {
                    b.scale(a.c0)
                } else if b.terms.is_empty() {
                    a.scale(b.c0)
                } else {
                    None
                }
            }
            _ => None,
        },
        _ => None,
    }
}

/// Encode `x_a - x_b != diff` (i.e. `x_a != x_b + diff`) directly over one-hot literals!
fn encode_neq_offset(solver: &mut CdclSolver, a: usize, b: usize, diff: i64) {
    let (alo, ahi) = (solver.int_encs[a].lo, solver.int_encs[a].hi);
    let (blo, bhi) = (solver.int_encs[b].lo, solver.int_encs[b].hi);
    for va in alo..=ahi {
        let vb = va - diff;
        if vb >= blo && vb <= bhi {
            let la = solver.int_encs[a].eq_var[(va - alo) as usize];
            let lb = solver.int_encs[b].eq_var[(vb - blo) as usize];
            solver.add_clause(vec![neg_lit(la), neg_lit(lb)], false, 0);
        }
    }
}

/// Encode `x_a - x_b <= rhs` directly over order literals `[x <= v]`!
fn encode_diff_le(solver: &mut CdclSolver, a: usize, b: usize, rhs: i64) {
    // For every `vb in blo..=bhi`, if `x_b <= vb` then `x_a <= vb + rhs`!
    // Equivalently, `!(x_b <= vb) v (x_a <= vb + rhs)`!
    let (alo, ahi) = (solver.int_encs[a].lo, solver.int_encs[a].hi);
    let (blo, bhi) = (solver.int_encs[b].lo, solver.int_encs[b].hi);
    for vb in blo..=bhi {
        let va_max = vb + rhs;
        if va_max >= ahi {
            continue; // automatically true
        }
        let mut lits = Vec::with_capacity(2);
        if let Some(gb) = solver.int_encs[b].ge_lit(vb + 1) {
            lits.push(gb);
        }
        if va_max >= alo
            && let Some(la) = solver.int_encs[a].le_lit(va_max)
        {
            lits.push(la);
        }
        solver.add_clause(lits, false, 0);
    }
}

/// Encode `Op::AllDifferent` (`distinct(vars)`) via exact pairwise + value-wise At-Most-One
/// AND Hall-pigeonhole At-Least-One when `vars.len() == domain_size` (e.g. Latin squares / permutations)!
fn encode_all_different(solver: &mut CdclSolver, vars: &[usize]) {
    if vars.len() < 2 {
        return;
    }
    solver.all_diffs.push(vars.to_vec());
    let mut min_v = i64::MAX;
    let mut max_v = i64::MIN;
    for &j in vars {
        min_v = min_v.min(solver.int_encs[j].lo);
        max_v = max_v.max(solver.int_encs[j].hi);
    }
    // For every domain value `v`, at most one variable in `vars` takes value `v`!
    for v in min_v..=max_v {
        let mut lits = Vec::new();
        for &j in vars {
            let enc = &solver.int_encs[j];
            if v >= enc.lo && v <= enc.hi {
                lits.push(pos_lit(enc.eq_var[(v - enc.lo) as usize]));
            }
        }
        if lits.len() >= 2 {
            // Pairwise AMO (compact & maximal arc-consistency propagation for cliques <= 32;
            // sequential-counter AMO for larger cliques > 32!).
            if lits.len() <= 32 {
                for p in 0..lits.len() {
                    for q in (p + 1)..lits.len() {
                        solver.add_clause(vec![not_lit(lits[p]), not_lit(lits[q])], false, 0);
                    }
                }
            } else {
                // Sinz (2005) sequential counter AMO: O(k) clauses with full unit propagation!
                let k = lits.len();
                let s: Vec<usize> = (0..(k - 1)).map(|_| solver.new_var(None)).collect();
                solver.add_clause(vec![not_lit(lits[0]), pos_lit(s[0])], false, 0);
                for i in 1..(k - 1) {
                    solver.add_clause(vec![not_lit(lits[i]), pos_lit(s[i])], false, 0);
                    solver.add_clause(vec![neg_lit(s[i - 1]), pos_lit(s[i])], false, 0);
                    solver.add_clause(vec![not_lit(lits[i]), neg_lit(s[i - 1])], false, 0);
                }
                solver.add_clause(vec![not_lit(lits[k - 1]), neg_lit(s[k - 2])], false, 0);
            }
        }
        // Hall pigeonhole Alo: if EVERY variable in `vars` shares the same `|vars|`-sized domain,
        // every value `v` MUST be taken by at least one variable!
        if lits.len() == vars.len() && (max_v - min_v + 1) as usize == vars.len() {
            solver.add_clause(lits, false, 0);
        }
    }
}

enum CpObj {
    None,
    /// `minimize max(vars)` (e.g. Chromatic Number Graph Coloring!)
    MinMaxVars(Vec<usize>),
    /// `minimize/maximize` linear integer expression (`sign = +1` for min, `-1` for max)
    Linear(IntAff, bool),
}

/// Hardware-POPCNT Bitset Algorithm X (Knuth 2000) + Admissible Branch-and-Bound for pure-binary
/// Exact Set-Partitioning MILPs (`Ax == 1`, e.g. Airline Crew Pairing, Shift Partitioning) where
/// LP relaxations have extreme degeneracy and even 4-thread HiGHS can time out with `inf`!
pub(super) fn try_binary_set_partition_cdcl(
    lp: &super::lp::LinearProgram,
    deadline: Option<Instant>,
) -> Option<(Vec<f64>, f64, bool)> {
    let n = lp.num_vars;
    let m = lp.num_cons;
    if n == 0 || n > 2_048 || m == 0 || m > 256 {
        return None;
    }
    for j in 0..n {
        if !lp.is_int[j] || lp.lx[j] < -1e-9 || lp.ux[j] > 1.0 + 1e-9 {
            return None;
        }
    }
    for i in 0..m {
        let s = lp.row_ptr[i];
        let e = lp.row_ptr[i + 1];
        if e - s == 0 {
            return None;
        }
        if (lp.lc[i] - 1.0).abs() > 1e-9 || (lp.uc[i] - 1.0).abs() > 1e-9 {
            return None;
        }
        for &val in &lp.row_val[s..e] {
            if (val - 1.0).abs() > 1e-9 {
                return None;
            }
        }
    }

    let n_words = n.div_ceil(64);
    let m_words = m.div_ceil(64);

    // Use flat stack-allocated `[u64; 4]` (up to 256 rows) & `[u64; 32]` (up to 2,048 cols) inside DFS:
    // ZERO heap allocations per node -> ~20M bitset nodes/second!
    let mut row_col_bits = vec![[0u64; 32]; m];
    let mut col_row_bits = vec![[0u64; 4]; n];
    let mut col_deg = vec![0usize; n];
    for (i, rbits) in row_col_bits.iter_mut().enumerate().take(m) {
        for &j in &lp.col_idx[lp.row_ptr[i]..lp.row_ptr[i + 1]] {
            rbits[j >> 6] |= 1u64 << (j & 63);
            col_row_bits[j][i >> 6] |= 1u64 << (i & 63);
            col_deg[j] += 1;
        }
    }
    let mut col_compat = vec![[0u64; 32]; n];
    let mut all_cols = [0u64; 32];
    for j in 0..n {
        if lp.ux[j] >= 0.5 && col_deg[j] > 0 {
            all_cols[j >> 6] |= 1u64 << (j & 63);
        }
    }
    for j in 0..n {
        let mut collide = [0u64; 32];
        for (i, rbits) in row_col_bits.iter().enumerate().take(m) {
            if (col_row_bits[j][i >> 6] >> (i & 63)) & 1 != 0 {
                for w in 0..n_words {
                    collide[w] |= rbits[w];
                }
            }
        }
        for w in 0..n_words {
            col_compat[j][w] = all_cols[w] & !collide[w];
        }
    }

    let all_nonneg_c = lp.c.iter().all(|&v| v >= -1e-12);
    let unit_cost: Vec<f64> = (0..n)
        .map(|j| {
            if col_deg[j] > 0 {
                lp.c[j] / col_deg[j] as f64
            } else {
                0.0
            }
        })
        .collect();

    let row_cols_sorted: Vec<Vec<usize>> = (0..m)
        .map(|i| {
            let mut cs: Vec<usize> = (lp.row_ptr[i]..lp.row_ptr[i + 1])
                .map(|k| lp.col_idx[k])
                .collect();
            cs.sort_unstable_by(|&a, &b| unit_cost[a].total_cmp(&unit_cost[b]));
            cs
        })
        .collect();

    let mut uncov_rows = [0u64; 4];
    for i in 0..m {
        uncov_rows[i >> 6] |= 1u64 << (i & 63);
    }
    let mut alive_cols = all_cols;
    let mut init_cost = lp.c0;
    let mut chosen: Vec<usize> = Vec::with_capacity(m);
    for j in 0..n {
        if lp.lx[j] > 0.5 {
            if (alive_cols[j >> 6] >> (j & 63)) & 1 == 0 {
                return None;
            }
            chosen.push(j);
            init_cost += lp.c[j];
            for w in 0..m_words {
                uncov_rows[w] &= !col_row_bits[j][w];
            }
            for w in 0..n_words {
                alive_cols[w] &= col_compat[j][w];
            }
        }
    }

    struct DlxState<'a> {
        m: usize,
        n_words: usize,
        m_words: usize,
        c: &'a [f64],
        unit_cost: &'a [f64],
        all_nonneg_c: bool,
        row_col_bits: &'a [[u64; 32]],
        row_cols_sorted: &'a [Vec<usize>],
        col_row_bits: &'a [[u64; 4]],
        col_compat: &'a [[u64; 32]],
        best_obj: f64,
        best_sol: Option<Vec<usize>>,
        nodes: u64,
        aborted: bool,
        deadline: Option<Instant>,
    }

    fn dfs(
        st: &mut DlxState<'_>,
        uncov: &[u64; 4],
        alive: &[u64; 32],
        cur_cost: f64,
        chosen: &mut Vec<usize>,
    ) {
        st.nodes += 1;
        if st.nodes.is_multiple_of(8192)
            && ((st.best_sol.is_some() && st.nodes >= 49_152)
                || st.deadline.is_some_and(|d| Instant::now() >= d))
        {
            st.aborted = true;
            return;
        }
        let mut best_r = usize::MAX;
        let mut best_cnt = usize::MAX;
        let mut lb_rem = 0.0f64;

        for (w, &ubits) in uncov.iter().enumerate().take(st.m_words) {
            let mut bits = ubits;
            while bits != 0 {
                let tz = bits.trailing_zeros() as usize;
                bits &= bits - 1;
                let r = (w << 6) + tz;
                if r >= st.m {
                    break;
                }
                let rbits = &st.row_col_bits[r];
                let mut cnt = 0usize;
                for cw in 0..st.n_words {
                    cnt += (rbits[cw] & alive[cw]).count_ones() as usize;
                }
                if cnt == 0 {
                    return;
                }
                if cnt < best_cnt {
                    best_cnt = cnt;
                    best_r = r;
                }
                if st.all_nonneg_c && st.best_obj.is_finite() {
                    for &j in &st.row_cols_sorted[r] {
                        if (alive[j >> 6] >> (j & 63)) & 1 != 0 {
                            lb_rem += st.unit_cost[j];
                            break;
                        }
                    }
                    if cur_cost + lb_rem >= st.best_obj - 1e-7 {
                        return;
                    }
                }
            }
        }

        if best_r == usize::MAX {
            if cur_cost < st.best_obj - 1e-9 {
                st.best_obj = cur_cost;
                st.best_sol = Some(chosen.clone());
            }
            return;
        }

        let mut next_uncov = [0u64; 4];
        let mut next_alive = [0u64; 32];
        for &j in &st.row_cols_sorted[best_r] {
            if st.aborted {
                return;
            }
            if (alive[j >> 6] >> (j & 63)) & 1 == 0 {
                continue;
            }
            let next_cost = cur_cost + st.c[j];
            if st.all_nonneg_c && next_cost >= st.best_obj - 1e-7 {
                continue;
            }
            for w in 0..st.m_words {
                next_uncov[w] = uncov[w] & !st.col_row_bits[j][w];
            }
            for w in 0..st.n_words {
                next_alive[w] = alive[w] & st.col_compat[j][w];
            }
            chosen.push(j);
            dfs(st, &next_uncov, &next_alive, next_cost, chosen);
            chosen.pop();
        }
    }

    let mut st = DlxState {
        m,
        n_words,
        m_words,
        c: &lp.c,
        unit_cost: &unit_cost,
        all_nonneg_c,
        row_col_bits: &row_col_bits,
        row_cols_sorted: &row_cols_sorted,
        col_row_bits: &col_row_bits,
        col_compat: &col_compat,
        best_obj: f64::INFINITY,
        best_sol: None,
        nodes: 0,
        aborted: false,
        deadline,
    };
    dfs(&mut st, &uncov_rows, &alive_cols, init_cost, &mut chosen);
    st.best_sol.map(|sol_cols| {
        let mut x = vec![0.0; n];
        for j in sol_cols {
            x[j] = 1.0;
        }
        (x, st.best_obj, !st.aborted)
    })
}

/// Detect and solve pure finite-domain CP models with `distinct` / `!=` / `|x-y| != c` / logical
/// constraints using our zero-dependency CDCL + Lazy Clause Generation engine!
pub(super) fn search(run: &mut Run<'_>) -> Result<Option<(&'static str, bool)>> {
    let m = run.m;
    let n = m.vars.len();
    if n == 0
        || n > 1_200
        || !m.routes.is_empty()
        || !m.lists.is_empty()
        || !m.intervals.is_empty()
        || m.objectives.len() > 1
        || m.vars
            .iter()
            .any(|v| v.real || !v.lo.is_finite() || !v.hi.is_finite() || (v.hi - v.lo) > 128.0)
    {
        return Ok(None);
    }

    // Only claim models that have genuine CP structure (`AllDifferent`, `!=`, `abs`, `or`, `not`, or `max` objective)
    // so pure linear MILPs continue to flow into our SOTA MIP engine!
    let has_cp_op = m.nodes.iter().any(|node| match &node.op {
        Op::AllDifferent => true,
        Op::Call(op) => matches!(
            op,
            OpCode::Ne | OpCode::Or | OpCode::Not | OpCode::Abs | OpCode::Max
        ),
        _ => false,
    });
    if !has_cp_op {
        return Ok(None);
    }

    let mut node_to_var = vec![usize::MAX; m.nodes.len()];
    for (j, v) in m.vars.iter().enumerate() {
        node_to_var[v.node] = j;
    }

    // Pre-check total order-encoded SAT variable budget so compilation stays instant (< 10ms).
    let total_span: usize = m
        .vars
        .iter()
        .map(|v| (v.hi.floor() as i64 - v.lo.ceil() as i64 + 1).max(1) as usize)
        .sum();
    if total_span > 24_000 {
        return Ok(None);
    }

    let mut solver = CdclSolver::new();
    solver.int_to_lin = vec![Vec::new(); n];

    // 1. Create exact Order + One-Hot encoding (`eq_var` + `le_var`) for every integer variable!
    for (j, v) in m.vars.iter().enumerate() {
        let lo = v.lo.ceil() as i64;
        let hi = v.hi.floor() as i64;
        if lo > hi {
            return Ok(Some(("cp-cdcl", false)));
        }
        let span = (hi - lo + 1) as usize;
        let mut eq_var = Vec::with_capacity(span);
        let mut le_var = Vec::with_capacity(span.saturating_sub(1));
        for _ in 0..span {
            eq_var.push(solver.new_var(Some(j)));
        }
        for _ in 0..(span - 1) {
            le_var.push(solver.new_var(Some(j)));
        }
        solver.int_encs.push(IntVarEnc {
            lo,
            hi,
            eq_var: eq_var.clone(),
            le_var: le_var.clone(),
            lazy_le: Vec::new(),
        });

        // Domain axioms:
        // (a) Monotonicity: `[x <= k] => [x <= k+1]`
        for k in 0..le_var.len().saturating_sub(1) {
            solver.add_clause(vec![neg_lit(le_var[k]), pos_lit(le_var[k + 1])], false, 0);
        }
        // (b) Channelling `[x == k] <=> [x <= k] & ![x <= k-1]`!
        if span == 1 {
            solver.add_clause(vec![pos_lit(eq_var[0])], false, 0);
        } else {
            // k = 0: eq[0] <=> le[0]
            solver.add_clause(vec![neg_lit(eq_var[0]), pos_lit(le_var[0])], false, 0);
            solver.add_clause(vec![pos_lit(eq_var[0]), neg_lit(le_var[0])], false, 0);
            // 0 < k < span - 1: eq[k] <=> le[k] & !le[k-1]
            for k in 1..(span - 1) {
                solver.add_clause(vec![neg_lit(eq_var[k]), pos_lit(le_var[k])], false, 0);
                solver.add_clause(vec![neg_lit(eq_var[k]), neg_lit(le_var[k - 1])], false, 0);
                solver.add_clause(
                    vec![
                        pos_lit(eq_var[k]),
                        neg_lit(le_var[k]),
                        pos_lit(le_var[k - 1]),
                    ],
                    false,
                    0,
                );
            }
            // k = span - 1: eq[span-1] <=> !le[span-2]
            let last = span - 1;
            solver.add_clause(
                vec![neg_lit(eq_var[last]), neg_lit(le_var[last - 1])],
                false,
                0,
            );
            solver.add_clause(
                vec![pos_lit(eq_var[last]), pos_lit(le_var[last - 1])],
                false,
                0,
            );
        }
    }

    // 2. Compile every constraint in `m.constraints` into exact clauses or Lazy Linear rows!
    //    If ANY constraint uses an unsupported operator, bail out cleanly (`Ok(None)`)!
    let mut bool_cache: HashMap<Id, u32> = HashMap::new();
    fn encode_bool_expr(
        m: &Model,
        id: Id,
        node_to_var: &[usize],
        solver: &mut CdclSolver,
        cache: &mut HashMap<Id, u32>,
    ) -> Option<u32> {
        if let Some(&l) = cache.get(&id) {
            return Some(l);
        }
        let node = &m.nodes[id];
        let lit = match &node.op {
            Op::Decision => {
                let j = node_to_var[id];
                if j == usize::MAX || solver.int_encs[j].lo != 0 || solver.int_encs[j].hi != 1 {
                    return None;
                }
                pos_lit(solver.int_encs[j].eq_var[1])
            }
            Op::Call(OpCode::Not) if node.args.len() == 1 => not_lit(encode_bool_expr(
                m,
                node.args[0],
                node_to_var,
                solver,
                cache,
            )?),
            Op::Call(OpCode::And) => {
                let mut sub = Vec::with_capacity(node.args.len());
                for &a in &node.args {
                    sub.push(encode_bool_expr(m, a, node_to_var, solver, cache)?);
                }
                let z = pos_lit(solver.new_var(None));
                let mut big = vec![z];
                for &l in &sub {
                    solver.add_clause(vec![not_lit(z), l], false, 0);
                    big.push(not_lit(l));
                }
                solver.add_clause(big, false, 0);
                z
            }
            Op::Call(OpCode::Or) => {
                let mut sub = Vec::with_capacity(node.args.len());
                for &a in &node.args {
                    sub.push(encode_bool_expr(m, a, node_to_var, solver, cache)?);
                }
                let z = pos_lit(solver.new_var(None));
                let mut big = vec![not_lit(z)];
                for &l in &sub {
                    solver.add_clause(vec![z, not_lit(l)], false, 0);
                    big.push(l);
                }
                solver.add_clause(big, false, 0);
                z
            }
            Op::Call(OpCode::Eq) if node.args.len() == 2 => {
                let a = extract_int_aff(m, node.args[0], node_to_var)?;
                let b = extract_int_aff(m, node.args[1], node_to_var)?;
                let diff = a.add(b, -1)?;
                if diff.terms.len() == 1 && diff.terms[0].1.abs() == 1 {
                    let (j, s) = diff.terms[0];
                    let val = -diff.c0 * s;
                    let enc = &solver.int_encs[j];
                    if val >= enc.lo && val <= enc.hi {
                        pos_lit(enc.eq_var[(val - enc.lo) as usize])
                    } else {
                        let z = pos_lit(solver.new_var(None));
                        solver.add_clause(vec![not_lit(z)], false, 0);
                        z
                    }
                } else {
                    return None;
                }
            }
            Op::Call(OpCode::Ne) if node.args.len() == 2 => {
                let a = extract_int_aff(m, node.args[0], node_to_var)?;
                let b = extract_int_aff(m, node.args[1], node_to_var)?;
                let diff = a.add(b, -1)?;
                if diff.terms.len() == 1 && diff.terms[0].1.abs() == 1 {
                    let (j, s) = diff.terms[0];
                    let val = -diff.c0 * s;
                    let enc = &solver.int_encs[j];
                    if val >= enc.lo && val <= enc.hi {
                        neg_lit(enc.eq_var[(val - enc.lo) as usize])
                    } else {
                        let z = pos_lit(solver.new_var(None));
                        solver.add_clause(vec![z], false, 0);
                        z
                    }
                } else {
                    return None;
                }
            }
            _ => return None,
        };
        cache.insert(id, lit);
        Some(lit)
    }

    let add_linear_le = |solver: &mut CdclSolver, terms: Vec<(usize, i64)>, rhs: i64| -> bool {
        if terms.is_empty() {
            if 0 > rhs {
                solver.unsat_at_root = true;
            }
            return true;
        }
        if terms.len() == 1 {
            let (j, a) = terms[0];
            let enc = &solver.int_encs[j];
            if a > 0 {
                let hi = rhs.div_euclid(a);
                if hi < enc.lo {
                    solver.unsat_at_root = true;
                } else if let Some(l) = enc.le_lit(hi) {
                    solver.add_clause(vec![l], false, 0);
                }
            } else {
                let lo = (-rhs).div_euclid(-a) + i64::from((-rhs).rem_euclid(-a) != 0);
                if lo > enc.hi {
                    solver.unsat_at_root = true;
                } else if let Some(l) = enc.ge_lit(lo) {
                    solver.add_clause(vec![l], false, 0);
                }
            }
            return true;
        }
        if terms.len() == 2 && terms[0].1 == 1 && terms[1].1 == -1 {
            encode_diff_le(solver, terms[0].0, terms[1].0, rhs);
            solver.diff_edges.push((terms[0].0, terms[1].0, rhs));
            return true;
        }
        if terms.len() == 2 && terms[0].1 == -1 && terms[1].1 == 1 {
            encode_diff_le(solver, terms[1].0, terms[0].0, rhs);
            solver.diff_edges.push((terms[1].0, terms[0].0, rhs));
            return true;
        }
        if terms.len() <= 32 {
            let rid = solver.lazy_lin.len();
            for &(iv, _) in &terms {
                solver.int_to_lin[iv].push(rid);
            }
            solver.lazy_lin.push(LazyLinear { terms, rhs });
            return true;
        }
        false
    };

    for &cid in &m.constraints {
        match &m.nodes[cid].op {
            Op::Constant(v) if *v == 1.0 => continue,
            Op::Constant(_) => {
                solver.unsat_at_root = true;
                continue;
            }
            Op::AllDifferent => {
                let mut vars = Vec::with_capacity(m.nodes[cid].args.len());
                for &arg in &m.nodes[cid].args {
                    let j = node_to_var[arg];
                    if j == usize::MAX {
                        return Ok(None);
                    }
                    vars.push(j);
                }
                encode_all_different(&mut solver, &vars);
            }
            Op::Call(OpCode::Ne) if m.nodes[cid].args.len() == 2 => {
                let (la, lb) = (m.nodes[cid].args[0], m.nodes[cid].args[1]);
                // Check `abs(x - y) != c` (N-Queens diagonal pattern!)
                let mut handled = false;
                for (abs_side, c_side) in [(la, lb), (lb, la)] {
                    if matches!(m.nodes[abs_side].op, Op::Call(OpCode::Abs))
                        && m.nodes[abs_side].args.len() == 1
                        && let Op::Constant(cv) = m.nodes[c_side].op
                        && cv.is_finite()
                        && cv.fract() == 0.0
                        && let Some(diff) =
                            extract_int_aff(m, m.nodes[abs_side].args[0], &node_to_var)
                        && diff.terms.len() == 2
                        && diff.terms[0].1.abs() == 1
                        && diff.terms[1].1.abs() == 1
                        && diff.terms[0].1 == -diff.terms[1].1
                    {
                        let (a, b) = if diff.terms[0].1 == 1 {
                            (diff.terms[0].0, diff.terms[1].0)
                        } else {
                            (diff.terms[1].0, diff.terms[0].0)
                        };
                        let c_int = cv as i64;
                        encode_neq_offset(&mut solver, a, b, c_int - diff.c0);
                        if c_int != 0 {
                            encode_neq_offset(&mut solver, a, b, -c_int - diff.c0);
                        }
                        handled = true;
                        break;
                    }
                }
                if handled {
                    continue;
                }
                let Some(a) = extract_int_aff(m, la, &node_to_var) else {
                    return Ok(None);
                };
                let Some(b) = extract_int_aff(m, lb, &node_to_var) else {
                    return Ok(None);
                };
                let Some(diff) = a.add(b, -1) else {
                    return Ok(None);
                };
                if diff.terms.len() == 1 && diff.terms[0].1.abs() == 1 {
                    let (j, s) = diff.terms[0];
                    let forbid = -diff.c0 * s;
                    let enc = &solver.int_encs[j];
                    if forbid >= enc.lo && forbid <= enc.hi {
                        let v = enc.eq_var[(forbid - enc.lo) as usize];
                        solver.add_clause(vec![neg_lit(v)], false, 0);
                    }
                } else if diff.terms.len() == 2
                    && diff.terms[0].1.abs() == 1
                    && diff.terms[1].1.abs() == 1
                    && diff.terms[0].1 == -diff.terms[1].1
                {
                    let (va, vb) = if diff.terms[0].1 == 1 {
                        (diff.terms[0].0, diff.terms[1].0)
                    } else {
                        (diff.terms[1].0, diff.terms[0].0)
                    };
                    encode_neq_offset(&mut solver, va, vb, -diff.c0);
                } else {
                    return Ok(None);
                }
            }
            Op::Call(op @ (OpCode::Le | OpCode::Lt | OpCode::Ge | OpCode::Gt | OpCode::Eq))
                if m.nodes[cid].args.len() == 2 =>
            {
                let Some(a) = extract_int_aff(m, m.nodes[cid].args[0], &node_to_var) else {
                    return Ok(None);
                };
                let Some(b) = extract_int_aff(m, m.nodes[cid].args[1], &node_to_var) else {
                    return Ok(None);
                };
                let Some(diff) = a.add(b, -1) else {
                    return Ok(None);
                };
                let ok = match *op {
                    OpCode::Le => add_linear_le(&mut solver, diff.terms, -diff.c0),
                    OpCode::Lt => add_linear_le(&mut solver, diff.terms, -diff.c0 - 1),
                    OpCode::Ge => {
                        let neg: Vec<_> = diff.terms.into_iter().map(|(j, c)| (j, -c)).collect();
                        add_linear_le(&mut solver, neg, diff.c0)
                    }
                    OpCode::Gt => {
                        let neg: Vec<_> = diff.terms.into_iter().map(|(j, c)| (j, -c)).collect();
                        add_linear_le(&mut solver, neg, diff.c0 - 1)
                    }
                    OpCode::Eq => {
                        let neg: Vec<_> = diff.terms.iter().map(|&(j, c)| (j, -c)).collect();
                        add_linear_le(&mut solver, diff.terms, -diff.c0)
                            && add_linear_le(&mut solver, neg, diff.c0)
                    }
                    _ => false,
                };
                if !ok {
                    return Ok(None);
                }
            }
            Op::Call(OpCode::Or | OpCode::And | OpCode::Not) => {
                let Some(l) = encode_bool_expr(m, cid, &node_to_var, &mut solver, &mut bool_cache)
                else {
                    return Ok(None);
                };
                solver.add_clause(vec![l], false, 0);
            }
            _ => return Ok(None),
        }
    }

    // 3. Recognize optional exact objective (`minimize max(x_j)` OR linear integer objective)!
    let obj_kind = if m.objectives.is_empty() {
        CpObj::None
    } else {
        let (oid, maximize) = m.objectives[0];
        if !maximize
            && matches!(m.nodes[oid].op, Op::Call(OpCode::Max))
            && m.nodes[oid]
                .args
                .iter()
                .all(|&a| node_to_var[a] != usize::MAX)
        {
            let vs: Vec<usize> = m.nodes[oid].args.iter().map(|&a| node_to_var[a]).collect();
            CpObj::MinMaxVars(vs)
        } else if let Some(aff) = extract_int_aff(m, oid, &node_to_var)
            && aff.terms.len() <= 32
        {
            CpObj::Linear(aff, maximize)
        } else {
            return Ok(None);
        }
    };

    // 4. Solve! If optimization objective exists, run clause-preserving iterative tightening
    //    `obj <= best - 1` until UNSAT proves certified global optimality!
    let deadline = run.opt.time_limit.map(|d| run.clock + d);
    run.starts += 1;

    // Guide initial phase-saving polarity toward objective direction (cost-guided branching)!
    let mut obj_lin_slot: Option<usize> = None;
    if let CpObj::Linear(ref aff, maximize) = obj_kind {
        for &(j, a) in &aff.terms {
            let want_small = if maximize { a < 0 } else { a > 0 };
            for &lv in &solver.int_encs[j].le_var {
                solver.saved_phase[lv] = if want_small { TRUE } else { FALSE };
            }
        }
    } else if let CpObj::MinMaxVars(ref vs) = obj_kind {
        for &j in vs {
            for &lv in &solver.int_encs[j].le_var {
                solver.saved_phase[lv] = TRUE;
            }
        }
    }

    // Trigger initial root propagation of all lazy linear rows!
    for iv in 0..n {
        if !solver.int_to_lin[iv].is_empty() && solver.propagate_lazy_linear(iv).is_some() {
            solver.unsat_at_root = true;
            break;
        }
    }

    // For `CpObj::Linear`: build embedded CP-SAT Dual Simplex LP Relaxation (all linear rows +
    // exact AllDifferent Polymatroid sum/subset facets!) -> compute joint LP + Rearrangement LB
    // -> run O(log Delta) binary search with embedded LP-Farkas & Reduced-Cost 1-UIP propagation!
    if let CpObj::Linear(ref aff, maximize) = obj_kind {
        let terms_min: Vec<(usize, i64)> = if maximize {
            aff.terms.iter().map(|&(j, a)| (j, -a)).collect()
        } else {
            aff.terms.clone()
        };
        let c0_min = if maximize { -aff.c0 } else { aff.c0 };

        // Construct embedded CP-SAT Linear Relaxation LP (exact for all integer solutions!).
        if n <= 128
            && (!solver.lazy_lin.is_empty()
                || m.constraints
                    .iter()
                    .any(|&cid| matches!(m.nodes[cid].op, Op::AllDifferent)))
        {
            let mut c_lp = vec![0.0f64; n];
            for &(j, a) in &terms_min {
                c_lp[j] += a as f64;
            }
            let lx_lp: Vec<f64> = (0..n).map(|j| solver.int_encs[j].lo as f64).collect();
            let ux_lp: Vec<f64> = (0..n).map(|j| solver.int_encs[j].hi as f64).collect();
            let mut lc_lp: Vec<f64> = Vec::new();
            let mut uc_lp: Vec<f64> = Vec::new();
            let mut trip: Vec<(usize, usize, f64)> = Vec::new();

            for ll in &solver.lazy_lin {
                let r = lc_lp.len();
                for &(j, a) in &ll.terms {
                    trip.push((r, j, a as f64));
                }
                lc_lp.push(f64::NEG_INFINITY);
                uc_lp.push(ll.rhs as f64);
            }
            // Add exact Hooker (2007) AllDifferent Polymatroid Facets:
            //   1. Exact total sum equality for full permutations: sum_{j in D} x_j == k*(lo+hi)/2
            //   2. Exact subset polymatroid bounds for every linear constraint's variable subset S ⊂ D!
            for &cid in &m.constraints {
                if matches!(m.nodes[cid].op, Op::AllDifferent) {
                    let ad_vars: Vec<usize> =
                        m.nodes[cid].args.iter().map(|&a| node_to_var[a]).collect();
                    if ad_vars.len() < 2 {
                        continue;
                    }
                    let lo0 = solver.int_encs[ad_vars[0]].lo;
                    let hi0 = solver.int_encs[ad_vars[0]].hi;
                    let same_dom = ad_vars
                        .iter()
                        .all(|&j| solver.int_encs[j].lo == lo0 && solver.int_encs[j].hi == hi0);
                    if same_dom && (hi0 - lo0 + 1) as usize == ad_vars.len() {
                        let k = ad_vars.len() as i64;
                        let tot = k * (lo0 + hi0) / 2;
                        let r = lc_lp.len();
                        for &j in &ad_vars {
                            trip.push((r, j, 1.0));
                        }
                        lc_lp.push(tot as f64);
                        uc_lp.push(tot as f64);

                        for ll in &solver.lazy_lin {
                            let mut sub: Vec<usize> = ll
                                .terms
                                .iter()
                                .map(|&(j, _)| j)
                                .filter(|j| ad_vars.contains(j))
                                .collect();
                            sub.sort_unstable();
                            sub.dedup();
                            let s = sub.len() as i64;
                            if s >= 2 && s < k && lc_lp.len() < 120 {
                                let min_s = s * lo0 + s * (s - 1) / 2;
                                let max_s = s * hi0 - s * (s - 1) / 2;
                                let rs = lc_lp.len();
                                for &j in &sub {
                                    trip.push((rs, j, 1.0));
                                }
                                lc_lp.push(min_s as f64);
                                uc_lp.push(max_s as f64);
                            }
                        }
                    }
                }
            }
            if !lc_lp.is_empty() && lc_lp.len() <= 128 {
                let lp_rel = LinearProgram::from_triplets(
                    n,
                    lc_lp.len(),
                    c0_min as f64,
                    c_lp,
                    lx_lp,
                    ux_lp,
                    lc_lp,
                    uc_lp,
                    vec![true; n],
                    vec![],
                    trip,
                );
                solver.lp_relax = Some(lp_rel);
            }
        }

        let base_solver = solver.clone();
        let eval_min = |x: &[f64]| -> i64 {
            c0_min
                + terms_min
                    .iter()
                    .map(|&(j, a)| a * (x[j].round() as i64))
                    .sum::<i64>()
        };

        // 1. Box LB + Rearrangement LB + Embedded Joint LP Relaxation LB!
        let mut lb: i64 = c0_min
            + terms_min
                .iter()
                .map(|&(j, a)| {
                    let enc = &base_solver.int_encs[j];
                    if a >= 0 { a * enc.lo } else { a * enc.hi }
                })
                .sum::<i64>();
        if let Some(ref lp_rel) = base_solver.lp_relax {
            let cur_lx: Vec<f64> = (0..n)
                .map(|j| base_solver.int_encs[j].cur_lo(&base_solver.assigns) as f64)
                .collect();
            let cur_ux: Vec<f64> = (0..n)
                .map(|j| base_solver.int_encs[j].cur_hi(&base_solver.assigns) as f64)
                .collect();
            if let Some(sr) = solve_dual_simplex(
                lp_rel,
                Some(&cur_lx),
                Some(&cur_ux),
                None,
                2_000,
                false,
                deadline,
            ) && sr.sol.status == LpStatus::Optimal
                && sr.sol.safe_dual_bound.is_finite()
            {
                lb = lb.max((sr.sol.safe_dual_bound - 1e-6).ceil() as i64);
            }
        }
        for &cid in &m.constraints {
            if matches!(m.nodes[cid].op, Op::AllDifferent) {
                let ad_vars: Vec<usize> =
                    m.nodes[cid].args.iter().map(|&a| node_to_var[a]).collect();
                if terms_min.len() == ad_vars.len()
                    && terms_min.iter().all(|&(j, _)| ad_vars.contains(&j))
                {
                    let lo0 = base_solver.int_encs[ad_vars[0]].lo;
                    let hi0 = base_solver.int_encs[ad_vars[0]].hi;
                    if ad_vars.iter().all(|&j| {
                        base_solver.int_encs[j].lo == lo0 && base_solver.int_encs[j].hi == hi0
                    }) && (hi0 - lo0 + 1) as usize == ad_vars.len()
                    {
                        let mut wts: Vec<i64> = terms_min.iter().map(|&(_, a)| a).collect();
                        wts.sort_unstable_by(|a, b| b.cmp(a)); // descending weights
                        let rear_lb: i64 = c0_min
                            + wts
                                .iter()
                                .enumerate()
                                .map(|(k, &w)| w * (lo0 + k as i64))
                                .sum::<i64>();
                        lb = lb.max(rear_lb);
                    }
                }
            }
        }

        // 2. Find first feasible solution to establish `ub`.
        let mut found_any = false;
        let mut ub = i64::MAX;
        let mut total_conflicts = 0u64;
        if let Some(sat) = solver.solve(deadline) {
            total_conflicts += solver.conflicts;
            if !sat {
                run.nodes = total_conflicts;
                run.failures = total_conflicts;
                if run.best.is_empty() {
                    let lo_x: Vec<f64> = m.vars.iter().map(|v| v.lo).collect();
                    let vals = m.full(&lo_x)?;
                    let sc = m.score(&vals)?;
                    run.observe(&sc, &lo_x);
                }
                return Ok(Some(("cp-cdcl", false)));
            }
            found_any = true;
            let x = solver.decode_ints();
            ub = eval_min(&x);
            let vals = m.full(&x)?;
            let sc = m.score(&vals)?;
            run.observe(&sc, &x);
        }

        // 3. Exact O(log(ub - lb)) Binary Search probing `obj <= mid` with Embedded LP-Farkas Propagator!
        let mut proven = found_any && lb >= ub;
        while found_any && lb < ub && deadline.is_none_or(|d| Instant::now() < d) {
            let mid = lb + (ub - lb) / 2;
            let mut probe = base_solver.clone();
            probe.lp_obj_limit = Some(mid);
            let rid = probe.lazy_lin.len();
            if terms_min.len() <= 32 {
                for &(iv, _) in &terms_min {
                    probe.int_to_lin[iv].push(rid);
                }
                probe.lazy_lin.push(LazyLinear {
                    terms: terms_min.clone(),
                    rhs: mid - c0_min,
                });
                for &(iv, _) in &terms_min {
                    if probe.propagate_lazy_linear(iv).is_some() {
                        probe.unsat_at_root = true;
                        break;
                    }
                }
            }
            match probe.solve(deadline) {
                Some(true) => {
                    total_conflicts += probe.conflicts;
                    let x = probe.decode_ints();
                    let val = eval_min(&x);
                    if val < ub {
                        ub = val;
                        let vals = m.full(&x)?;
                        let sc = m.score(&vals)?;
                        run.observe(&sc, &x);
                    }
                    if lb >= ub {
                        proven = true;
                        break;
                    }
                }
                Some(false) => {
                    total_conflicts += probe.conflicts;
                    lb = mid + 1;
                    if lb >= ub {
                        proven = true;
                        break;
                    }
                }
                None => {
                    total_conflicts += probe.conflicts;
                    break;
                }
            }
        }
        run.nodes = total_conflicts;
        run.failures = total_conflicts;
        if run.best.is_empty() {
            let lo_x: Vec<f64> = m.vars.iter().map(|v| v.lo).collect();
            let vals = m.full(&lo_x)?;
            let sc = m.score(&vals)?;
            run.observe(&sc, &lo_x);
        }
        return Ok(Some(("cp-cdcl", proven && run.best.first() == Some(&0.0))));
    }

    let mut found_any = false;
    let mut proven = false;

    loop {
        match solver.solve(deadline) {
            Some(true) => {
                found_any = true;
                let x = solver.decode_ints();
                let vals = m.full(&x)?;
                let sc = m.score(&vals)?;
                run.observe(&sc, &x);
                run.nodes += solver.conflicts;
                run.failures = solver.conflicts;

                // Tighten objective bound for exact optimality proof (preserving all learned clauses!).
                solver.cancel_until(0);
                match &obj_kind {
                    CpObj::None => {
                        proven = sc[0] == 0.0;
                        break;
                    }
                    CpObj::MinMaxVars(vs) => {
                        let cur_max = vs.iter().map(|&j| x[j].round() as i64).max().unwrap_or(0);
                        let target = cur_max - 1;
                        for &j in vs {
                            let enc = &solver.int_encs[j];
                            if target < enc.lo {
                                solver.unsat_at_root = true;
                                break;
                            }
                            if let Some(l) = enc.le_lit(target) {
                                solver.add_clause(vec![l], false, 0);
                            }
                        }
                    }
                    CpObj::Linear(aff, maximize) => {
                        let cur_val: i64 = aff.c0
                            + aff
                                .terms
                                .iter()
                                .map(|&(j, a)| a * (x[j].round() as i64))
                                .sum::<i64>();
                        let new_rhs = if *maximize {
                            aff.c0 - (cur_val + 1)
                        } else {
                            (cur_val - 1) - aff.c0
                        };
                        if let Some(rid) = obj_lin_slot {
                            solver.lazy_lin[rid].rhs = new_rhs;
                        } else {
                            let terms = if *maximize {
                                aff.terms.iter().map(|&(j, a)| (j, -a)).collect()
                            } else {
                                aff.terms.clone()
                            };
                            if terms.len() <= 32 {
                                let rid = solver.lazy_lin.len();
                                for &(iv, _) in &terms {
                                    solver.int_to_lin[iv].push(rid);
                                }
                                solver.lazy_lin.push(LazyLinear {
                                    terms,
                                    rhs: new_rhs,
                                });
                                obj_lin_slot = Some(rid);
                            } else {
                                add_linear_le(&mut solver, terms, new_rhs);
                            }
                        }
                        for &(iv, _) in &aff.terms {
                            if solver.propagate_lazy_linear(iv).is_some() {
                                solver.unsat_at_root = true;
                                break;
                            }
                        }
                    }
                }
            }
            Some(false) => {
                proven = found_any;
                run.nodes = solver.conflicts;
                run.failures = solver.conflicts;
                break;
            }
            None => {
                run.nodes = solver.conflicts;
                run.failures = solver.conflicts;
                break;
            }
        }
    }

    if run.best.is_empty() {
        let lo_x: Vec<f64> = m.vars.iter().map(|v| v.lo).collect();
        let vals = m.full(&lo_x)?;
        let sc = m.score(&vals)?;
        run.observe(&sc, &lo_x);
    }
    Ok(Some(("cp-cdcl", proven && run.best.first() == Some(&0.0))))
}

/// High-level Constraint Programming constraint for the Lazy-Order-Literal CDCL+LCG API
/// (used directly by MiniZinc FlatZinc `.fzn` models and huge-domain scheduling/CP benchmarks!).
#[derive(Clone, Debug)]
pub enum CpConstraint {
    /// `sum_k coeff_k * x_{var_k} <= rhs`
    LinearLe(Vec<(usize, i64)>, i64),
    /// `x_u - x_v <= c` (fed directly into Huub-style Difference-Logic Bellman–Ford propagator!)
    DiffLe(usize, usize, i64),
    /// `x_a != x_b`
    Ne(usize, usize),
    /// `AllDifferent(vars)` (Hall-interval bound-consistency + pairwise AMO for compact domains)
    AllDifferent(Vec<usize>),
    /// `Cumulative(starts, durations, demands, capacity)` (Time-Table + Energetic LCG!)
    Cumulative {
        starts: Vec<usize>,
        durs: Vec<i64>,
        dems: Vec<i64>,
        cap: i64,
    },
    /// `Disjunctive(starts, durations)` (unary resource machine — Time-Table + Energetic Edge-Finding!)
    Disjunctive { starts: Vec<usize>, durs: Vec<i64> },
    /// `BoolClause(pos, neg)`: `OR_{p in pos} (x_p == 1) OR OR_{q in neg} (x_q == 0)`
    BoolClause(Vec<usize>, Vec<usize>),
    /// `ReifLinearLe(b, terms, rhs)`: `x_b == 1 => sum a_j x_j <= rhs`
    ReifLinearLe(usize, Vec<(usize, i64)>, i64),
    /// `Circuit(succ)`: Hamiltonian cycle with Tarjan/DFS Subtour-Elimination Lazy Nogoods!
    Circuit(Vec<usize>),
    /// `Element(idx, table, result)`: 1-based FlatZinc `table[idx - 1] == result`!
    Element(usize, Vec<i64>, usize),
    /// `VarElement(idx, var_array, result)`: 1-based FlatZinc `var_array[idx - 1] == result`!
    VarElement(usize, Vec<usize>, usize),
    /// `Table(vars, tuples)`: Compact-Table extensional relation `(x_{v_0}, ..., x_{v_{k-1}}) in tuples`!
    Table(Vec<usize>, Vec<Vec<i64>>),
    /// `IntTimes(a, b, res)`: exact integer multiplication `x_a * x_b == x_res`!
    IntTimes(usize, usize, usize),
    /// `SetIn(var, allowed)`: restricts `x_var` to the exact finite set `allowed`!
    SetIn(usize, Vec<i64>),
    /// 2D Non-Overlapping Rectangles (`fzn_diffn`): for all `i < j`,
    /// `x[i] + dx[i] <= x[j]  OR  x[j] + dx[j] <= x[i]  OR  y[i] + dy[i] <= y[j]  OR  y[j] + dy[j] <= y[i]`!
    Diffn {
        x: Vec<usize>,
        y: Vec<usize>,
        dx: Vec<i64>,
        dy: Vec<i64>,
    },
    /// Lexicographic ordering (`fzn_lex_lesseq_int`): `xs <=_lex ys`!
    LexLessEq(Vec<usize>, Vec<usize>),
    /// Value occurrence count (`fzn_count_eq`): `|{i : xs[i] == target}| == res`!
    CountEq(Vec<usize>, i64, usize),
    /// Deterministic Finite Automaton (`fzn_regular`): sequence `vars` (1-based symbols `1..=symbols`)
    /// must be accepted by DFA `(states, symbols, trans[q * symbols + s] -> next_state (0 = dead), init, accept)`!
    Regular {
        vars: Vec<usize>,
        states: usize,
        symbols: usize,
        transitions: Vec<usize>,
        init: usize,
        accept: Vec<usize>,
    },
}

#[derive(Clone, Debug)]
pub enum CpObjective {
    Satisfy,
    MinimizeVar(usize),
    MaximizeVar(usize),
    MinimizeLinear(Vec<(usize, i64)>, i64),
}

#[derive(Clone, Debug)]
pub struct CpModel {
    pub names: Vec<String>,
    pub lo: Vec<i64>,
    pub hi: Vec<i64>,
    pub constraints: Vec<CpConstraint>,
    pub objective: CpObjective,
}

#[derive(Clone, Debug)]
pub struct CpSolution {
    pub status: Status,
    pub values: Vec<i64>,
    pub objective: Option<i64>,
    pub conflicts: u64,
    pub sat_vars_allocated: usize,
    pub drat_clauses: Vec<Vec<i32>>,
}

impl CpModel {
    /// Replay a candidate independently of the SAT encoding before it can
    /// tighten a shared cutoff. Assumes well-formed variable indices.
    pub fn accepts(&self, x: &[i64]) -> bool {
        use CpConstraint::*;
        if x.len() != self.lo.len()
            || x.iter()
                .enumerate()
                .any(|(j, v)| *v < self.lo[j] || *v > self.hi[j])
        {
            return false;
        }
        let val = |j: usize| i128::from(x[j]);
        let linear = |terms: &[(usize, i64)], rhs: i64| {
            terms
                .iter()
                .try_fold(0i128, |sum, &(j, a)| {
                    sum.checked_add(val(j) * i128::from(a))
                })
                .is_some_and(|s| s <= i128::from(rhs))
        };
        let index = |j: usize| usize::try_from(x[j]).ok()?.checked_sub(1);
        self.constraints.iter().all(|con| match con {
            LinearLe(t, r) => linear(t, *r),
            DiffLe(u, v, c) => val(*u) - val(*v) <= i128::from(*c),
            Ne(u, v) => x[*u] != x[*v],
            AllDifferent(vs) => {
                let mut seen = std::collections::HashSet::with_capacity(vs.len());
                vs.iter().all(|&j| seen.insert(x[j]))
            }
            Cumulative {
                starts,
                durs,
                dems,
                cap,
            } => {
                // Half-open intervals. Aggregate coincident events first.
                let mut events = std::collections::BTreeMap::<i128, i128>::new();
                for ((&j, &d), &load) in starts.iter().zip(durs).zip(dems) {
                    *events.entry(val(j)).or_default() += i128::from(load);
                    *events.entry(val(j) + i128::from(d)).or_default() -= i128::from(load);
                }
                let mut load = 0;
                events.values().all(|delta| {
                    load += delta;
                    load <= i128::from(*cap)
                })
            }
            Disjunctive { starts, durs } => {
                let mut tasks: Vec<_> = starts
                    .iter()
                    .zip(durs)
                    .filter(|(_, d)| **d > 0)
                    .map(|(&v, &d)| (val(v), val(v) + i128::from(d)))
                    .collect();
                tasks.sort_unstable();
                tasks.windows(2).all(|p| p[0].1 <= p[1].0)
            }
            BoolClause(pos, neg) => {
                pos.iter().any(|&j| x[j] == 1) || neg.iter().any(|&j| x[j] == 0)
            }
            ReifLinearLe(b, t, r) => x[*b] == 0 || (x[*b] == 1 && linear(t, *r)),
            Circuit(vs) => {
                let base = vs.iter().map(|&j| self.lo[j]).min().unwrap_or(1);
                let mut seen = vec![false; vs.len()];
                let mut at = 0;
                for _ in vs {
                    if at >= vs.len() || seen[at] {
                        return false;
                    }
                    seen[at] = true;
                    let Ok(next) = usize::try_from(val(vs[at]) - i128::from(base)) else {
                        return false;
                    };
                    at = next;
                }
                at == 0
            }
            Element(i, t, r) => index(*i).and_then(|k| t.get(k)) == Some(&x[*r]),
            VarElement(i, t, r) => index(*i)
                .and_then(|k| t.get(k))
                .is_some_and(|&j| x[j] == x[*r]),
            Table(vs, rows) => rows
                .iter()
                .any(|row| vs.iter().map(|&j| x[j]).eq(row.iter().copied())),
            IntTimes(a, b, r) => val(*a) * val(*b) == val(*r),
            SetIn(v, allowed) => allowed.contains(&x[*v]),
            Diffn { x: xs, y, dx, dy } => {
                let before = |i: usize, j: usize| {
                    val(xs[i]) + i128::from(dx[i]) <= val(xs[j])
                        || val(y[i]) + i128::from(dy[i]) <= val(y[j])
                };
                (0..xs.len()).all(|i| (0..i).all(|j| before(i, j) || before(j, i)))
            }
            LexLessEq(a, b) => a.iter().map(|&j| x[j]).le(b.iter().map(|&j| x[j])),
            CountEq(vs, t, r) => vs.iter().filter(|&&j| x[j] == *t).count() as i64 == x[*r],
            Regular {
                vars,
                states,
                symbols,
                transitions,
                init,
                accept,
            } => {
                let mut state = *init;
                for &j in vars {
                    let Some(s) = index(j) else { return false };
                    if s >= *symbols || state == 0 || state > *states {
                        return false;
                    }
                    state = transitions[(state - 1) * symbols + s];
                }
                state != 0 && accept.contains(&state)
            }
        })
    }
}

/// Solve a standalone Constraint Programming model (`CpModel`) with:
/// - **Lazy On-Demand Order Literals** for huge domains (`span > 256`, including `[0, 10^9]`!)
/// - **Hall-Interval `AllDifferent`**, **Time-Table + Energetic `Cumulative`**, **Difference Logic**,
///   and **Lazy Linear 1-UIP Explanations**
/// - **Optional DRAT Proof Certificate Logging** (`record_drat = true`)!
pub fn solve_cp_model(
    model: &CpModel,
    time_limit: Option<std::time::Duration>,
    record_drat: bool,
) -> CpSolution {
    solve_cp_model_with_bus(model, time_limit, record_drat, None, false)
}

fn solve_cp_model_with_bus(
    model: &CpModel,
    time_limit: Option<std::time::Duration>,
    record_drat: bool,
    shared_bus: Option<&super::bound_bus::BoundBus>,
    diversify_phase: bool,
) -> CpSolution {
    let n = model.lo.len();
    let deadline = time_limit.map(|d| Instant::now() + d);
    let mut solver = CdclSolver::new();
    if record_drat {
        solver.drat_log = Some(Vec::new());
    }
    solver.int_to_lin = vec![Vec::new(); n];

    // 1. Encode variables: dense order+one-hot for compact spans (`<= 256`),
    //    LAZY ON-DEMAND ORDER LITERALS (`0` initial SAT vars!) for huge domains (`> 256`, even `10^9`)!
    for j in 0..n {
        let lo = model.lo[j];
        let hi = model.hi[j];
        if lo > hi {
            return CpSolution {
                status: Status::Infeasible,
                values: vec![0; n],
                objective: None,
                conflicts: 0,
                sat_vars_allocated: 0,
                drat_clauses: Vec::new(),
            };
        }
        let span = (hi - lo).saturating_add(1);
        if span <= 256 {
            let s = span as usize;
            let mut eq_var = Vec::with_capacity(s);
            let mut le_var = Vec::with_capacity(s.saturating_sub(1));
            for _ in 0..s {
                eq_var.push(solver.new_var(Some(j)));
            }
            for _ in 0..s.saturating_sub(1) {
                le_var.push(solver.new_var(Some(j)));
            }
            solver.int_encs.push(IntVarEnc {
                lo,
                hi,
                eq_var: eq_var.clone(),
                le_var: le_var.clone(),
                lazy_le: Vec::new(),
            });
            for k in 0..le_var.len().saturating_sub(1) {
                solver.add_clause(vec![neg_lit(le_var[k]), pos_lit(le_var[k + 1])], false, 0);
            }
            if s == 1 {
                solver.add_clause(vec![pos_lit(eq_var[0])], false, 0);
            } else {
                solver.add_clause(vec![neg_lit(eq_var[0]), pos_lit(le_var[0])], false, 0);
                solver.add_clause(vec![pos_lit(eq_var[0]), neg_lit(le_var[0])], false, 0);
                for k in 1..(s - 1) {
                    solver.add_clause(vec![neg_lit(eq_var[k]), pos_lit(le_var[k])], false, 0);
                    solver.add_clause(vec![neg_lit(eq_var[k]), neg_lit(le_var[k - 1])], false, 0);
                    solver.add_clause(
                        vec![
                            pos_lit(eq_var[k]),
                            neg_lit(le_var[k]),
                            pos_lit(le_var[k - 1]),
                        ],
                        false,
                        0,
                    );
                }
                let last = s - 1;
                solver.add_clause(
                    vec![neg_lit(eq_var[last]), neg_lit(le_var[last - 1])],
                    false,
                    0,
                );
                solver.add_clause(
                    vec![pos_lit(eq_var[last]), pos_lit(le_var[last - 1])],
                    false,
                    0,
                );
            }
        } else {
            // HUGE DOMAIN -> O(1) Lazy Order-Literal Variable!
            solver.int_encs.push(IntVarEnc {
                lo,
                hi,
                eq_var: Vec::new(),
                le_var: Vec::new(),
                lazy_le: Vec::new(),
            });
        }
    }

    // 2. Register constraints into LCG propagators + Difference Logic + Hall AllDifferent + Cumulative!
    for c in &model.constraints {
        match c {
            CpConstraint::DiffLe(u, v, rhs) => {
                solver.diff_edges.push((*u, *v, *rhs));
                let rid = solver.lazy_lin.len();
                solver.int_to_lin[*u].push(rid);
                solver.int_to_lin[*v].push(rid);
                solver.lazy_lin.push(LazyLinear {
                    terms: vec![(*u, 1), (*v, -1)],
                    rhs: *rhs,
                });
            }
            CpConstraint::LinearLe(terms, rhs) => {
                if terms.len() == 2 && terms[0].1 == 1 && terms[1].1 == -1 {
                    solver.diff_edges.push((terms[0].0, terms[1].0, *rhs));
                } else if terms.len() == 2 && terms[0].1 == -1 && terms[1].1 == 1 {
                    solver.diff_edges.push((terms[1].0, terms[0].0, *rhs));
                }
                let rid = solver.lazy_lin.len();
                for &(iv, _) in terms {
                    solver.int_to_lin[iv].push(rid);
                }
                solver.lazy_lin.push(LazyLinear {
                    terms: terms.clone(),
                    rhs: *rhs,
                });
            }
            CpConstraint::Ne(a, b) => {
                if !solver.int_encs[*a].eq_var.is_empty() && !solver.int_encs[*b].eq_var.is_empty()
                {
                    let lo = solver.int_encs[*a].lo.max(solver.int_encs[*b].lo);
                    let hi = solver.int_encs[*a].hi.min(solver.int_encs[*b].hi);
                    for v in lo..=hi {
                        let la = solver.int_encs[*a].eq_var[(v - solver.int_encs[*a].lo) as usize];
                        let lb = solver.int_encs[*b].eq_var[(v - solver.int_encs[*b].lo) as usize];
                        solver.add_clause(vec![neg_lit(la), neg_lit(lb)], false, 0);
                    }
                } else {
                    solver.all_diffs.push(vec![*a, *b]);
                }
            }
            CpConstraint::AllDifferent(vars) => {
                solver.all_diffs.push(vars.clone());
                if vars.iter().all(|&v| !solver.int_encs[v].eq_var.is_empty()) {
                    encode_all_different(&mut solver, vars);
                }
            }
            CpConstraint::Cumulative {
                starts,
                durs,
                dems,
                cap,
            } => {
                solver.cumulatives.push(CumulativeConstraint {
                    starts: starts.clone(),
                    durs: durs.clone(),
                    dems: dems.clone(),
                    cap: *cap,
                });
            }
            CpConstraint::Disjunctive { starts, durs } => {
                let k = starts.len();
                solver.cumulatives.push(CumulativeConstraint {
                    starts: starts.clone(),
                    durs: durs.clone(),
                    dems: vec![1; k],
                    cap: 1,
                });
            }
            CpConstraint::BoolClause(pos, neg) => {
                let mut lits = Vec::with_capacity(pos.len() + neg.len());
                for &p in pos {
                    if let Some(l) = solver.ensure_ge_lit(p, 1) {
                        lits.push(l);
                    }
                }
                for &q in neg {
                    if let Some(l) = solver.ensure_le_lit(q, 0) {
                        lits.push(l);
                    }
                }
                if !lits.is_empty() {
                    solver.add_clause(lits, false, 0);
                }
            }
            CpConstraint::ReifLinearLe(b, terms, rhs) => {
                solver.reif_lin.push(ReifLinear {
                    b_var: *b,
                    terms: terms.clone(),
                    rhs: *rhs,
                });
            }
            CpConstraint::Circuit(succ) => {
                let base = succ
                    .iter()
                    .map(|&v| solver.int_encs[v].lo)
                    .min()
                    .unwrap_or(1);
                solver.all_diffs.push(succ.clone());
                if succ.iter().all(|&v| !solver.int_encs[v].eq_var.is_empty()) {
                    encode_all_different(&mut solver, succ);
                }
                // Forbid self-loops `succ[i] != base + i`!
                for (i, &sv) in succ.iter().enumerate() {
                    let self_val = base + i as i64;
                    let enc = &solver.int_encs[sv];
                    if !enc.eq_var.is_empty() && self_val >= enc.lo && self_val <= enc.hi {
                        let ev = enc.eq_var[(self_val - enc.lo) as usize];
                        solver.add_clause(vec![neg_lit(ev)], false, 0);
                    }
                }
                solver.circuits.push((succ.clone(), base));
            }
            CpConstraint::Element(idx_v, table, res_v) => {
                let enc_i = solver.int_encs[*idx_v].clone();
                let enc_r = solver.int_encs[*res_v].clone();
                if !enc_i.eq_var.is_empty() {
                    for (k, &val) in table.iter().enumerate() {
                        let pos1 = (k + 1) as i64;
                        if pos1 < enc_i.lo || pos1 > enc_i.hi {
                            continue;
                        }
                        let idx_eq = enc_i.eq_var[(pos1 - enc_i.lo) as usize];
                        if val < enc_r.lo || val > enc_r.hi {
                            solver.add_clause(vec![neg_lit(idx_eq)], false, 0);
                        } else if !enc_r.eq_var.is_empty() {
                            let res_eq = enc_r.eq_var[(val - enc_r.lo) as usize];
                            solver.add_clause(vec![neg_lit(idx_eq), pos_lit(res_eq)], false, 0);
                        } else {
                            if let Some(le_l) = solver.ensure_le_lit(*res_v, val) {
                                solver.add_clause(vec![neg_lit(idx_eq), le_l], false, 0);
                            }
                            if let Some(ge_l) = solver.ensure_ge_lit(*res_v, val) {
                                solver.add_clause(vec![neg_lit(idx_eq), ge_l], false, 0);
                            }
                        }
                    }
                }
            }
            CpConstraint::VarElement(idx_v, var_arr, res_v) => {
                let enc_i = solver.int_encs[*idx_v].clone();
                if !enc_i.eq_var.is_empty() {
                    for (k, &av) in var_arr.iter().enumerate() {
                        let pos1 = (k + 1) as i64;
                        if pos1 < enc_i.lo || pos1 > enc_i.hi {
                            continue;
                        }
                        let idx_eq = enc_i.eq_var[(pos1 - enc_i.lo) as usize];
                        let enc_a = solver.int_encs[av].clone();
                        let enc_r = solver.int_encs[*res_v].clone();
                        if !enc_a.eq_var.is_empty() && !enc_r.eq_var.is_empty() {
                            let lo = enc_a.lo.min(enc_r.lo);
                            let hi = enc_a.hi.max(enc_r.hi);
                            for v in lo..=hi {
                                let in_a = v >= enc_a.lo && v <= enc_a.hi;
                                let in_r = v >= enc_r.lo && v <= enc_r.hi;
                                match (in_a, in_r) {
                                    (true, true) => {
                                        let la = enc_a.eq_var[(v - enc_a.lo) as usize];
                                        let lr = enc_r.eq_var[(v - enc_r.lo) as usize];
                                        solver.add_clause(
                                            vec![neg_lit(idx_eq), neg_lit(la), pos_lit(lr)],
                                            false,
                                            0,
                                        );
                                        solver.add_clause(
                                            vec![neg_lit(idx_eq), pos_lit(la), neg_lit(lr)],
                                            false,
                                            0,
                                        );
                                    }
                                    (true, false) => {
                                        let la = enc_a.eq_var[(v - enc_a.lo) as usize];
                                        solver.add_clause(
                                            vec![neg_lit(idx_eq), neg_lit(la)],
                                            false,
                                            0,
                                        );
                                    }
                                    (false, true) => {
                                        let lr = enc_r.eq_var[(v - enc_r.lo) as usize];
                                        solver.add_clause(
                                            vec![neg_lit(idx_eq), neg_lit(lr)],
                                            false,
                                            0,
                                        );
                                    }
                                    (false, false) => {}
                                }
                            }
                        }
                    }
                }
            }
            CpConstraint::Table(vars, tuples) => {
                let mut t_lits = Vec::with_capacity(tuples.len());
                for row in tuples {
                    if row.len() != vars.len() {
                        continue;
                    }
                    let valid_row = vars.iter().zip(row).all(|(&v, &val)| {
                        val >= solver.int_encs[v].lo && val <= solver.int_encs[v].hi
                    });
                    if !valid_row {
                        continue;
                    }
                    let tv = solver.new_var(None);
                    t_lits.push(pos_lit(tv));
                    for (&v, &val) in vars.iter().zip(row) {
                        let enc = &solver.int_encs[v];
                        if !enc.eq_var.is_empty() {
                            let eq_v = enc.eq_var[(val - enc.lo) as usize];
                            solver.add_clause(vec![neg_lit(tv), pos_lit(eq_v)], false, 0);
                        } else {
                            if let Some(le_l) = solver.ensure_le_lit(v, val) {
                                solver.add_clause(vec![neg_lit(tv), le_l], false, 0);
                            }
                            if let Some(ge_l) = solver.ensure_ge_lit(v, val) {
                                solver.add_clause(vec![neg_lit(tv), ge_l], false, 0);
                            }
                        }
                    }
                }
                if t_lits.is_empty() {
                    solver.unsat_at_root = true;
                } else {
                    solver.add_clause(t_lits, false, 0);
                }
            }
            CpConstraint::IntTimes(a, b, res) => {
                let ea = solver.int_encs[*a].clone();
                let eb = solver.int_encs[*b].clone();
                let er = solver.int_encs[*res].clone();
                if !ea.eq_var.is_empty()
                    && !eb.eq_var.is_empty()
                    && ea.eq_var.len() * eb.eq_var.len() <= 4_096
                {
                    for va in ea.lo..=ea.hi {
                        let la = ea.eq_var[(va - ea.lo) as usize];
                        for vb in eb.lo..=eb.hi {
                            let lb = eb.eq_var[(vb - eb.lo) as usize];
                            let prod = va.saturating_mul(vb);
                            if prod < er.lo || prod > er.hi {
                                solver.add_clause(vec![neg_lit(la), neg_lit(lb)], false, 0);
                            } else if !er.eq_var.is_empty() {
                                let lr = er.eq_var[(prod - er.lo) as usize];
                                solver.add_clause(
                                    vec![neg_lit(la), neg_lit(lb), pos_lit(lr)],
                                    false,
                                    0,
                                );
                            } else {
                                if let Some(le_l) = solver.ensure_le_lit(*res, prod) {
                                    solver.add_clause(
                                        vec![neg_lit(la), neg_lit(lb), le_l],
                                        false,
                                        0,
                                    );
                                }
                                if let Some(ge_l) = solver.ensure_ge_lit(*res, prod) {
                                    solver.add_clause(
                                        vec![neg_lit(la), neg_lit(lb), ge_l],
                                        false,
                                        0,
                                    );
                                }
                            }
                        }
                    }
                }
            }
            CpConstraint::SetIn(v, allowed) => {
                let enc = solver.int_encs[*v].clone();
                if !enc.eq_var.is_empty() {
                    let mut clause = Vec::new();
                    for &val in allowed {
                        if val >= enc.lo && val <= enc.hi {
                            clause.push(pos_lit(enc.eq_var[(val - enc.lo) as usize]));
                        }
                    }
                    if clause.is_empty() {
                        solver.unsat_at_root = true;
                    } else {
                        solver.add_clause(clause, false, 0);
                    }
                }
            }
            CpConstraint::Diffn { x, y, dx, dy } => {
                let k = x.len().min(y.len()).min(dx.len()).min(dy.len());
                for i in 0..k {
                    for j in (i + 1)..k {
                        let b_l = solver.new_var(None);
                        let b_r = solver.new_var(None);
                        let b_b = solver.new_var(None);
                        let b_a = solver.new_var(None);
                        solver.add_clause(
                            vec![pos_lit(b_l), pos_lit(b_r), pos_lit(b_b), pos_lit(b_a)],
                            false,
                            0,
                        );
                        let add_dir =
                            |slv: &mut CdclSolver, b_var: usize, u: usize, v: usize, dur: i64| {
                                let max_gap =
                                    (slv.int_encs[u].hi - slv.int_encs[v].lo + dur).max(0);
                                if max_gap == 0 {
                                    return;
                                }
                                let bi = slv.int_encs.len();
                                let b_not = slv.new_var(Some(bi));
                                slv.add_clause(vec![pos_lit(b_var), pos_lit(b_not)], false, 0);
                                slv.add_clause(vec![neg_lit(b_var), neg_lit(b_not)], false, 0);
                                slv.int_encs.push(IntVarEnc {
                                    lo: 0,
                                    hi: 1,
                                    eq_var: Vec::new(),
                                    le_var: vec![b_not],
                                    lazy_le: Vec::new(),
                                });
                                slv.int_to_lin.push(Vec::new());
                                let rid = slv.lazy_lin.len();
                                for &iv in &[u, v, bi] {
                                    slv.int_to_lin[iv].push(rid);
                                }
                                slv.lazy_lin.push(LazyLinear {
                                    terms: vec![(u, 1), (v, -1), (bi, max_gap)],
                                    rhs: max_gap - dur,
                                });
                            };
                        add_dir(&mut solver, b_l, x[i], x[j], dx[i]);
                        add_dir(&mut solver, b_r, x[j], x[i], dx[j]);
                        add_dir(&mut solver, b_b, y[i], y[j], dy[i]);
                        add_dir(&mut solver, b_a, y[j], y[i], dy[j]);
                    }
                }
            }
            CpConstraint::LexLessEq(xs, ys) => {
                let k = xs.len().min(ys.len());
                let mut prev_eq: Option<usize> = None;
                for idx in 0..k {
                    let (xv, yv) = (xs[idx], ys[idx]);
                    let enc_x = solver.int_encs[xv].clone();
                    let enc_y = solver.int_encs[yv].clone();
                    if !enc_x.eq_var.is_empty() && !enc_y.eq_var.is_empty() {
                        let cur_eq = if idx + 1 < k {
                            Some(solver.new_var(None))
                        } else {
                            None
                        };
                        for vx in enc_x.lo..=enc_x.hi {
                            let ex = enc_x.eq_var[(vx - enc_x.lo) as usize];
                            for vy in enc_y.lo..=enc_y.hi {
                                let ey = enc_y.eq_var[(vy - enc_y.lo) as usize];
                                if vx > vy {
                                    let mut cl = vec![neg_lit(ex), neg_lit(ey)];
                                    if let Some(pe) = prev_eq {
                                        cl.push(neg_lit(pe));
                                    }
                                    solver.add_clause(cl, false, 0);
                                } else if let Some(ce) = cur_eq {
                                    if vx == vy {
                                        let mut cl = vec![neg_lit(ex), neg_lit(ey), pos_lit(ce)];
                                        if let Some(pe) = prev_eq {
                                            cl.push(neg_lit(pe));
                                        }
                                        solver.add_clause(cl, false, 0);
                                    } else {
                                        solver.add_clause(
                                            vec![neg_lit(ex), neg_lit(ey), neg_lit(ce)],
                                            false,
                                            0,
                                        );
                                    }
                                }
                            }
                        }
                        if let (Some(pe), Some(ce)) = (prev_eq, cur_eq) {
                            solver.add_clause(vec![neg_lit(ce), pos_lit(pe)], false, 0);
                        }
                        prev_eq = cur_eq;
                    }
                }
            }
            CpConstraint::CountEq(xs, target, res_v) => {
                let mut sum_terms: Vec<(usize, i64)> = Vec::with_capacity(xs.len() + 1);
                for &xv in xs {
                    let enc = solver.int_encs[xv].clone();
                    if *target < enc.lo || *target > enc.hi {
                        continue;
                    }
                    let eq_lit_v = if !enc.eq_var.is_empty() {
                        enc.eq_var[(*target - enc.lo) as usize]
                    } else {
                        let b = solver.new_var(None);
                        if let (Some(le_t), Some(le_tm1)) = (
                            solver.ensure_le_lit(xv, *target),
                            solver.ensure_le_lit(xv, *target - 1),
                        ) {
                            solver.add_clause(vec![neg_lit(b), le_t], false, 0);
                            solver.add_clause(vec![neg_lit(b), le_tm1 ^ 1], false, 0);
                            solver.add_clause(vec![pos_lit(b), le_t ^ 1, le_tm1], false, 0);
                        }
                        b
                    };
                    let bi = solver.int_encs.len();
                    let b_not = solver.new_var(Some(bi));
                    solver.add_clause(vec![pos_lit(eq_lit_v), pos_lit(b_not)], false, 0);
                    solver.add_clause(vec![neg_lit(eq_lit_v), neg_lit(b_not)], false, 0);
                    solver.int_encs.push(IntVarEnc {
                        lo: 0,
                        hi: 1,
                        eq_var: Vec::new(),
                        le_var: vec![b_not],
                        lazy_le: Vec::new(),
                    });
                    solver.int_to_lin.push(Vec::new());
                    sum_terms.push((bi, 1));
                }
                let mut pos_t = sum_terms.clone();
                pos_t.push((*res_v, -1));
                let mut neg_t: Vec<(usize, i64)> =
                    sum_terms.into_iter().map(|(v, a)| (v, -a)).collect();
                neg_t.push((*res_v, 1));
                for terms in [pos_t, neg_t] {
                    let rid = solver.lazy_lin.len();
                    for &(iv, _) in &terms {
                        solver.int_to_lin[iv].push(rid);
                    }
                    solver.lazy_lin.push(LazyLinear { terms, rhs: 0 });
                }
            }
            CpConstraint::Regular {
                vars,
                states,
                symbols,
                transitions,
                init,
                accept,
            } => {
                // Exact Layered DFA Network Encoding (`fzn_regular`, Pesant 2004):
                // `st_var[t][q]` (0-based `q in 0..states`) is true iff automaton is in state `q+1` at step `t`!
                let len = vars.len();
                let q_n = *states;
                let s_n = *symbols;
                if q_n == 0 || s_n == 0 || *init == 0 || *init > q_n {
                    solver.unsat_at_root = true;
                } else {
                    let mut st_var: Vec<Vec<usize>> = Vec::with_capacity(len + 1);
                    for _t in 0..=len {
                        let row: Vec<usize> = (0..q_n).map(|_| solver.new_var(None)).collect();
                        // Exactly one state active at step `t`!
                        solver.add_clause(row.iter().map(|&v| pos_lit(v)).collect(), false, 0);
                        for a in 0..q_n {
                            for b in (a + 1)..q_n {
                                solver.add_clause(vec![neg_lit(row[a]), neg_lit(row[b])], false, 0);
                            }
                        }
                        st_var.push(row);
                    }
                    // Initial state at `t = 0`:
                    solver.add_clause(vec![pos_lit(st_var[0][*init - 1])], false, 0);
                    // Accepting states at `t = len`:
                    let acc_lits: Vec<u32> = accept
                        .iter()
                        .filter(|&&q| q >= 1 && q <= q_n)
                        .map(|&q| pos_lit(st_var[len][q - 1]))
                        .collect();
                    if acc_lits.is_empty() {
                        solver.unsat_at_root = true;
                    } else {
                        solver.add_clause(acc_lits, false, 0);
                    }
                    // Transition clauses at every step `t`: `st[t][q] && vars[t] == s+1 => st[t+1][nxt-1]` (or forbid dead!)
                    for (t, &xv) in vars.iter().enumerate() {
                        let enc = solver.int_encs[xv].clone();
                        if enc.eq_var.is_empty() {
                            continue;
                        }
                        // Forbid symbols outside `1..=s_n`
                        for val in enc.lo..=enc.hi {
                            if val < 1 || val > s_n as i64 {
                                let ev = enc.eq_var[(val - enc.lo) as usize];
                                solver.add_clause(vec![neg_lit(ev)], false, 0);
                            }
                        }
                        for q in 0..q_n {
                            for sym in 0..s_n {
                                let val = (sym + 1) as i64;
                                if val < enc.lo || val > enc.hi {
                                    continue;
                                }
                                let ev = enc.eq_var[(val - enc.lo) as usize];
                                let nxt = transitions.get(q * s_n + sym).copied().unwrap_or(0);
                                if nxt == 0 || nxt > q_n {
                                    solver.add_clause(
                                        vec![neg_lit(st_var[t][q]), neg_lit(ev)],
                                        false,
                                        0,
                                    );
                                } else {
                                    solver.add_clause(
                                        vec![
                                            neg_lit(st_var[t][q]),
                                            neg_lit(ev),
                                            pos_lit(st_var[t + 1][nxt - 1]),
                                        ],
                                        false,
                                        0,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // Embedded CP-SAT Dual Simplex LP Theory Propagator (`LinearLpTheory` cross-fertilization!):
    // Whenever the CP model has `>= 2` linear rows over original variables (`<= 512` vars & rows),
    // wire `solver.lp_relax` (Dense `<= 128` / Sparse `129..=512`) so CDCL automatically extracts
    // Farkas 1-UIP & reduced-cost explanations!
    let n_all_int = solver.int_encs.len();
    if n_all_int <= 512 && solver.lazy_lin.len() >= 2 && solver.lazy_lin.len() <= 512 {
        let mut c_lp = vec![0.0f64; n_all_int];
        let mut c0_lp = 0.0f64;
        match &model.objective {
            CpObjective::Satisfy => {}
            CpObjective::MinimizeVar(v) => c_lp[*v] = 1.0,
            CpObjective::MaximizeVar(v) => c_lp[*v] = -1.0,
            CpObjective::MinimizeLinear(terms, c0) => {
                c0_lp = *c0 as f64;
                for &(j, a) in terms {
                    c_lp[j] += a as f64;
                }
            }
        }
        let m_lp = solver.lazy_lin.len();
        let mut triplets = Vec::new();
        let lc_lp = vec![f64::NEG_INFINITY; m_lp];
        let mut uc_lp = Vec::with_capacity(m_lp);
        for (ri, lin) in solver.lazy_lin.iter().enumerate() {
            for &(j, a) in &lin.terms {
                triplets.push((ri, j, a as f64));
            }
            uc_lp.push(lin.rhs as f64);
        }
        let lx_lp: Vec<f64> = solver.int_encs.iter().map(|e| e.lo as f64).collect();
        let ux_lp: Vec<f64> = solver.int_encs.iter().map(|e| e.hi as f64).collect();
        solver.lp_relax = Some(super::lp::LinearProgram::from_triplets(
            n_all_int,
            m_lp,
            c0_lp,
            c_lp,
            lx_lp,
            ux_lp,
            lc_lp,
            uc_lp,
            vec![true; n_all_int],
            Vec::new(),
            triplets,
        ));
    }

    // Trigger initial root propagation of lazy linear rows!
    for iv in 0..n {
        if !solver.int_to_lin[iv].is_empty() && solver.propagate_lazy_linear(iv).is_some() {
            solver.unsat_at_root = true;
            break;
        }
    }

    let eval_obj = |vals: &[i64]| -> Option<i64> {
        match &model.objective {
            CpObjective::Satisfy => None,
            CpObjective::MinimizeVar(v) => Some(vals[*v]),
            CpObjective::MaximizeVar(v) => Some(vals[*v]),
            CpObjective::MinimizeLinear(terms, c0) => {
                Some(*c0 + terms.iter().map(|&(j, a)| a * vals[j]).sum::<i64>())
            }
        }
    };

    if diversify_phase {
        for (i, p) in solver.saved_phase.iter_mut().enumerate() {
            *p = if (i & 1) == 0 { TRUE } else { FALSE };
        }
    }
    // Snapshot deterministic static variable count BEFORE search allocates lazy literals!
    solver.static_vars = solver.n_vars;
    let mut best_vals: Option<Vec<i64>> = None;
    let mut best_obj: Option<i64> = None;
    let mut proven = false;
    let mut obj_lin_slot: Option<usize> = None;

    loop {
        match solver.solve_with_bus(deadline, shared_bus) {
            Some(true) => {
                let mut vals = solver.decode_i64();
                vals.truncate(n);
                if !model.accepts(&vals) {
                    // A faulty decoding or an incomplete propagation cannot
                    // justify a cutoff or an infeasibility claim.
                    break;
                }
                let obj = eval_obj(&vals);
                // Happens-Before Invariant for Concurrent Clause Sharing:
                // Publish EVERY improving incumbent to `shared_bus` BEFORE tightening the internal
                // cutoff `obj <= cur - 1` and learning cutoff-conditioned clauses! That guarantees
                // `bus` ALWAYS already holds `<= cur` before any peer can import a clause derived
                // from `obj <= cur - 1`!
                if let (Some(bus), Some(o)) = (shared_bus, obj) {
                    let sign_b = if matches!(model.objective, CpObjective::MaximizeVar(_)) {
                        -1.0
                    } else {
                        1.0
                    };
                    let xf: Vec<f64> = vals.iter().map(|&v| v as f64).collect();
                    bus.publish_primal(sign_b * (o as f64), xf);
                }
                best_vals = Some(vals);
                best_obj = obj;
                solver.cancel_until(0);
                match &model.objective {
                    CpObjective::Satisfy => {
                        proven = true;
                        break;
                    }
                    CpObjective::MinimizeVar(v) => {
                        let cur = best_obj.unwrap();
                        solver.lp_obj_limit = Some(cur - 1);
                        if cur <= solver.int_encs[*v].lo {
                            proven = true;
                            break;
                        }
                        if let Some(lit) = solver.ensure_le_lit(*v, cur - 1) {
                            solver.add_clause(vec![lit], false, 0);
                        } else {
                            proven = true;
                            break;
                        }
                    }
                    CpObjective::MaximizeVar(v) => {
                        let cur = best_obj.unwrap();
                        solver.lp_obj_limit = Some(-(cur + 1));
                        if cur >= solver.int_encs[*v].hi {
                            proven = true;
                            break;
                        }
                        if let Some(lit) = solver.ensure_ge_lit(*v, cur + 1) {
                            solver.add_clause(vec![lit], false, 0);
                        } else {
                            proven = true;
                            break;
                        }
                    }
                    CpObjective::MinimizeLinear(terms, c0) => {
                        let cur = best_obj.unwrap();
                        solver.lp_obj_limit = Some(cur - 1);
                        let target_rhs = (cur - 1) - *c0;
                        if let Some(rid) = obj_lin_slot {
                            solver.lazy_lin[rid].rhs = target_rhs;
                        } else {
                            let rid = solver.lazy_lin.len();
                            for &(iv, _) in terms {
                                solver.int_to_lin[iv].push(rid);
                            }
                            solver.lazy_lin.push(LazyLinear {
                                terms: terms.clone(),
                                rhs: target_rhs,
                            });
                            obj_lin_slot = Some(rid);
                        }
                        for &(iv, _) in terms {
                            if solver.propagate_lazy_linear(iv).is_some() {
                                solver.unsat_at_root = true;
                                break;
                            }
                        }
                    }
                }
            }
            Some(false) => {
                proven = true;
                break;
            }
            None => break,
        }
    }

    let status = match (&best_vals, proven) {
        (Some(_), true) => Status::Optimal,
        (Some(_), false) => Status::Feasible,
        (None, true) => Status::Infeasible,
        (None, false) => Status::Unknown,
    };
    CpSolution {
        status,
        values: best_vals.unwrap_or_else(|| vec![0; n]),
        objective: best_obj,
        conflicts: solver.conflicts,
        sat_vars_allocated: solver.n_vars,
        drat_clauses: solver.drat_log.unwrap_or_default(),
    }
}

/// Difference inequalities are closed under componentwise min and max.
/// Starting at the box endpoints, each projection preserves all solutions.
/// A feasible endpoint therefore optimizes any single coordinate. Leave
/// mixed constraints, proof logging and large unfinished closures to LCG.
fn solve_differences(model: &CpModel, limit: Option<std::time::Duration>) -> Option<CpSolution> {
    let start = Instant::now();
    let (j, maximize) = match model.objective {
        CpObjective::MinimizeVar(j) => (j, false),
        CpObjective::MaximizeVar(j) => (j, true),
        _ => return None,
    };
    let (mut lo, mut hi) = (model.lo.clone(), model.hi.clone());
    let mut edges = Vec::new();
    for row in &model.constraints {
        match row {
            CpConstraint::DiffLe(u, v, c) => edges.push((*u, *v, i128::from(*c))),
            CpConstraint::LinearLe(t, b) if t.len() == 1 => {
                let (k, a) = t[0];
                match a {
                    1 => hi[k] = hi[k].min(*b),
                    -1 => lo[k] = lo[k].max(b.checked_neg()?),
                    _ => return None,
                }
            }
            _ => return None,
        }
    }
    let mut sol = CpSolution {
        status: Status::Infeasible,
        values: vec![],
        objective: None,
        conflicts: 0,
        sat_vars_allocated: 0,
        drat_clauses: vec![],
    };
    if lo.iter().zip(&hi).any(|(l, h)| l > h) {
        return Some(sol);
    }
    for _ in 0..=lo.len().min(64) {
        if limit.is_some_and(|d| start.elapsed() >= d) {
            return None;
        }
        let mut changed = false;
        for &(u, v, c) in &edges {
            if i128::from(lo[u]) > i128::from(hi[v]) + c {
                return Some(sol);
            }
            let upper = i128::from(hi[u]).min(i128::from(hi[v]) + c) as i64;
            let lower = i128::from(lo[v]).max(i128::from(lo[u]) - c) as i64;
            changed |= upper != hi[u] || lower != lo[v];
            hi[u] = upper;
            lo[v] = lower;
        }
        if !changed {
            break;
        }
        // A reverse-ordered chain otherwise advances only one edge per
        // sweep. Alternate direction without building adjacency lists.
        edges.reverse();
    }
    let values = if maximize { hi } else { lo };
    if !model.accepts(&values) {
        return None;
    }
    sol.status = Status::Optimal;
    sol.objective = Some(values[j]);
    sol.values = values;
    Some(sol)
}

/// 8-Thread Heterogeneous CP-SAT + Parallel CP-LNS Portfolio (`solve_cp_portfolio`, OR-Tools CP-SAT architecture)
/// coordinated over lock-free `BoundBus`:
///   - Worker 0: Exact Core CDCL + LCG (certifies global `Status::Optimal` / `Status::Infeasible`!)
///   - Workers 1..W: Parallel **CP-LNS (Large Neighborhood Search)** workers taking the best incumbent
///     from `BoundBus`, fixing 60%–75% of variables, adding strict improvement bound `obj <= best - 1`,
///     and running rapid neighborhood CDCL sub-solves sharing every improved solution back to `BoundBus`!
pub fn solve_cp_portfolio(
    model: &CpModel,
    time_limit: Option<std::time::Duration>,
    threads: usize,
) -> CpSolution {
    let start = Instant::now();
    if let Some(sol) = solve_differences(model, time_limit) {
        return sol;
    }
    let time_limit = time_limit.map(|d| d.saturating_sub(start.elapsed()));
    let n = model.lo.len();
    let max_w = std::thread::available_parallelism()
        .map_or(1, usize::from)
        .min(8);
    let workers = if threads == 0 {
        max_w
    } else {
        threads.min(max_w)
    };
    if workers <= 1 || matches!(model.objective, CpObjective::Satisfy) || n < 6 {
        return solve_cp_model(model, time_limit, false);
    }

    let deadline = time_limit.map(|d| Instant::now() + d);
    let is_max = matches!(model.objective, CpObjective::MaximizeVar(_));
    let sign = if is_max { -1.0 } else { 1.0 };
    // Relative gaps can hide many integer objective values on large domains.
    // The shared bus transports integers as f64. Fall back to i64 when this
    // representation cannot distinguish adjacent values.
    const LIMIT: i64 = (1_i64 << 53) - 1;
    let too_wide = model
        .lo
        .iter()
        .chain(&model.hi)
        .any(|v| v.unsigned_abs() > LIMIT as u64);
    let wide_obj = match &model.objective {
        CpObjective::MinimizeLinear(terms, c0) => {
            terms.iter().fold(i128::from(*c0).abs(), |acc, &(j, a)| {
                let magnitude = model.lo[j].unsigned_abs().max(model.hi[j].unsigned_abs());
                acc.saturating_add(i128::from(magnitude) * i128::from(a).abs())
            }) > i128::from(LIMIT)
        }
        _ => false,
    };
    if cfg!(target_arch = "wasm32") || too_wide || wide_obj {
        return solve_cp_model(model, time_limit, false);
    }
    let bus = super::bound_bus::BoundBus::new(0.0);
    let exact_proven = std::sync::atomic::AtomicBool::new(false);
    let exact_infeas = std::sync::atomic::AtomicBool::new(false);
    let total_conflicts = std::sync::atomic::AtomicU64::new(0);
    let total_sat = std::sync::atomic::AtomicUsize::new(0);

    crate::parallel::scope(|scope| {
        // Worker 0: Exact Core CDCL + LCG (default polarity, exports/imports binary clauses via BoundBus!).
        let bus_ref = &bus;
        let exact_proven_ref = &exact_proven;
        let exact_infeas_ref = &exact_infeas;
        let total_conflicts_ref = &total_conflicts;
        let total_sat_ref = &total_sat;
        let n_exact = if workers >= 3 { 2 } else { 1 };
        for eid in 0..n_exact {
            scope.spawn(move || {
                let sol =
                    solve_cp_model_with_bus(model, time_limit, false, Some(bus_ref), eid == 1);
                total_conflicts_ref.fetch_add(sol.conflicts, std::sync::atomic::Ordering::Relaxed);
                if eid == 0 {
                    total_sat_ref
                        .store(sol.sat_vars_allocated, std::sync::atomic::Ordering::Relaxed);
                }
                if let Some(obj) = sol.objective {
                    let xf: Vec<f64> = sol.values.iter().map(|&v| v as f64).collect();
                    bus_ref.publish_primal(sign * (obj as f64), xf);
                    if sol.status == Status::Optimal {
                        // Use global best `ub_min` (never a peer's stale `obj`) as proven dual!
                        let (ub_g, _, _, _) = bus_ref.snapshot();
                        if ub_g.is_finite() {
                            bus_ref.publish_dual(ub_g);
                        }
                        exact_proven_ref.store(true, std::sync::atomic::Ordering::Release);
                        bus_ref.stop();
                    }
                } else if sol.status == Status::Infeasible {
                    exact_infeas_ref.store(true, std::sync::atomic::Ordering::Release);
                    bus_ref.stop();
                }
            });
        }

        // Workers n_exact..workers: Galloping Exponential Core-Guided Lower-Bound Certifier
        // (O(log(OPT - L0)) arbitrary-range UNSAT certification for MinimizeVar & MinimizeLinear!) + CP-LNS!
        let has_core_w = workers >= 3
            && matches!(
                model.objective,
                CpObjective::MinimizeVar(_) | CpObjective::MinimizeLinear(..)
            );
        if has_core_w {
            scope.spawn(move || {
                let (lo0, hi0) = match &model.objective {
                    CpObjective::MinimizeVar(obj_v) => (model.lo[*obj_v], model.hi[*obj_v]),
                    CpObjective::MinimizeLinear(terms, c0) => {
                        let mut l = *c0;
                        let mut h = *c0;
                        for &(j, a) in terms {
                            if a >= 0 {
                                l = l.saturating_add(a.saturating_mul(model.lo[j]));
                                h = h.saturating_add(a.saturating_mul(model.hi[j]));
                            } else {
                                l = l.saturating_add(a.saturating_mul(model.hi[j]));
                                h = h.saturating_add(a.saturating_mul(model.lo[j]));
                            }
                        }
                        (l, h)
                    }
                    _ => return,
                };
                if lo0 > hi0 {
                    return;
                }
                let eval_obj = |vals: &[i64]| -> i64 {
                    match &model.objective {
                        CpObjective::MinimizeVar(obj_v) => vals[*obj_v],
                        CpObjective::MinimizeLinear(terms, c0) => {
                            terms.iter().fold(*c0, |acc, &(j, a)| {
                                acc.saturating_add(a.saturating_mul(vals[j]))
                            })
                        }
                        _ => 0,
                    }
                };
                let mut lb = lo0;
                let mut step = 1i64;
                while lb <= hi0
                    && !bus_ref.is_stopped()
                    && deadline.is_none_or(|d| Instant::now() < d)
                {
                    let (ub_cur, _, _, _) = bus_ref.snapshot();
                    if ub_cur.is_finite() && (lb as f64) >= ub_cur - 1e-6 {
                        bus_ref.publish_dual(lb as f64);
                        bus_ref.stop();
                        break;
                    }
                    let hi_eff = if ub_cur.is_finite() {
                        (ub_cur.floor() as i64 - 1).min(hi0)
                    } else {
                        hi0
                    };
                    if lb > hi_eff {
                        bus_ref.publish_dual(lb as f64);
                        bus_ref.stop();
                        break;
                    }
                    let half = lb + (hi_eff - lb) / 2;
                    let probe_val = lb.saturating_add(step - 1).min(half).max(lb);
                    let mut probe = model.clone();
                    match &model.objective {
                        CpObjective::MinimizeVar(obj_v) => {
                            probe.hi[*obj_v] = probe_val;
                        }
                        CpObjective::MinimizeLinear(terms, c0) => {
                            probe
                                .constraints
                                .push(CpConstraint::LinearLe(terms.clone(), probe_val - *c0));
                        }
                        _ => break,
                    }
                    probe.objective = CpObjective::Satisfy;
                    let slice = deadline.map_or(std::time::Duration::from_millis(80), |d| {
                        d.saturating_duration_since(Instant::now())
                            .min(std::time::Duration::from_millis(80))
                    });
                    if slice.is_zero() {
                        break;
                    }
                    // IMPORTANT: pass `None` for `shared_bus` because `&probe` has a tightened
                    // conditional bound (`obj <= probe_val`), so its learned clauses are NOT
                    // globally unconditional and must NEVER pollute peer workers' clause bus!
                    let sol = solve_cp_model_with_bus(&probe, Some(slice), false, None, true);
                    total_conflicts_ref
                        .fetch_add(sol.conflicts, std::sync::atomic::Ordering::Relaxed);
                    match sol.status {
                        Status::Infeasible => {
                            lb = probe_val + 1;
                            bus_ref.publish_dual(lb as f64);
                            if let CpObjective::MinimizeVar(obj_v) = model.objective {
                                bus_ref.publish_var_bound(obj_v, true, lb);
                            }
                            step = step.saturating_mul(2).min(1 << 20);
                        }
                        Status::Optimal | Status::Feasible => {
                            let real_obj = eval_obj(&sol.values);
                            let xf: Vec<f64> = sol.values.iter().map(|&v| v as f64).collect();
                            bus_ref.publish_primal(real_obj as f64, xf);
                            if real_obj <= lb {
                                bus_ref.publish_dual(lb as f64);
                                bus_ref.stop();
                                break;
                            }
                            step = 1;
                        }
                        Status::Unknown | Status::Unbounded => {
                            if step > 1 {
                                step = (step / 2).max(1);
                            } else {
                                break;
                            }
                        }
                    }
                }
            });
        }

        // Parallel CP-LNS Neighborhood Workers!
        let lns_start = n_exact + usize::from(has_core_w);
        for wid in lns_start..workers {
            scope.spawn(move || {
                let mut rng = Rng(0x9e37_79b9_7f4a_7c15u64 ^ ((wid as u64) << 17));
                let mut round = 0usize;
                while !bus_ref.is_stopped() && deadline.is_none_or(|d| Instant::now() < d) {
                    round += 1;
                    let (ub_min, _, inc_opt, _) = bus_ref.snapshot();
                    let Some(inc_f) = inc_opt else {
                        std::thread::sleep(std::time::Duration::from_millis(5));
                        continue;
                    };
                    let mut sub = model.clone();
                    // Fix 55%..75% of variables randomly (alternating block-ruin & uniform-ruin)!
                    let free_pct = 25 + ((wid * 7 + round * 5) % 25);
                    let use_block = (round + wid).is_multiple_of(2);
                    let blk_len = (n * free_pct / 100).max(2);
                    let blk_start = rng.index(n);
                    for (j, &vf) in inc_f.iter().enumerate().take(n) {
                        let is_free = if use_block {
                            let d = (j + n - blk_start) % n;
                            d < blk_len
                        } else {
                            rng.index(100) < free_pct
                        };
                        if !is_free {
                            let iv = vf.round() as i64;
                            sub.lo[j] = iv;
                            sub.hi[j] = iv;
                        }
                    }
                    // Pull any globally tightened bounds shared by peer workers over `BoundBus` 3.0!
                    let (shared_bnds, _) = bus_ref.read_var_bounds(0);
                    for (vj, is_lo, val) in shared_bnds {
                        if vj < n {
                            if is_lo {
                                sub.lo[vj] = sub.lo[vj].max(val);
                            } else {
                                sub.hi[vj] = sub.hi[vj].min(val);
                            }
                        }
                    }
                    // Enforce strict improvement over current global best `ub_min`!
                    let best_orig = (sign * ub_min).round() as i64;
                    match &model.objective {
                        CpObjective::MinimizeVar(v) => {
                            let lim = best_orig - 1;
                            bus_ref.publish_var_bound(*v, false, lim);
                            sub.hi[*v] = sub.hi[*v].min(lim);
                            if sub.lo[*v] > sub.hi[*v] {
                                break;
                            }
                        }
                        CpObjective::MaximizeVar(v) => {
                            let lim = best_orig + 1;
                            bus_ref.publish_var_bound(*v, true, lim);
                            sub.lo[*v] = sub.lo[*v].max(lim);
                            if sub.lo[*v] > sub.hi[*v] {
                                break;
                            }
                        }
                        CpObjective::MinimizeLinear(terms, c0) => {
                            sub.constraints
                                .push(CpConstraint::LinearLe(terms.clone(), (best_orig - 1) - *c0));
                        }
                        CpObjective::Satisfy => break,
                    }
                    let slice_dur = deadline.map_or(std::time::Duration::from_millis(60), |d| {
                        d.saturating_duration_since(Instant::now())
                            .min(std::time::Duration::from_millis(60))
                    });
                    if slice_dur.is_zero() {
                        break;
                    }
                    let s = solve_cp_model(&sub, Some(slice_dur), false);
                    total_conflicts_ref
                        .fetch_add(s.conflicts, std::sync::atomic::Ordering::Relaxed);
                    if matches!(s.status, Status::Optimal | Status::Feasible)
                        && let Some(obj) = s.objective
                    {
                        let xf: Vec<f64> = s.values.iter().map(|&v| v as f64).collect();
                        bus_ref.publish_primal(sign * (obj as f64), xf);
                    }
                }
            });
        }
    });

    let (ub_min, _, inc_opt, _) = bus.snapshot();
    let conflicts = total_conflicts.load(std::sync::atomic::Ordering::Relaxed);
    let sat_vars = total_sat.load(std::sync::atomic::Ordering::Relaxed);
    if exact_infeas.load(std::sync::atomic::Ordering::Acquire) && inc_opt.is_none() {
        return CpSolution {
            status: Status::Infeasible,
            values: vec![0; n],
            objective: None,
            conflicts,
            sat_vars_allocated: sat_vars,
            drat_clauses: Vec::new(),
        };
    }
    if let Some(inc_f) = inc_opt {
        let vals: Vec<i64> = inc_f.into_iter().map(|v| v.round() as i64).collect();
        let obj = (sign * ub_min).round() as i64;
        let status = if exact_proven.load(std::sync::atomic::Ordering::Acquire) || bus.is_closed() {
            Status::Optimal
        } else {
            Status::Feasible
        };
        CpSolution {
            status,
            values: vals,
            objective: Some(obj),
            conflicts,
            sat_vars_allocated: sat_vars,
            drat_clauses: Vec::new(),
        }
    } else {
        CpSolution {
            status: Status::Unknown,
            values: vec![0; n],
            objective: None,
            conflicts,
            sat_vars_allocated: sat_vars,
            drat_clauses: Vec::new(),
        }
    }
}

/// Signed, one-based CNF interface for projected binary MILPs. Interruption
/// is distinct from an exhausted search. The caller validates any lift.
pub(super) fn projected_cnf(
    n: usize,
    clauses: &[Vec<i32>],
    deadline: Instant,
) -> Option<Option<Vec<bool>>> {
    let mut solver = CdclSolver::new();
    for _ in 0..n {
        solver.new_var(None);
    }
    for c in clauses {
        let mut lits = Vec::with_capacity(c.len());
        for &l in c {
            let j = (l.unsigned_abs() as usize).checked_sub(1)?;
            if j >= n {
                return None;
            }
            lits.push(if l > 0 { pos_lit(j) } else { neg_lit(j) });
        }
        solver.add_clause(lits, false, 0);
    }
    let sat = solver.solve(Some(deadline))?;
    Some(sat.then(|| solver.assigns.iter().map(|&v| v == TRUE).collect()))
}
