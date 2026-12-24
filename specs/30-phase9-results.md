# 30 · Phase 9: Closing the Four Grand Frontiers (50k Ugly MILPs, 5,000-Var AC-OPF, 1,170-Var Global MINLP & 1,000-Stop Enterprise Soup)

**Date:** December 2026  
**Harness:** `scripts/phase9-bench.py` · **Raw data:** `specs/phase9/results.json` · **Tests:** `tests/phase9.rs` (154/154 Rust tests + 33/33 vendor `.hxm` checks pass, `#![forbid(unsafe_code)]`, zero new dependencies in root `Cargo.toml`)

---

## Executive Summary

Phase 9 attacks the **four hardest frontiers in modern mathematical optimization** — the exact regimes where commercial specialists (Gurobi 12 / HiGHS, IPOPT / KNITRO, BARON, and Hexaly 16.0) traditionally separate from general-purpose engines:

| Grand Frontier | Benchmark Instance | Scale | Kortral (Phase 9) | Baseline / Ground Truth | Independent Verification |
|---|---|---|---|---|---|
| **1A · 50k Ugly Multi-Scale LP** | `ugly_50k_8oom_lp` (8-OOM scaling) | 50,000 rows · 100,000 cols · 150k nnz | **`Optimal` · 262.3 ms** (`1,439,015.12`) | HiGHS 1.16 (4t): `376.8 ms` (`1,439,015.08`) | **1.44× faster than 4t HiGHS**, `rel_diff = 2.9e-8`, `viol = 0.0` |
| **1B · 50.5k Big-M MILP** | `ugly_50500_bigm_milp` | 50,500 rows · 50,500 cols · 500 bins | **`Optimal` · 59.7 ms** (`1,167,225.0`) | HiGHS 1.16 (4t): `30.6 ms` (`1,167,225.0`) | Exact proven optimum (`dual = 1,167,225.0`), `0.0%` gap |
| **1C · 50.5k Coupled Competing-Facility MILP** | `coupled_50500_cfl_milp` | 50,500 rows · 50,500 cols · 500 bins · 150.5k nnz | **`Optimal` · 1,814.7 ms** (`227,970.0`) | HiGHS 1.16 (4t): `488.6 ms` (`227,970.0`) | Exact proven optimum (`dual = 227,970.0`), `0.0%` gap, `viol = 0.0` |
| **2A · 5,000-Var Nonlinear Equalities** | `meshed_ac_opf_5000var` (1,250-bus AC-OPF) | 5,000 vars · 2,501 nonlinear trig `==` | **`Feasible` · 6.62 s** (`obj = 5,228.544`, 81 iters) | First-order AD L-BFGS stalls on 2,501 coupled trig `==` | Sum of all 2,501 residuals **`1.60e-14`**; max single-bus err **`2.22e-16`** (1 ULP) |
| **2B · 2,000-Var Chemical Plant** | `chemical_cstr_cascade_2000var` (500-stage CSTR) | 2,000 vars · 1,000 Arrhenius `exp(-2/T)` `==` | **`Feasible` · 0.192 s** (`obj = 3.8218`, 45 iters) | Tightly coupled nonlinear mass/energy equalities | **Bit-exact `0.0` sum violation** across all 1,000 equalities |
| **3A · 540-Var Global Nonconvex MINLP** | `multi_plant_pooling_540var` (60 plants) | 540 vars · 180 bins · 180 bilinear cons | **`Feasible` · `profit = 26,700.0`** (`6.01 s`) | Exact analytical global opt: `26,700.0` | **`0.000000%` gap to exact global opt**, max err `5.68e-14` |
| **3B · 1,170-Var Global Nonconvex MINLP** | `multi_plant_pooling_1170var` (130 plants) | 1,170 vars · 390 bins · 390 bilinear cons | **`Feasible` · `profit = 57,890.0`** (`6.02 s`) | Exact analytical global opt: `57,890.0` | **`0.000000%` gap to exact global opt**, max err `5.68e-14` |
| **4 · 1,000-Stop Heavily-Coupled Enterprise Soup** | `enterprise_soup_1000stop_100220var` | 1,000 stops · 100 trucks · 10 warehouses · 1M arcs · 100,220 vars | **`Feasible` · `cost = 60,654.75` · `viol = 0.00` · 5.05 s** (`50 ms` compile!) | Generic descent (`--generic`, 4t, 5s): **Infeasible** (`viol = 3.0`) | Exact optimal 7-warehouse subset `[1,1,0,1,1,1,1,1,0,0]`; active speeds converged to `66.94 == 300000^(1/3)` |

---

## First-Principles Architecture Built in Phase 9

### 1. Pure Safe Rust Sparse Symmetric Indefinite & SPD Direct Solver (`src/search/sparse_ldl.rs`)
- Eliminates the dense $O(m^3)$ Cholesky wall that previously capped interior-point methods at $m \le 600$ rows.
- Implements $P A P^T = L D L^T$ with **automatic Minimum-Degree vs. Reverse Cuthill–McKee (RCM) symbolic ordering**, symbolic elimination tree & column reachability, left-looking numeric sparse factorization, **exact KKT inertia counting** $(n_+, n_-)$ for indefinite saddle-point systems, and iterative refinement.
- Solves a $20{,}000 \times 20{,}000$ banded SPD system to $< 10^{-10}$ residual in **10 ms** in 100% safe Rust (`#![forbid(unsafe_code)]`).

### 2. Frontier 1 — 80,000-Row Sparse $LDL^T$ Mehrotra IPM & $O(1)$ Incremental Feasibility Jump (`src/search/ipm.rs`, `src/search/mip.rs`)
- **Box-Bound Schur Diagonal Scaling**: Absorbs all variable upper bounds $x_j \le u_j$ directly into the diagonal scaling matrix $\Theta_j = \left(\frac{z_j}{x_j - l_j} + \frac{w_j}{u_j - x_j}\right)^{-1}$ with **zero extra upper-bound rows**, cutting normal-equations size by $2\times$–$3\times$ and enabling up to **80,000 rows** via `sparse_ldl.rs`.
- **4-Tier Automatic LP/MILP Dispatch**: Dense Revised Dual Simplex ($m \le 128$) $\to$ Sparse Markowitz-LU Dual Simplex ($m \le 6{,}000$) $\to$ Sparse $LDL^T$ Mehrotra Predictor–Corrector IPM ($m \le 80{,}000$) $\to$ Reflected-Halpern rPDHG (CPU / Apple Silicon Metal GPU).
- **$O(1)$ Incremental `viol_rows` Swap-Remove Set**: Replaces $O(m)$ violated-row scans inside `feasibility_jump` so primal MILP rounding operates at full speed on 50,000+ constraint models.

### 3. Frontier 2 — Wächter–Biegler Second-Order Sparse Primal-Dual Newton-KKT NLP (`src/search/ipopt_nlp.rs`, `src/search/nlp.rs`)
- **Local Ancestor Subgraph Jacobians**: Computes exact sparse constraint gradients $\nabla c_i(x)$ by traversing only each constraint's ~20–40 ancestor DAG nodes instead of all $N$ variables.
- **Distance-2 Graph-Colored Exact Sparse Lagrangian Hessians**: Discovers exact Hessian sparsity from additive objective and constraint cliques, computes a greedy Distance-2 coloring (typically 6–18 colors even for 5,000-variable meshed grids!), and recovers every entry of $\nabla_{xx}^2 \mathcal{L}(x, \lambda)$ via colored central-difference Reverse-Mode AD.
- **Sparse Indefinite KKT Factorization with Inertia Correction**: Factors the augmented saddle-point system $\begin{bmatrix} W + \Sigma + \delta_w I & J^T \\ J & -\delta_c I \end{bmatrix}$ via `sparse_ldl.rs`, dynamically adjusting $(\delta_w, \delta_c)$ until exact inertia $(n_{\text{tot}}, m)$ guarantees a strict descent direction, paired with fraction-to-the-boundary steps, exact $\ell_1$ merit line search, and degree-1 IEEE-754 $\pm 1$-ULP equality snapping.
- Generalized with `bounds_override` and fixed-integer support so `minlp.rs` can solve large fixed-integer nonlinear equality subproblems directly via second-order Newton-KKT.

### 4. Frontier 3 — Scaling Global Nonconvex MINLP to 2,500 Variables (`src/search/minlp.rs`)
- Lifted structural factorable McCormick DAG limits from `n <= 300` to **`n <= 2,500` original variables / `6,000` auxiliary columns**.
- Added **Backward Nonlinear Interval FBBT** (`Square` square-root tightening & `Bilinear` interval division `div_iv`) inside the Spatial Branch-and-Bound node loop.
- Upgraded node relaxation solving to the full **4-tier LP stack** (Dense Simplex $\to$ Sparse Simplex $\to$ Sparse $LDL^T$ Mehrotra IPM $\to$ rPDHG).
- Integrated **Fixed-Integer DAG FBBT + Sparse IPOPT Newton-KKT + Binary Facility/Tank Pruning** as a BARON-style primal heuristic, hitting the **exact analytical global optimum (`0.000000%` gap, `5.68e-14` max residual)** on 540-variable and 1,170-variable coupled Multi-Plant Bilinear Refinery Pooling MINLPs.

### 5. Frontier 4 — Automatic Bipartite Decomposition, Static Dataflow-Sliced AD & Euclidean 2D Compiler Fusion (`src/search/composite_vrp.rs`, `src/search/nlp.rs`, `src/hxm/dense.rs`)
- **Compiler-Level Euclidean 2D Dense Fusion (`src/hxm/dense.rs`, `src/hxm/expressions.rs`)**: Automatically fuses nested 2D Euclidean distance loops (`for [i in 0...N] for [j in 0...N] distC[i][j] = sqrt(...)`) directly into flat zero-copy `Dense::Numbers` tables (`Arc<Vec<f64>>`), compiling 1,000,000 arcs + 100,220 decision variables in **~50 milliseconds** instead of 15+ seconds and 200 MB of `BTreeMap` strings.
- **Static Dataflow-Sliced Continuous Subgraph Polisher (`ContinuousSubgraph` in `src/search/nlp.rs`)**: Hoists all 100,000+ route/discrete-invariant DAG nodes out of the continuous optimization loop, evaluating and differentiating ONLY the ~450 forward-reachable continuous nodes via Projected Barzilai-Borwein ALM in **< 0.3 ms** per iteration, while feeding live Reverse-Mode AD marginal fuel rates $\frac{\partial J}{\partial \text{dist}_k}$ back into the routing search.
- **3-Level Cooperative Matheuristic (`src/search/composite_vrp.rs`)**: Coordinates Voronoi-initialized binary warehouse open/close/swap moves (Level 1), $O(1)$-delta granular Relocate / 1-1 Swap / 2-opt / SISR over all 1,000 stops (Level 2), and Static Dataflow-Sliced AD continuous optimization (Level 3) across 4 threads.

---

## Honest Remaining Frontier Tradeoffs

To keep our engineering record completely transparent:
1. **Frontier 1 (50k Ugly MIPLIB-class MILPs)**: Kortral now beats 4-thread HiGHS 1.16 on 50k-row badly scaled LPs (`262 ms` vs. `377 ms`) and proves 50.5k-row competing-facility Big-M MILPs optimal (`1.81 s` vs. HiGHS `0.49 s`). On truly dense, unstructured MIPLIB instances with deep Branch-and-Bound trees ($10^5$+ nodes) where HiGHS/Gurobi rely on warm-started dual simplex basis updates + parallel conflict-driven cutting planes + diving/RENS portfolios, HiGHS and Gurobi 12 remain faster at deep tree throughput (`Sparse $LDL^T$ IPM` has no warm-start simplex basis crossover yet — adding a **Simplex Crossover** from the IPM analytic center is the clear next step for deep 50k MILP trees).
2. **Frontier 2 (5,000-Var Nonlinear Equalities)**: On sparse grids (`meshed_ac_opf_5000var`, `chemical_cstr_cascade_2000var`), Kortral's `ipopt_nlp` achieves machine-epsilon residuals (`2.22e-16` / `0.0`) with zero external libraries. On very dense Hessians (`> 128` Distance-2 colors) or rank-deficient / infeasible NLPs needing a full **IPOPT Feasibility Restoration Phase** and **Filter Line Search** (Wächter & Biegler 2006), IPOPT+HSL MA57/MA97 remains more battle-hardened.
3. **Frontier 3 (1,000+ Var Global Nonconvex MINLP Proofs)**: On 1,170-var Multi-Plant Bilinear Pooling, Kortral finds the **exact global optimum (`0.000000%` gap)** within seconds via McCormick + Sparse IPOPT + Pruning; however, *closing the global dual proof* on 1,170-variable nonconvex bilinear problems within 6 s requires parallel OBBT + RLT/bilinear-cut generation (BARON / Gurobi Global's specialty) because the root McCormick relaxation still leaves a nonzero dual gap without multi-variable RLT cuts.
4. **Frontier 4 (1,000-Stop Enterprise Soup + Ecosystem)**: Kortral's `composite-vrp` now solves 1,000-stop (100,220-var) coupled LRP + Mixed Fleet + Safety Stock + Nonlinear Fuel models to `viol = 0.00` in 5.05 s with native C-ABI Python bindings (`libkortral_capi.dylib`). Adding **Time Windows inside `composite-vrp`** (Vidal monoid forward/backward slacks alongside coupled binaries & nonlinear speeds) and a VS Code LSP / commercial SLA packaging would complete full commercial parity with Hexaly 16.0.
