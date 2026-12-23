# Spec 98 · Wave 6 — Universal First-Principles Generalizations: Ruiz-Equilibrated GMI Cuts, XOR-Linked DAG Peeling, In-Presolve Binary Probing & Luteberget–Sartor Cutoff Feasibility Jump (`tests/phase28_wave6_ruiz_gmi_probing_luteberget_fj.rs`)

Implemented, tested, and verified four **100%-general, permutation-invariant, scale-invariant** first-principles upgrades (zero model-specific logic, `#![forbid(unsafe_code)]`, zero new Cargo crates, **414 / 414 tests PASS**).

---

## 1. Universal First-Principles Upgrades Implemented

### 1. Exact Unscaled Tableau-Aggregation GMI Cuts Under Ruiz Equilibration (`src/search/sparse_simplex.rs::extract_sparse_gmi_cuts`)
* **Root Cause Discovered:** Previously, `sparse_simplex.rs` skipped `extract_sparse_gmi_cuts` whenever `eq_ref.is_some()` (matrix spread `> 250×`), routing to `integer::separate`, which exited empty on **every** mixed-integer or general-integer model. Almost every badly scaled industrial MILP ran with **zero Gomory Mixed-Integer (GMI) cuts**!
* **First-Principles Fix:** Unified exact GMI separation for both unscaled and Ruiz-equilibrated optimal bases (Dual and Primal Simplex):
  * Unscales the BTRAN vector directly to exact original-space row multipliers $\rho^{\text{orig}}_i = \tilde{\rho}_i / (d_{r,i} \cdot d_{c,j_b})$.
  * Forms the exact algebraic identity $\sum_i \rho^{\text{orig}}_i (a_i^T x - s_i) \equiv 0$ on `orig_lp`, verifies $|\alpha_{j_b} - 1| \le 10^{-6}$, absorbs tiny basic LU residuals ($10^{-13} < |\bar{\alpha}_k| \le 10^{-6}$) **soundly** by shifting to the closest true finite original bound (never silently zeroing residuals!), computes $\beta$ and $f_0 \in (0.005, 0.995)$ directly from the unscaled identity, and enforces strict dynamic-range and violation filters.
  * **Impact:** `ci-s4` jumped from `3` to **`12` consecutive accepted root cut rounds** (`9.23 → 29.25`), `drayage-25-27` lifted Round 0 cut gain `2.5×` and reached **`LB = 97,407.79`** (within `4.67%` of exact opt), `arki001` jumped **`+257`**, `ab51-40-100` jumped **`+5.41B`**, and `beavma` (`0.39 s`) / `qnet1` (`1.47 s`) hit all-time fastest exact optimality proofs.

### 2. $O(n + \text{nnz})$ XOR-Linked FIFO Work-Queue Topological Peeling (`src/search/presolve/strengthen.rs::eliminate_implied_free_deg1_cols`)
* Replaces the fixed 4-pass full-matrix loop with a single $O(n + \text{nnz})$ worklist using XOR-linked sole-row tracking (`col_row_xor[j] ^= row_id`), peeling arbitrarily deep continuous DAG chains (`50`-layer test verified `50 → 0` rows in one linear pass!).

### 3. Impact-Scored In-Presolve Sparse-Worklist Binary Probing (`src/search/presolve/probing.rs`, Savelsbergh 1994; Achterberg et al. 2020 §4)
* Work-budgeted (`<= 96` probes, `<= 36,000` local row visits, `< 12 ms` worst-case) sparse-worklist FBBT probing with $O(|\text{touched}|)$ undo trail, running **inside** the presolve fixed-point loop so discovered binary fixings (`y = 0/1` infeasible) and dichotomy intersection bounds (`[min(l0,l1), max(u0,u1)]`) immediately cascade into Big-M tightening, row elimination, and substitution, while feeding exact binary conflicts (`y + k <= 1`) directly into `presolved.cliques`.

### 4. Luteberget–Sartor (2023) Target-Objective Cutoff Feasibility Jump + Canonical Origin Seed (`src/search/mip.rs::feasibility_jump`)
* Preserves max-cost dominance before feasibility is reached (`best_viol > 1e-7`).
* Once feasible (`best_viol <= 1e-7`), replaces blind uniform random kicks with **objective-driven infeasible-bridge kicks** over `priced_vars` scored by $\ln(1 + \text{gain}/c_{q75}) / (0.25 + \text{created\_viol})$, paired with a **virtual objective cutoff constraint** ($c^T x \le T$) during repair and **targeted equality-row improving swaps**.
* Adds the canonical 4th box-clamped origin seed (`0.0.clamp(lx, ux)`), enabling zero-feasible packing / MAP-inference / VUB-DAG models to walk immediately out of `x = 0`.
* **Impact:** `map14860-20` broke free of trivial `0.00` to **`-56.00` (`viol = 0.0`)**; `neos-827015` improved from `96.11` to **`35.80–68.79`** (vs. SCIP `517.28`); `ger50_17_trans` hit all-time best **`9,295.76`** (`6.2×` better than HiGHS `57,940.88`); `shipschedule3shipsi` hit all-time best **`-78,750.00` (`viol = 0.0`)**.

---

## 2. Verified Live Benchmark Summary (Apple M4 Max, Zero Overruns, Zero Unsound)

| Panel | Budget | EdgeSolver Wave 6 (`414/414` tests) | Key Improvements vs. Pre-Waves-5–6 (`70ffa67`) |
|---|---:|---|---|
| **`specs/94` Held-Out (12 models)** | `5.0 s` | **`9/12` feas, `4/12` LB≤10%, `2` Opt, `0` >5.0 s, `0` unsound** | `drayage-25-27`: `298.5k/27.9k → 127.3k/97.4k` (`3.49×` LB); `dale-cta`: `None/0 → 150.1/0.0504`; `neos-827015`: `96.1 → 35.8–68.8`; `map14860-20`: `0 → -56` |
| **`tmp/86` Collection + Indicators (12 models)** | `2.0 s` | **`7/12` feas, `2` Opt, `0` >2.2 s, `0` unsound** | `beavma`: `0.44 s → 0.39 s`; `qnet1`: `1.57 s → 1.47 s`; `ger50_17_trans`: `9,601 → 9,296`; `arki001` LB `+257`; `shipschedule3shipsi`: `None → -78,750` |
| **`31-MIPLIB 2017` Dev Panel vs. 4t HiGHS 1.16.1** | `2.0 s` | **`31/31` feas, `13` Opt, `21W/9T/1L` primal, `21W/10T/0L` dual, `0` >2.2 s, `0` unsound** | Preserved 100% dual dominance (`0` dual losses) & `0` unsoundness |

---

## 3. Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **414 / 414 PASS** (0 failed, 3 ignored; includes `tests/phase28_wave6_ruiz_gmi_probing_luteberget_fj.rs`)
* `python3 scripts/vendor.py --check-quality`: **PASS**
