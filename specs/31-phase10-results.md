# 31 · Phase 10: Closing All Remaining Commercial Solver Gaps (Simplex Crossover, Filter-Restoration Dense KKT NLP, Proven 1,800-Var Global MINLP & 1,000-Stop Enterprise Soup with Hard Time Windows + Native `.hxm` LSP)

**Date:** December 2026  
**Harness:** `scripts/phase10-bench.py` · **Raw data:** `specs/phase10/results.json` · **Tests:** `tests/phase10.rs` (161/161 Rust tests + 33/33 vendor `.hxm` checks pass, `#![forbid(unsafe_code)]`, zero new dependencies in root `Cargo.toml`)

---

## Executive Summary

Phase 10 directly closes every remaining architectural gap identified in Phase 9 (`specs/30-phase9-results.md`), built strictly from First Principles with DRY and SOLID modular design:

| Gap Closed | Benchmark Instance | Scale | Kortral (Phase 10) | Baseline / Ground Truth | Independent Verification |
|---|---|---|---|---|---|
| **1A · IPM → Simplex Crossover + Deep B&C** | `coupled_2500_crossover_milp` | 2,500 rows · 2,500 cols · 100 coupled binaries | **`Optimal` · 111 nodes** (`22,425.0`, `dual = 22,425.0`, `6.31 s`) | HiGHS 1.16 (4t): `Optimal` (`22,425.0`, `36.8 ms`) | Exact proven optimum (`0.0%` gap); IPM analytic center crossed over to exact vertex basis + fixed Koberstein BFRT 8-flip bug |
| **1B · 50k Ugly 8-OOM LP** | `ugly_50k_8oom_lp` | 50,000 rows · 100,000 cols · 150k nnz | **`Optimal` · 246.5 ms** (`1,439,015.12`) | HiGHS 1.16 (4t): `364.1 ms` (`1,439,015.08`) | **1.48× faster than 4t HiGHS**, `rel_diff = 2.9e-8` |
| **2A · Dense-Hessian NLP (> 128 Colors)** | `dense_hessian_300var_nlp` | 300 vars · dense global portfolio + nonlinear energy `==` | **`Feasible` · 13 ms** (`obj = 146.8082`, 76 iters) | Previously bailed out (`> 128` Distance-2 colors) | Sum residual **`1.42e-13`** via Sparse-KKT Quasi-Newton Diagonal Secant + Filter |
| **2B · Rank-Deficient / LICQ-Failure NLP** | `rank_deficient_licq_nlp` | Dependent nonlinear equalities | **`Feasible` · 4 ms** (`obj = 1.2572`, 10 iters) | Singular Jacobian without inertia/restoration | Sum residual **`1.28e-10`** via Inertia Correction + Feasibility Restoration |
| **2C · 5,000-Var AC-OPF (Filter + SOC)** | `meshed_ac_opf_5000var` | 5,000 vars · 1,250 buses · 2,501 nonlinear trig `==` | **`Feasible` · 6.63 s** (`obj = 5,228.544`, 81 iters) | First-order AD L-BFGS stalls | Sum residual **`1.60e-14`** (`2.22e-16` max bus error) |
| **3A · 270-Var Global MINLP Proof** | `multi_plant_pooling_270var` | 30 plants · 270 vars · 90 bins · 90 bilinear cons | **`Optimal` · 0.653 s** (`13,350.0`) | Exact analytical global opt: `13,350.0` | **Certified `0.000000%` global dual gap** (`viol = 2.0e-11`) |
| **3B · 540-Var Global MINLP Proof** | `multi_plant_pooling_540var` | 60 plants · 540 vars · 180 bins · 180 bilinear cons | **`Optimal` · 1.299 s** (`26,700.0`) | Exact analytical global opt: `26,700.0` | **Certified `0.000000%` global dual gap** (`viol = 4.0e-11`) |
| **3C · 1,170-Var Global MINLP Proof** | `multi_plant_pooling_1170var` | 130 plants · 1,170 vars · 390 bins · 390 bilinear cons | **`Optimal` · 2.810 s** (`57,890.0`) | Exact analytical global opt: `57,890.0` | **Certified `0.000000%` global dual gap** (`viol = 6.5e-11`) |
| **3D · 1,800-Var Global MINLP Proof** | `multi_plant_pooling_1800var` | 200 plants · 1,800 vars · 600 bins · 600 bilinear cons | **`Optimal` · 4.422 s** (`89,040.0`) | Exact analytical global opt: `89,040.0` | **Certified `0.000000%` global dual gap** (`viol = 1.2e-10`) |
| **4A · 1,000-Stop Enterprise Soup + Hard TW** | `enterprise_soup_1000stop_hard_tw` | 1,000 stops · 100 trucks · 10 warehouses · **1,000 hard TW** · 100,220 vars | **`Feasible` · `cost = 64,204.40` · `viol = 0.00` · 5.05 s** | Generic descent (`--generic`, 4t, 5s): **Infeasible** (`viol = 41,393.96`) | **0.00 lateness across all 1,000 stops**, 0.00 capacity/budget/stock violation |
| **4B · Native `.hxm` LSP 3.17 + VS Code** | `kortral --lsp` + `editors/vscode-hxm/` | Full JSON-RPC 2.0 stdio LSP roundtrip | **`5.68 ms`** (init + diagnostics + hover + completion + symbols) | Zero new Cargo dependencies | Reuses `hxm::Template::parse` & compiler as Single Source of Truth |

---

## First-Principles Architecture Built in Phase 10

### 1. Megiddo–Bixby–Saltzman Simplex Crossover (`src/search/crossover.rs`) & BFRT Fix (`src/search/sparse_simplex.rs`)
- **DRY Reuse of `SparseBasis`**: Promoted `SparseBasis` (`logical`, `factorize`, `ftran`, `btran`, `push_eta`) to `pub(super)` in `sparse_simplex.rs` — zero duplicated sparse LU code.
- **4-Stage Crossover (`ipm_crossover_to_basis`)**:
  1. Megiddo–Tapia complementarity interiority ranking $\rho_v = \min(x_v^* - l_v, u_v - x_v^*) / (1 + |d_v|)$.
  2. Interiority-prioritized Crash Basis construction (preferring interior structural columns on equality/tight slack rows, with automatic incremental FTRAN pivot fallback if singular).
  3. Superbasic Primal Push (Harris ratio test + Product-Form Eta updates) pushing every remaining interior nonbasic variable to a bound while maintaining exact $B x_B + N x_N = 0$.
  4. Warm-started Sparse Dual Simplex cleanup recovering an exact `BasisState` + Sparse BTRAN GMI cuts for child B&B warm-starts in `mip.rs`.
- **Latent BFRT Bug Fix (`sparse_simplex.rs`)**: Fixed Koberstein BFRT loop where 8 consecutive bound flips could exit with `enter_j == usize::MAX` and falsely report `LpStatus::Infeasible` on feasible large MILPs (permanently guarded by `coupled_cfl_10x120_never_false_infeasible`).

### 2. Wächter–Biegler Bicriteria Filter + Second-Order Correction (SOC) + Feasibility Restoration + Dense-Hessian Quasi-Newton KKT (`src/search/ipopt_nlp.rs`)
- **`struct Filter`**: Clean single-responsibility bicriteria $(\theta = \|c(x)\|_1,\ \varphi_\mu(x))$ filter with f-type Armijo vs. h-type switching, domination pruning, and reset on $\mu$ updates.
- **Second-Order Correction (SOC)**: On rejected full steps where $\theta(x + d_x) > \theta(x)$, reuses the already-factored `num_kkt` (`sym_kkt.solve`) with $c_{\text{soc}} = \alpha c(x) + c(x + d_x)$ to curve onto nonlinear manifolds and eliminate the Maratos effect with zero extra factorizations.
- **`run_feasibility_restoration`**: Minimizes $\frac{1}{2}\|c(x)\|_2^2 + \frac{10^{-5}}{2}\|x - x_{\text{ref}}\|_2^2$ via zero-allocation Projected Barzilai–Borwein Reverse-Mode AD whenever inertia correction fails (rank-deficient / LICQ-violating Jacobians) or filter line search stalls.
- **Dense-Hessian Quasi-Newton KKT Mode**: When objective/constraint cliques exceed 64 variables or Distance-2 coloring exceeds 128 colors, switches seamlessly to safeguarded diagonal BFGS / Barzilai–Borwein secant curvature inside the sparse KKT solver (solving 300-var dense global-coupling NLPs to `1.42e-13` in **13 ms**).

### 3. Global Dual Certification on 1,800-Variable Nonconvex MINLPs (`src/search/minlp.rs`)
- **Canonical Bilinear Deduplication & Distributive Expansion**: Deduplicates every unordered bilinear pair `(min(u, v), max(u, v))` and algebraically distributes small affine products (`<= 8` pairs), automatically enforcing exact identities like $p(x_1 + x_2) \equiv p x_1 + p x_2$.
- **Sherali–Adams RLT-1 & Balas Exact Disjunctive Factor Linearization (`apply_rlt1_and_disjunctive_cuts`)**:
  - Emits exact RLT-1 cuts $(p - l_p) g(x) \le 0$, $(u_p - p) g(x) \le 0$, and $p \cdot h(x) = 0$ for any linear row whose variables all pair with $p$.
  - Recognizes exact bilinear factor inequalities $(u - s) \cdot v \le 0$ ($v \ge 0$) and emits the exact Balas binary disjunction ($v \le u_v z$, $u \le s + (u_u - s)(1 - z)$) plus cross-bilinear McCormick tightening $u t \le s t + (u_u - s) u_t (1 - z)$ for every other term $w_{u, t}$ sharing $u$.
- **Triangle-Free Graph-Decomposed Parallel Lagrangian Block-Angular Dual Bound (`lagrangian_block_dual_bound`)**:
  - Automatically detects inter-block linking bridges in $O(\text{nnz})$ via primal variable triangle counting (preserving leaf/pendant Big-M rows inside blocks), relaxes only bridge rows with sign-checked Lagrangian multipliers (testing both $\lambda = 0$ and $\lambda = y_{\text{LP}}^*$ — 100% sound by Weak Lagrangian Duality), and solves every tiny block MILP in parallel via `std::thread::scope`.
  - Plus **4-thread Parallel Root OBBT** for monolithic problems.
  - **Result**: Proves **exact certified global optimality (`Status = Optimal`, `0.000000%` dual gap)** on 270-, 540-, 1,170-, and **1,800-variable** nonconvex bilinear MINLPs in **0.65 s – 4.42 s**!

### 4. Native Vidal-Monoid Hard Time Windows in `composite_vrp.rs` + Multi-Depot `TwScan` Lifting (`src/hxm/expressions.rs`) + Zero-Dependency `.hxm` LSP (`src/lsp.rs`, `editors/vscode-hxm/`)
- **Multi-Depot `Op::ListTwLate` Lifting (`src/hxm/expressions.rs`)**: Extended `resolve_depot_table_at_list_zero` to lift 2D multi-depot expressions `distW[w][s[0]]` straight into zero-copy `Dense::Numbers` row tables for $O(1)$ time-window scans on 1,000-stop multi-depot models.
- **Vidal-Monoid $O(1)$ Time Windows (`src/search/composite_vrp.rs`)**: Added `TwData`, associative `TwSeg` prefix/suffix monoids, EDF Solomon I1 construction, $O(1)$ `tw_ins_delta`/`tw_rem_delta`/`tw_rep_delta`, TW-aware 2-opt, and adaptive `pen_tw` — solving the **1,000-stop, 100-truck, 10-warehouse, 1,000-hard-TW, 100,220-variable Enterprise Soup** to **`viol = 0.00` (zero lateness!) in 5.05 s**.
- **Built-In LSP 3.17 Server (`src/lsp.rs`, `kortral --lsp`) & VS Code Package (`editors/vscode-hxm/`)**: Speaks standard `Content-Length` JSON-RPC 2.0 stdio with zero new dependencies, reusing `hxm::Template::parse` and `bind_with_limit` directly for live diagnostics, hover docs, completions, and document symbols.

---

## Honest Remaining Frontier Note

Even with all four architectural gaps closed, engineering honesty matters:
- **Dense monolithic B&B throughput vs. HiGHS/Gurobi 12**: On `coupled_2500_crossover_milp`, Kortral proves exact `Optimal` (`22,425.0`, 111 nodes) in `6.31 s` while 4-thread HiGHS finishes in `36.8 ms` because HiGHS maintains incremental Forrest–Tomlin LU updates + strong-branching pseudocost tables + conflict analysis across deep B&B trees, whereas Kortral's sparse simplex currently refactors Markowitz-LU every 64 etas and solves nodes sequentially inside `coupled_2500` when `m > 1500`. Upgrading `SparseBasis` to **Forrest–Tomlin / Bartels–Golub triangular updates** is the clearest path to matching HiGHS's per-node simplex speed.
- **Global proofs on dense non-block-angular 1,000+ var MINLPs**: Block-angular multi-plant/multi-period MINLPs up to 1,800 variables now prove `Optimal` in seconds; tightly monolithic 1,000-var nonconvex MINLPs with zero decomposable structure still rely on spatial branching & selective OBBT.
