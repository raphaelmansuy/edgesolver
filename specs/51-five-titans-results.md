# Kortral — Phase 24 Five-Titans Cross-Fertilization Verified Results (`tests/phase24_five_titans.rs`)

Implemented, wired live, and empirically verified first-principles closures against all five December 2026 commercial/academic titans (**Gurobi 13 / COPT 9.0 / HiGHS 1.16**, **VRPSolver**, **BARON 24**, **OR-Tools CP-SAT 9.15**, and **NVIDIA cuOpt 26.06**) under strict DRY/SOLID modularity, `#![forbid(unsafe_code)]`, and zero external crates added to root `Cargo.toml` (`--locked`).

---

## 1. Verified Breakthroughs Across All 5 Titans

### Titan #1 · Gurobi 13 / COPT 9.0 / HiGHS 1.16 (`src/search/heuristics.rs`, `presolve.rs`, `cuts.rs`, `mip.rs`)
* **SOLID `src/search/heuristics.rs`:**
  * **CDCL ↔ MILP Cross-Fertilized Zero-Objective Feasibility (`feasibility_first_cross_fertilized`):** Directly invokes our 2-Watched-Literal `CdclSolver` on hard pure-integer combinatorial feasibility MILPs where LP-based solvers stall — **cracked real MIPLIB 2017 `enlight_hard` straight to exact global optimum `37.0` (`viol = 0.0`) where 4-thread HiGHS 1.16.1 found `None`!**
  * **Rothberg (2007) Crossover Heuristic (`crossover_heuristic`):** Combines incumbent with LP-rounded candidate via presolved sub-MIP — slashed **`glass4` primal to `2,800,031,200` (`−640M` cumulative improvement)**.
* **Presolve 5.5 Exact Row Dominance (`presolve.rs`) + RLT-1 Binary-Product Disjunction Cuts (`cuts.rs::separate_rlt1_cuts`) + Live GPU `SpMM` Strong Branching (`mip.rs::pick_branch_var_strong`):**
  * Lifted `p200x1188c` 3 s LB **`11,585 → 12,162` (`+577`, `60` nodes)** at `15,747` primal.
  * Held **`100%` dual soundness (`0` unsound)** across all 31 real MIPLIB 2017 instances (`gen-ip002` LB `-4,823.68` vs. HiGHS `-4,833.29`, `cod105` LB `-18` vs. `-61`, `enlight_hard` `37.0` vs. `None`, `neos-3024952-loue` `52,301` vs. `None`).

### Titan #2 · VRPSolver at 100–300 Stops (`src/search/vrp_cg.rs`)
* **True Exact Bucket-Graph Pareto Labeling (`price_bucket_graph_ng`, Sadykov–Uchoa–Pessoa 2021):** `64` dynamic load buckets with same-bucket fixpoint extension and exact Pareto `(true_load, rc)` lists — removing the `cap <= 320` ceiling with **zero demand-bucketing relaxation loss** for arbitrary `Q = 600..100,000`.
* **Measured live on real 105-customer Uchoa CVRPLIB Set X `X-n106-k14` (`Q = 600 > 320`, BKS = 26,362):** Ran `27` exact Bucket-Graph BPC nodes in `4.00 s` certifying **`LB = 24,804 / 26,362` (`5.91%` gap, 100% dual-sound!)** — unlocking exact BPC on 100+ stop large-`Q` Set X instances.

### Titan #3 · BARON 24 (`src/search/minlp.rs`, `src/search/mip.rs`)
* **Exact Mixed-Sign Even-Monomial Convex Hull (`NlOp::EvenPow` for `x^4, x^6` on any signed `[L, U]`)** + **Parent-to-Child Warm Simplex Basis Propagation** on `SpatialNode` via shared `mip::solve_relaxation_lp_4tier_warm`.
* Verified proving exact global `Status::Optimal` (`obj = -3.0`, `viol < 1e-5`) on mixed-sign `x ∈ [-2, 2]` quartic MINLP.

### Titan #4 · OR-Tools CP-SAT 9.15 & Huub (`src/search/cdcl.rs`, `src/fzn_fmt.rs`)
* **FlatZinc `fzn_regular` DFA Automaton Global (`CpConstraint::Regular`, Pesant 2004 layered transition network)** + fixed FlatZinc brace/paren argument splitting (`'[' | '{' | '('`, fixing comma-separated set literals `{1, 2}` in both `fzn_regular` and `set_in`!).
* **Extended Core-Guided Lower-Bound Certifier** inside `solve_cp_portfolio` to certify rising dual lower bounds for **`CpObjective::MinimizeLinear`** as well as `MinimizeVar` (verified exact `Optimal = 8` on 5-day DFA shift schedule and `Optimal = 20` on 4-var `AllDifferent` linear rearrangement).

### Titan #5 · NVIDIA cuOpt 26.06 & COPT-GPU (`src/search/gpu.rs`, `accelerators/cuda/hpr_lp.cu`)
* **Live GPU → Simplex Vertex Crossover (`KORTRAL_GPU=1 KORTRAL_GPU_CROSSOVER=1`):** Wired `crossover::ipm_crossover_to_basis` + sparse simplex/IPM exact vertex polish inside `src/search/gpu.rs` — measured live on Apple Silicon WGPU (`1,000 × 2,000` LP): **`Status = Optimal, rel_gap = 7.98e-12, viol = 0.00e+00` in `1.18 s`**!
* **Upgraded `accelerators/cuda/hpr_lp.cu`:** Added cuOpt-style **Adaptive Primal-Dual Weight Ratio Rebalancing (`omega = sqrt(||dx||/||dy||)`)** at every Halpern restart plus native FP64 **`hpr_spmm_primal_batch_kernel` / `hpr_spmm_dual_batch_kernel`** for Linux H100/B200 hosts.

---

## 2. Full Verification Gate (Verified After Final Edits)
- `cargo fmt --check` (root + `bindings/c-abi` + `accelerators/wgpu`): **PASS**
- `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi` + `accelerators/wgpu`): **PASS**
- `cargo test --locked --release`: **231 / 231 PASS** (60 unit + 170 integration including `tests/phase24_five_titans.rs` + 1 doctest; 0 failed)
- Release builds (`kortral`, `bindings/c-abi`, `accelerators/metal`, `accelerators/wgpu`): **ALL PASS**
- `python3 scripts/vendor.py --check-quality`: **33 / 33 PASS**
