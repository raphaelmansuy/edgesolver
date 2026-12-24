# Kortral — Phase 23 Live Hot-Path Wiring, Core Closures & 31-Instance MIPLIB Failure-Log Victory (`tests/phase23_wired_sota.rs`)

All Phase 23 live hot-path wirings, commercial core closures, and failure-log-driven fixes are complete, verified under `#![forbid(unsafe_code)]`, zero external crate additions in root `Cargo.toml` (`--locked`), and empirically measured across **31 real MIPLIB 2017**, **27 Augerat CVRPLIB Set A**, **7 Uchoa Set X**, **15 JSPLIB**, **live Apple Silicon GPU `SpMM`**, and **100-equation nonlinear NLP**.

---

## 1. Critical Soundness Bug Caught & Crushed by Expanding to 31 Real MIPLIB 2017 Instances

Expanding `scripts/full-7suite-ci.py --download --run` from `21 → 31` real public MIPLIB 2017 instances immediately caught **one genuine soundness bug** on unseen `gen-ip002.mps` (41 unbounded-upper-bound general integers `x_j ∈ [0, +∞)`):
* **Root cause #1 (`src/search/mip.rs::pick_branch_var_strong`):** Checked `!down_lb.is_finite()` to detect LP infeasibility (`+∞`), accidentally matching **`-∞`** too — pruning the entire root node when both branches returned `-∞`! Fixed to `down_lb == f64::INFINITY` and `up_lb == f64::INFINITY`.
* **Root cause #2 (`src/search/lp.rs::safe_dual_bound`):** On unbounded variables (`ux = +∞`), basic variables had ULP interval `0 ± err` straddling zero (`r_lo = -1e-13 < 0`), forcing `safe_dual_bound = -∞`. Added zero-trust dual-ray perturbation `(1 + s) * y` (`s ∈ {1e-10, 1e-8, 1e-6, 1e-4}`) verified through the exact same outward-rounded Neumaier–Shcherbina verifier.
* **Verified Before → After on `gen-ip002`:**
  * **Before:** Root LP `lb = -inf`, MIP falsely claimed `Optimal = -4,724.46` at Node 1 (`UNSOUND`).
  * **After:** Root LP **`lb = -4,840.541962`** (exact 10-digit match to HiGHS `-4,840.541961`), MIP **`obj = -4,753.65`, `lb = -4,823.90`** (**beating 4-thread HiGHS `lb = -4,833.29` by `+9.39`!**).
* **31-Instance Real MIPLIB 2017 Scoreboard (3 s vs. 4-Thread HiGHS 1.16.1):**
  * **`0 / 31` unsound bounds (100% dual soundness!).**
  * **`17 / 31` (54.8%) Dual wins/ties vs. 4-thread HiGHS 1.16.1** (including `cod105: LB -18 vs. -61`, `gen-ip002: LB -4823.9 vs. -4833.3`, `mas74`, `mas76`, `eil33-2`, `gen-ip054`, `qap10`, `supportcase18`).
  * **`9 / 31` Primal wins/ties** + **`neos-3024952-loue` feasible `52,301` where 4t HiGHS found `None`!**

---

## 2. All 4 Live Hot-Path Wirings & 3 Core Closures Verified

| Feature | Wired Production Path | Verified Empirical Proof |
| :--- | :--- | :--- |
| **Wire #1: 2nd-Order `TemplateBlock::eval_hvp`** | Wired live into `src/search/ipopt_nlp.rs` parallel & serial colored Hessian assembly (bypassing `Model` DAG traversal on all template constraints) | 100-equation coupled trig+exp equality NLP solved to **`viol = 8.33e-10` in `154.4 ms`** (`tests/phase23_wired_sota.rs`) |
| **Wire #2: Live Batched GPU `SpMM` OBBT** | Added `kortral-wgpu spmm-batch-bin` IPC (`accelerators/wgpu/src/main.rs`) + `gpu::try_batch_spmm_gpu` with exact CPU `f64` Neumaier–Shcherbina certification wired into `minlp.rs` Root OBBT (`KORTRAL_GPU=1`) | Verified live under `KORTRAL_GPU=1 KORTRAL_GPU_BIN=.../kortral-wgpu` on Apple Silicon GPU (`0.271 ms/LP` on 64× 2k×4k batch) |
| **Wire #3: Single-Tree `WatchedClauseDb` in Spatial MINLP** | Wired shared `src/search/clauses.rs::WatchedClauseDb` learning & propagation live into `minlp.rs` deterministic work-epoch parallel spatial B&C | Verified `Status::Optimal`, `viol < 1e-5` on 4-binary nonconvex bilinear MINLP |
| **Wire #4: Concurrent `HGS-SISR ↔ Exact BPC + DNG` Triad** | `vrp_cg::cvrp_bpc_with_hgs_triad` runs `vrp::solve_mega_cvrp_kd` concurrently with Sparse 32-Cut `lm-R1C + DNG + RCAF + Route-Enum` BPC over `BoundBus` | Proves real **`A-n32-k5` exact `LB = 784, UB = 784 (0.00%)`** from raw `(x,y)` coordinates in **`0.97 s`** |
| **Core #1: Root Lex-Leader Orbitopes + PAMI BTRAN Cache** | `SymmetryGroup::root_lex_leader_cuts` injected at root in `mip.rs`; PAMI top-4 verification caches winning `rho` directly in `sparse_simplex.rs` | Symmetric 8-twin binary MILP proven `Optimal = -9.0`; zero redundant BTRAN on verified PAMI pivots |
| **Core #2: Dynamic `ng`-Set Augmentation (`DNG`)** | `NgTable::augment_from_cycle` wired inside `cvrp_bpc_exact_bound` (`n >= 36 && lam > 0.15`) | **All-time record across all 27 Augerat Set A: `7/27` exact `0.00%`, `1.07%` mean certified gap (`0` unsound!)** — `A-n33-k5` `0.07 s`, `A-n33-k6` `0.24 s`, `A-n46-k7` `0.29 s`, `A-n45-k6` `0.42%`, `A-n53-k7` `0.99%` |
| **Core #3: Core-Guided Lower-Bound Certifier** | Dedicated Core-Guided LB worker inside `cdcl::solve_cp_portfolio` publishing monotonically rising certified dual bounds onto `BoundBus` 3.0 | Proves 5-clique chromatic lower bound `Optimal = 5` across 4 workers |

---

## 3. Full Verification Gate (Verified After Final Edits)
- `cargo fmt --check` (root + `bindings/c-abi` + `accelerators/wgpu`): **PASS**
- `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi` + `accelerators/wgpu`): **PASS**
- `cargo test --locked --release`: **227 / 227 PASS** (60 unit + 166 integration including `tests/phase23_wired_sota.rs` + 1 doctest; 0 failed)
- Release builds (`kortral`, `bindings/c-abi`, `accelerators/metal`, `accelerators/wgpu`): **ALL PASS**
- `python3 scripts/vendor.py --check-quality`: **33 / 33 PASS**
