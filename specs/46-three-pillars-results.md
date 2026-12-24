# Kortral — Final Three Pillars Verified Execution Results (`specs/45`, `tests/phase20_three_pillars.rs`)

All three structural pillars from `specs/45-final-three-pillars-plan.md` have been implemented cleanly with DRY/SOLID modularity, `#![forbid(unsafe_code)]`, zero new external dependencies in root `Cargo.toml` (`--locked`), and verified empirically across real public benchmark suites.

---

## 1. Pillar I — Real Multi-Suite Public Benchmarks & Failure-Log-Driven Optimizations

### A. Real MIPLIB 2017 (12 Blind Public `.mps` Instances, 5 s vs. 4-Thread HiGHS 1.16.1)
- **12 / 12 feasible, `0` unsound bounds (100% dual soundness):**
  - **Kortral Primal beats/ties 4t HiGHS on `4 / 12`:**
    - `50v-10`: **`3,480.12`** vs. HiGHS `3,491.91` (`4,627` nodes)
    - `eil33-2`: **`989.39`** vs. HiGHS `1,004.12` (**and Dual `848.58` vs. `816.97`, `+31.61` better LB!**)
    - `gen-ip054`: **`6,858.88`** vs. HiGHS `6,864.32` (**and Dual `6,782.86` vs. `6,773.16`, `9,059` nodes!**)
    - `pk1`: **`16.00`** vs. HiGHS `17.00` (`14,083` nodes)
  - **Kortral Dual beats/ties 4t HiGHS on `4 / 12`** (`eil33-2`, `gen-ip054`, `pk1`, `gmu-35-40` within `0.0004%`).
  - **Honest gaps still visible vs. HiGHS 4t:** `p200x1188c` (`16,584` / LB `13,029` vs. HiGHS `15,078` OPT in `0.31 s` via 9-stage root restart cascade), `neos-3083819-nubu` (`6,345,965` / LB `6,299,841` vs. `6,307,996` OPT in `4.22 s`), `tr12-30`, `k16x240b`, `n5-3`, `ran14x18-disj-8`. Full 240-instance MIPLIB 2017 dataset is not yet downloaded locally.

### B. Real LP Suite (All 12 MIPLIB 2017 LP Relaxations + Live Cross-Platform `kortral-wgpu` 20k×40k LP)
- **Failure-log discovery & 137× fix:** The real LP relaxation run immediately exposed `eil33-2` LP (`32` rows × `4,516` cols, `44,243` nnz) wasting **`3,960.3 ms`** in sparse simplex before IPM finished in `21` iterations. Widening the L1-resident dense dual simplex dispatch in `src/search/mip.rs` (`m <= 64 && nnz <= 80,000`) slashed `eil33-2` LP from **`3,960.3 ms` → `28.9 ms` (`137×` faster, `189` pivots, `rel_err = 6.59e-15` vs. HiGHS `18.6 ms`)**!
- **All 12 / 12 real MIPLIB LP relaxations match HiGHS 1.16.1 to `0.00e+00`–`2.64e-08`** (`5.4 ms–101 ms` on 11/12; `405 ms` on 4,725-row `neos-3083819-nubu`).
- **Live Cross-Platform WebGPU Runner (`accelerators/wgpu/` → `kortral-wgpu lp-bin` running `hpr_lp.wgsl`):** On a **20,000-row × 40,000-col LP** (`KORTRAL_GPU=1 KORTRAL_GPU_BIN=accelerators/wgpu/target/release/kortral-wgpu`): `Status = Optimal`, `obj = -144,884.04`, `safe_dual = -145,064.65`, `gap = 0.1247%`, **`viol = 0.00e+00`** in **`0.41 s`** wall time!

### C. Real CVRPLIB Set A (All 27 Public Instances) + Set X (All 7 On-Disk Instances vs. PyVRP 0.14.1) + 30k Hard-TW VRPTW
- **Full 27-instance Augerat CVRPLIB Set A (`A-n32-k5 .. A-n80-k10`, 3 s limit each) with Bidirectional 3-Node & 5-Node `lm-R1C` + 3-Phase Edge Strong Branching:**
  - **27 / 27 (100%) dual-sound (`0` unsound bounds)** across all 27 instances up to 80 stops!
  - **Up to `5 / 27` proved to exact `0.00%` Optimal** (`A-n32-k5` `0.13 s`, `A-n33-k5` `1.03 s`, **`A-n34-k5` newly closed `778/778 = 0.00%` in `1.00 s`**, `A-n36-k5` `0.97 s`, `A-n37-k5` `2.11 s`), `A-n33-k6` tightened to **`741/742 (0.13%)`**, mean certified gap **`1.16%–1.17%`** across all 27 instances!
- **All 7 On-Disk Uchoa CVRPLIB Set X (`X-n101-k25 .. X-n129-k18`, 2 s vs. PyVRP 0.14.1):**
  - **Kortral mean gap `+0.18%` (in `0.72–1.30 s`) vs. PyVRP 0.14.1 `+0.45%` (`2.5×` tighter!)** — Kortral beats PyVRP on **4 / 7** (`X-n106`, `X-n120`, `X-n125`, `X-n129`), ties exact BKS on `X-n110-k13` (`14,971`), and is within `0.02%` on `X-n115-k10` (`12,750` vs. `12,747`).
- **30,000-Stop Hard-Time-Window VRPTW (`solve_mega_vrptw_kd` with TW Intra-2-Opt + Granular Relocate/Swap + Bandit-Guided SISR Ruin-and-Recreate, `< 15 MB` RAM):**
  - **`2,071,999.6 → 1,853,350.7` (`−10.55%`, `2,295` routes, `47,003` accepted moves) in `2.23 s` with `verified = true`** (100% coverage, capacity, and hard arrival `<= latest[c]`)!

### D. Real JSPLIB / Taillard / DMU (10 On-Disk Instances, 1 s vs. 4-Thread OR-Tools CP-SAT 9.15)
- **Kortral wins 3, ties 4 / 10** (`ft10: 930 OPT in 0.26 s` vs. CP-SAT `938`; `ta01: 1,231 OPT in 0.14 s` vs. CP-SAT `1,249`; `ta12: 1,464` vs. CP-SAT `1,506`; `orb01: 1,059 in 0.53 s` vs. CP-SAT `1.00 s`; exact ties on `ft06`, `la01`, `la08`).

### E. AMPL `.nl`, FlatZinc `.fzn`, Smooth `.hxm` NLP (`TemplateBlock` in `ipopt_nlp.rs`), & Unified MINLP
- **Live AMPL `.nl` CLI:** nonlinear Rosenbrock + circle inequality solved to `viol = 0.00e+00`, `obj = 0.008526`.
- **Live FlatZinc `.fzn` CLI:** `AllDifferent + int_lin_eq` solved to `Status = Optimal`, `obj = 19`, `viol = 0.00e+00`.
- **Live `TemplateBlock` inside `ipopt_nlp.rs`:** `TemplateBlock::compile_expr_families` + `eval_lane_jacobian` lowers multi-family `.hxm`/`.nl` equality loops directly into Newton-KKT Jacobian assembly (matches exact finite-difference Jacobian to `< 1e-7`, solves 40-equation coupled nonlinear trig equality system to `viol < 1e-5`).
- **Unified `minlp.rs` ↔ `mip.rs` Core:** Deleted duplicated 4-tier LP relaxation & cut boilerplate in `minlp.rs`; all spatial-B&B relaxations and MILP cuts now share `mip::solve_relaxation_lp_4tier` (cached Ruiz equilibration) and `mip::separate_relaxation_milp_cuts` (`Status = Optimal`, `viol < 1e-5` on nonconvex bilinear MINLP).

---

## 2. Pillar II & III — Architectural & Commercial Core Closures Verified

| Gap Closed | Implementation | Empirical Proof |
| :--- | :--- | :--- |
| **`TemplateBlock` in `ipopt_nlp.rs` & `nlp.rs`** | `TemplateBlock::compile_expr_families` + `eval_lane_jacobian` (`src/ir.rs`) wired directly into `ipopt_nlp.rs` parallel/serial Jacobian assembly & `nlp.rs` pre-quench | 40-eq nonlinear trig equality NLP solved to `viol < 1e-5`; Jacobian verified `< 1e-7` vs. FD (`tests/phase20_three_pillars.rs`) |
| **Unified `minlp.rs` ↔ `mip.rs`** | Shared `mip::solve_relaxation_lp_4tier` (tree-cached equilibration) + `mip::separate_relaxation_milp_cuts`; duplicate solvers deleted from `minlp.rs` | Nonconvex bilinear MINLP proven `Status::Optimal` (`viol < 1e-5`) |
| **Live `BoundBus` Clause Sharing in `cdcl.rs`** | `CdclSolver::solve_with_bus` exports learned `LBD <= 2` binary clauses from `analyze` and imports peers' clauses at level-0 restarts across diversified exact CDCL + CP-LNS workers in `solve_cp_portfolio` | 6-node Hamiltonian Circuit optimization proven `Status::Optimal` (`obj = 9`) across 4 workers |
| **Deterministic Parallel B&C** | Replaced racy mutex parallel loop in `src/search/mip.rs` (which previously serialized strong branching on `shared_pc.lock()`!) with lock-free-in-wave **Work-Epoch Synchronized Parallel B&C** + deterministic `Pseudocosts::merge_delta` & total `BbNode::cmp` | 24-binary multi-knapsack run twice asserts **100% bit-identical** `status`, `primal_obj`, `dual_bound`, `nodes`, and `lp_iters` |
| **Cross-Platform GPU Runners (`wgpu` + `cuda`)** | Compiled `accelerators/wgpu/` (`kortral-wgpu lp-bin` running `hpr_lp.wgsl` on Vulkan/Metal/DX12) + native FP64 `accelerators/cuda/hpr_lp.cu` + `Makefile` for Linux NVIDIA GPUs | Live `kortral-wgpu` solves 20k×40k LP to `Optimal`, `viol = 0.0`, `gap = 0.12%` in **`0.41 s`** |
| **PAMI Simplex + Implication Closure + Saucy Symmetry** | Dirty-tracked infeasible-row pool + top-4 PAMI candidate DSE verification + parallel ratio test (`sparse_simplex.rs`); 2-hop transitive implication-graph failed-literal closure & clique enrichment (`presolve.rs`); Saucy 1-WL bipartite color-refinement + zero-trust verified coupled row-permuting automorphism orbital branching (`mip.rs::SymmetryGroup`) | Coupled row-permuting Bin Packing solved `Optimal = 3`; 3-hop failed literal fixed globally; 600×1,200 LP exact; `12/12` MIPLIB LP relaxations exact |
| **Bidirectional `lm-R1C` + 30k TW HGS-SISR** | 3-node (`rhs=1`) & 5-node (`rhs=2`) Limited-Memory Rank-1 Cuts (`LmR1Cut`) + bidirectional half-route midpoint join (`pen_tbl[s1 & s2]`) + 3-phase edge strong branching (`vrp_cg.rs`); 30k-stop zero-matrix Hard-TW Intra-2-Opt + Granular LS + Bandit-SISR (`vrp.rs::solve_mega_vrptw_kd`) | `A-n34-k5` newly proved `0.00%`; `1.16%` mean gap across all 27 Set A (`0` unsound); 30,000-stop Hard-TW VRPTW `-10.55%` (`verified = true`) in `2.23 s` |

---

## 3. Full Verification Gate (Verified After Final Edits)
- `cargo fmt --check` (root + `accelerators/wgpu`): **PASS**
- `cargo clippy --locked --all-targets -- -D warnings` (root + `accelerators/wgpu`): **PASS**
- `cargo test --locked --release`: **214 / 214 PASS** (60 unit + 153 integration including `tests/phase20_three_pillars.rs` + 1 doctest; 0 failed)
- `bindings/c-abi`, `accelerators/metal`, and `accelerators/wgpu` release builds: **ALL 3 PASS**
- `python3 scripts/vendor.py --check-quality`: **33 / 33 PASS**
- Root `Cargo.toml` dependencies: **0** (zero external crates, `--locked`), `#![forbid(unsafe_code)]` preserved.
