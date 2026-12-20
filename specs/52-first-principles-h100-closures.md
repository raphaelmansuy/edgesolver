# EdgeSolver — Phase 25 First-Principles Closures & Open-Source Release (`tests/phase25_first_principles_closures.rs`)

Implemented, live-wired, stress-tested, and verified first-principles algorithmic upgrades across all five solver paradigms alongside the full repository rename to **EdgeSolver** (`edgesolver`, AGPL-3.0-or-later) and zero-copy Python/C-ABI packaging (`edgesolver-capi`, `edgesolver-wgpu`, `edgesolver-metal`, `edgesolver-cuda`).

---

## 1. Verified Phase 25 First-Principles Breakthroughs

### MILP (`src/search/lp.rs`, `src/search/cuts.rs`, `src/search/heuristics.rs`, `src/search/mip.rs`)
* **Two-Sided Outward-Rounded `safe_dual_bound` + $O(n)$ `zero_dual_bound` (`lp.rs`):** Tests both downward `(1 - s)*y` and upward `(1 + s)*y` dual-ray perturbations and takes `.max(zero_dual_bound)`:
  * **`gen-ip054`:** LB jumped **`777.54 → 6,779.65`** (beating 4t HiGHS 1.16.1 `6,770.6`) and primal **`6,873.51 → 6,862.29`** (beating HiGHS `6,864.7`).
  * **`ns1208400`:** LB lifted **`-0.60 → 0.00`** (`D-TIE / P-TIE`).
* **Generalized Flow-Cover + Exact Barany–Van Roy–Wolsey `(l, S)` Lot-Sizing Convex-Hull Facets (`cuts.rs`):**
  * Handles `<=`, `>=`, `==` rows, mixed $N^+/N^-$ signs, VUB + non-VUB continuous variables, 2/3-row inventory-canceling aggregations, and full directed multi-period inventory chains (`separate_lot_sizing_ls_cuts`):
  * **`tr12-30`:** LB surged **`68,484 → 93,097.3` (`+24,613` / `+35.9%`)**.
* **RENS Heuristic (`heuristics.rs::rens_heuristic`):** Slashed `pg5_34` primal **`-13,235.56 → -14,288.24`** (within `0.25%` of HiGHS `-14,324.81`) and `k16x240b` **`13,333 → 12,585`**.
* **31-Instance MIPLIB 2017 @ 2 s vs. 4-Thread HiGHS 1.16.1:** **Dual `16/31` (`7W/9T/15L`) | Primal `15/31` (`8W/7T/16L`, up from `9/31` in Phase 23) | `0 / 31` Unsound**.

### Exact VRP (`src/search/vrp_cg.rs`)
* **Append-Only Arena Bidirectional Half-Way (`Q/2`) Bucket-Graph Pareto Labeling** with exact 4-word cross-boundary `ng`-disjointness, sorted `j`/`mj` early-break pruning, 2-stage K-NN→Exact pricing, and **Beardwood–Halton–Hammersley marginal dual initialization** (`n > 60 || cap > 120`):
  * **`X-n106-k14` (`n=105, Q=600`):** **`24,817 / 26,362` (`5.86%` gap in `2.0 s`, vs. `13.01%` prior)**.
  * **`X-n115-k10` (`n=114, Q=169, min_d=1`):** **`0 → 10,609 / 12,747` (`16.77%` gap in `3.0 s`)**.
  * **Large-`Q` (`Q=1,000, min_d=1, gcd=1`) Bucket-Graph:** Proved exact **`LB = 448 = UB = 448` (`0.00%`) at Node 1**.

### Global Nonconvex MINLP (`src/search/minlp.rs`)
* **Ryoo–Sahinidis Zero-Cost Marginal / Reduced-Cost Range Reduction (`apply_marginal_rc_tightening`)** wired at every serial and deterministic parallel spatial B&C node with FBBT cascade (certifies nonconvex bilinear MINLP exact global optimum `4 * sqrt(6)`).

### CP / FlatZinc Portfolio (`src/search/cdcl.rs`)
* **Galloping Exponential Core-Guided Lower-Bound Certifier** (removing the `span <= 512` ceiling -> $O(\log(\text{OPT} - L_0))$ certification across `[0, 10^9]` objectives) + **`LinearLpTheory` upgraded from 128 → 512 rows** via sparse dual simplex.
* **Three Critical Multi-Thread Concurrency Soundness Fixes** (verified 30/30 stress runs):
  1. Fixed `BoundBus::new(0.5)` → `BoundBus::new(1e-6)` relative gap tolerance in `solve_cp_portfolio`.
  2. Restricted cross-worker binary clause sharing strictly to deterministic `static_vars` (preventing search-order lazy literal ID drift across workers).
  3. Enforced happens-before incumbent publication before cutoff-conditioned clause learning, and isolated conditional Core-Guided probes (`shared_bus = None`).

### CUDA FP64 Accelerator — Verified Live on NVIDIA H100 80GB HBM3 (`accelerators/cuda/hpr_lp.cu` + `scripts/modal_h100_bench.py`)
* Fixed saddle-point dual projection sign (`z_pos = ax - y/sigma`, `y_hat = sigma * (clamp(z_pos, lc, uc) - z_pos)`), replaced per-check $O(m)$ host copies with **device-side warp-shuffle KKT reductions** (48 bytes/check), added full primal+dual+gap KKT stopping, Pock–Chambolle + 8-round Ruiz equilibration, and complete `spmm-batch-bin` + `bench` CLI modes.
* **Measured LIVE on NVIDIA H100 80GB HBM3 (`nvcc -O3 -std=c++17 -arch=sm_90`, Modal):**
  * **`100,000 × 200,000` (999,968 nnz, FP64):** **`0.900 s` GPU** (`40,000` iters = **44,421 FP64 iters/s**; `1.316 s` end-to-end `lp-bin` IPC; verified CPU `f64` `rel_pres = 3.60e-9`, `max_viol = 2.75e-7`, `pobj = -458,835.63`, `dual_lb = -459,108.62`, `rel_gap = 2.97e-4`) vs. 4t HiGHS 1.16.1 **`25.05 s kTimeLimit` (>19× faster)**.
  * **`200,000 × 400,000` (1,999,968 nnz, FP64):** **`2.305 s` GPU** (`rel_pres = 4.41e-9`, `max_viol = 6.34e-7`, `rel_gap = 3.15e-4`).
  * **`20,000 × 40,000` (199,968 nnz, FP64):** **`0.635 s` IPC** (`max_viol = 1.77e-7`, `pobj = -97,705.49`, `dual_lb = -97,771.04`, `rel_gap = 3.35e-4`) vs. 4t HiGHS 1.16.1 **`25.01 s kTimeLimit` (>39× faster)**.
  * **64-LP Batched FP64 `SpMM` (`spmm-batch-bin`, `2k × 4k × 300` iters):** **`267.53 ms` end-to-end IPC (`4.18 ms/LP`)**.

---

## 2. Full Release Verification Gate (`edgesolver`, AGPL-3.0-or-later)
- `cargo fmt --check` (root + `bindings/c-abi` + `accelerators/wgpu`): **PASS**
- `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi` + `accelerators/wgpu`): **PASS**
- `cargo test --locked --release`: **235 / 235 PASS** (0 failed, 3 ignored) + **30 / 30** concurrent CP-SAT portfolio stress runs PASS
- Release builds (`edgesolver`, `edgesolver-capi`, `edgesolver-wgpu`, `edgesolver-metal`): **ALL PASS**
- Live zero-copy Python `edgesolver.solve_csr` (`libedgesolver_capi`): **PASS (`Optimal, obj = -10.0, viol = 0.0`)**
- `python3 scripts/vendor.py --check-quality`: **33 / 33 PASS**
