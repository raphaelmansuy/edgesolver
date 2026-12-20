# ZZ Solver — Undisputed #1 December 2026 SOTA Cross-Fertilization & DRY/SOLID Architecture Blueprint

This blueprint synthesizes first-principles mathematical closures for **every remaining gap** against every December 2026 SOTA leader (**Gurobi 13, COPT 9.0, HiGHS 1.16, NVIDIA cuOpt 26.06, VRPSolver, PyVRP 0.14, Hexaly 16.0, OptalCP, OR-Tools CP-SAT 9.15, Huub, KNITRO 16, IPOPT/MA86, BARON 24, SCIP 9**) — emphasizing **cross-paradigm cross-fertilization** that single-paradigm commercial silos cannot easily replicate, organized under strict **DRY & SOLID** zero-duplication abstractions while preserving `#![forbid(unsafe_code)]` and zero external dependencies in root `Cargo.toml`.

---

## 1. Solver-by-Solver Gap Closure Matrix (First Principles + Cross-Fertilization)

### A. Closing the Gap vs. Gurobi 13 / COPT 9.0 / HiGHS 1.16 (General MILP — 240 MIPLIB 2017)
* **Why they still lead on hard fixed-charge/combinatorial MILPs (`p200x1188c`, `neos-3083819-nubu`, `n5-3`, `pg5_34`, `glass4`, `qap10`):**
  1. 35+ interacting presolve passes reaching fixed-point reduction (`4,725 → 388` rows on `neos-3083819-nubu`).
  2. Ultra-lean cut discipline (`15–30` strictly orthogonal binding cuts in the LP, immediate aging/eviction) paired with cascading root restarts (`9` consecutive restarts closing `p200x1188c` in `0.30 s`).
  3. True parallel minor-iteration PAMI simplex (batched Schur submatrix pivots before fused LU update).
  4. Full automorphism groups (arbitrary cycle lengths + packing/partitioning orbitopes + lex-leader cuts).
* **First-principles closures:**
  1. **Presolve 5.0 Fixed-Point Engine:** Row dominance, dual column dominance, probing-driven coefficient tightening (`x_j = 1 => a_ij` reduction), implied-integer detection, parallel row merging, and automatic root/tree inprocessing restarts whenever `>= 10%` of free integers fix.
  2. **Lean Cut-Pool Manager 4.0:** Global pool with cosine-orthogonality filtering (`cos < 0.7`), activity aging (evict after 3 slack solves), plus **Complemented Multi-Row Flow-Path MIR**, **RLT-1 Product Cuts**, and **Exact DP-Lifted Knapsack Covers**.
  3. **True PAMI Minor-Iteration Simplex:** Extract top-`P` (`P = 8`) leaving rows, solve minor pivots on the compact `P × P` Schur block in parallel, and apply ONE batched Forrest–Tomlin eta update.
  4. **Full Saucy/Bliss Partition Refinement + Orbitope Cuts:** Generalize `SymmetryGroup` from order-2 involutions to full permutation group generators + Kaibel–Pfetsch packing/partitioning orbitopes (`qap10`, coloring, scheduling).
* **Cross-fertilization unfair weapons:**
  * **CDCL/MaxHS Core-Guided Lower Bounding inside MILP:** Unify `presolve.rs` implications, `mip.rs` `BoundLit` Farkas nogoods, and `cdcl.rs` 2-watched literals into ONE `ImplicationAndClauseEngine`; on zero-LP-gap combinatorial MILPs (`pk1`, `markshare`, `qap10`), run a concurrent **MaxHS/OLL Unsat-Core Worker** over `BoundBus` to lift dual bounds where LP cutting planes are blind.
  * **Batched GPU `SpMM` Strong Branching (`A * X` for 32–64 probes simultaneously):** Load `A` from VRAM once across `64` right-hand-side/bound probes (`64×` higher arithmetic intensity than `SpMV`), evaluating `64` strong-branching candidates in `~1 ms`.

### B. Closing the Gap vs. NVIDIA cuOpt 26.06 & COPT-GPU (65 Mittelmann LPs)
* **Why they lead on massive LPs:** H100/B200 HBM3 (`3.3 TB/s`) FP64 adaptive-restart HPR-LP with primal-dual step-ratio rebalancing, GPU-side infeasibility ray detection, and fast crossover to a vertex basis.
* **First-principles closures:**
  1. Complete `accelerators/cuda/hpr_lp.cu` with **Primal-Dual Step Ratio Rebalancing** (`omega` updates at every restart), **GPU-side Farkas ray certification**, and **Batched `SpMM` (`spmm-batch-bin`)** for MILP strong branching & MINLP OBBT.
  2. **Hybrid GPU-HPR → Forrest–Tomlin Crossover (`crossover.rs`):** Feed GPU-converged `(x, y)` directly into superbasic-push crossover to certify exact `1e-12` vertex optimality on degenerate Mittelmann LPs.
  3. Live Linux H100/B200 CI benchmark loop across all 65 Mittelmann LPs.

### C. Closing the Gap vs. VRPSolver, PyVRP 0.14 & Hexaly 16.0 (100 CVRPLIB X + 10 AGS 30k)
* **Why VRPSolver still leads at 100–300 stops:** Exact Bucket-Graph labeling (`Q = 1,000+`), dynamic `ng`-set augmentation, and `50–150` active sparse `lm-R1C` cuts (vs. our current cap of `5`).
* **First-principles closures:**
  1. **True Bucket-Graph Labeling (Sadykov et al. 2021):** Partition `[0, Q]` into `B = 40..80` buckets holding exact Pareto lists `(true_load, rc)` — exact for arbitrary `Q = 10,000` even when `min_dem = 1`.
  2. **Dynamic `ng`-Set Augmentation (`DNG`):** Start with `|ng| = 0` and only add vertices `j` to `ng(i)` that actually lie on an active pricing cycle `i -> ... -> i`.
  3. **Sparse `100+` `lm-R1C` State Encoding:** Track ONLY cuts whose limited-memory set `M_k` contains current vertex `i` (`0–4` live cuts per node out of `100+` global 3-, 4-, 5-node cuts!).
  4. **Rich Industrial VRP Constraints in `Mega-HGS-SISR`:** Multi-trip, reload depots, driver shift breaks, prize-collecting, heterogeneous fleets at 30k scale.
* **Cross-fertilization unfair weapon:**
  * **Concurrent `HGS-SISR` ↔ Exact `BPC` ↔ Deterministic `MILP` Triad over `BoundBus`:** `HGS-SISR` continuously injects elite primal routes into BPC's column pool while dropping `UB` -> RCAF immediately deletes `95%+` of dead arcs -> Exact Route Enumeration completes `10×` earlier -> hands the compact Set-Partitioning MILP straight to our deterministic parallel `mip::solve_mip`!

### D. Closing the Gap vs. OR-Tools CP-SAT 9.15, Huub & OptalCP (100 MiniZinc + 332 JSSP)
* **Why they lead on broad MiniZinc & non-standard scheduling:** CP-SAT embeds an incremental LP propagator inside SAT, runs 16–25 orthogonal workers (LP-LCG, Core-Guided, Probing, 10+ LNS), and supports rich global propagators (`diffn`, `regular/automaton`, `lex_less`, optional-interval `cumulative`).
* **First-principles closures & cross-fertilization:**
  1. **Pluggable `TheoryPropagator` Trait in `cdcl.rs`:**
     * **`LinearLpTheory` (Cross-Fertilization from `sparse_simplex.rs`!):** Incremental dual simplex propagator inside CDCL emitting exact Farkas 1-UIP conflict clauses and reduced-cost domain-filtering explanations!
     * **`SchedulingProofTheory` (Cross-Fertilization from `shop::proof`!):** Plugs our world-class Carlier–Pinson / Vilím edge-finding & congestion envelopes directly into CDCL with minimal nogood explanations for optional intervals and SDST!
     * **Missing FlatZinc Globals:** `diffn` (2D non-overlapping rectangles), `regular`/`automaton` (layered DAG encoding), `lex_less`, `count_eq`, optional-interval `cumulative`.
  2. **12-Worker Orthogonal CP Portfolio over `BoundBus` 3.0:** LP-LCG, Core-Guided (`OLL`), Default CDCL, Flipped-Phase CDCL, Probing/Fixed-Search, and 7 Adaptive LNS workers sharing unit/binary clauses, global bounds, and incumbents.

### E. Closing the Gap vs. KNITRO 16 & IPOPT (HSL MA57/MA86) (47 AMPL-NLP & 100k AC-OPF)
* **Why they lead on dense/3D KKT & degenerate NLPs:** BLAS-3 supernodal assembly (`DGEMM`/`DSYRK`) inside MA57/MA86/PARDISO (`3×–8×` higher dense-front FLOP/s) and seamless Interior-Point ↔ Active-Set SQP crossover.
* **First-principles closures & cross-fertilization:**
  1. **Full 2nd-Order `TemplateBlock` HVP:** Extend `TemplateBlock` from residuals + Jacobians to exact **Forward-Over-Reverse Hessian-Vector Products**, eliminating 100% of `Model` DAG traversal on large loop-structured `.hxm`/`.nl` models.
  2. **Cache-Blocked 8×8 Safe-Rust Supernodal Micro-Kernels + Optional Isolated BLAS-3 Plugin:** Fixed-size `[f64; 8]` tiled panels auto-vectorizing to NEON/AVX-512 in safe Rust, plus an optional out-of-process/feature-gated BLAS-3 front accelerator (`accelerators/blas3`) keeping root `#![forbid(unsafe_code)]`.
  3. **KNITRO-Style Barrier-IPM → Active-Set SQP Crossover:** Run globally convergent Barrier-IPM until active set stabilizes (`mu < 1e-4`), then switch cleanly to exact-Hessian Active-Set SQP for quadratic 2-step `1e-12` convergence even under LICQ failure.

### F. Closing the Gap vs. BARON 24 & SCIP 9 (200+ MINLPLib)
* **Why they lead on general nonconvex MINLP:** Single unified MILP+MINLP branch-and-cut tree, broader convex-hull library (4+ multilinear, signomial, odd/even monomial, composite convexity detection), and tree-wide aggressive OBBT.
* **First-principles closures & cross-fertilization:**
  1. **True Single-Tree Generic `WorkEpochTree<B: RelaxationBackend>`:** Both `MilpBackend` and `MinlpBackend` run on the **EXACT SAME** deterministic work-epoch branch-and-cut engine — MINLP automatically inherits warm-started Forrest–Tomlin dual simplex, 1-UIP Farkas nogoods, Reliability Pseudocosts, Saucy Symmetry, RINS/Proximity, Lean Cut-Aging, Lazy Callbacks, and VIPR proofs with zero duplicated B&B code!
  2. **Modular `ConvexEnvelope` Trait Library:** Bilinear McCormick, Meyer–Floudas trilinear (`x*y*z`), Tawarmalani–Sahinidis fractional (`(a^Tx+b)/(c^Tx+d)`), exact odd-monomial (`x^3`, `x^5`) tangent-secant hull, signomial power-cone cuts, spectral $\alpha$-BB, perspective cones, and dynamic Shor SDP cuts.
  3. **Batched GPU `SpMM` Tree-Wide OBBT:** Solve `256` OBBT bound-tightening LPs per node in `~1 ms` on GPU, collapsing spatial-BB tree sizes `10×–50×`.

---

## 2. DRY & SOLID Perfection Architecture (6 Composable Core Layers)

To guarantee adding power **reduces** code duplication and maintenance complexity:

| Core Module / Trait | Single Responsibility (SOLID) | Consumed By (DRY Reuse) |
| :--- | :--- | :--- |
| **`core::matrix`** (`SparseMatrix`, `Equilibration`, `TemplateBlock`) | Sparse CSR/CSC storage, incremental bound/row views, Ruiz equilibration, SoA loop IR (value + Jacobian + 2nd-order HVP) | Simplex, IPM, GPU HPR, Presolve, IIS, IPOPT, SQP, MINLP |
| **`core::clauses`** (`BoundLit`, `WatchedClauseDb`, `ImplicationGraph`) | `O(1)` 2-watched-literal propagation, 1-UIP conflict analysis, transitive failed-literal closure, Bron–Kerbosch cliques | Presolve 5.0, MILP Farkas nogoods, MINLP nogoods, CP-SAT/LCG |
| **`core::tree`** (`WorkEpochTree<B: RelaxationBackend>`) | Lock-free-in-wave deterministic parallel B&C, Reliability Pseudocosts, Saucy Orbital Branching, Lazy Callbacks, `BoundBus` 3.0 | General MILP, Unified Spatial MINLP, Exact BPC VRP |
| **`core::cuts`** (`CutSeparator` trait + `CutPool`) | Orthogonal cosine filtering, efficacy scoring, activity aging, cut eviction across ALL linear, semidefinite, nonlinear & routing cuts | MILP, MINLP, BPC VRP, LP-LCG CP |
| **`core::propagator`** (`TheoryPropagator` trait) | Clean explanation-generating CP propagators (`LinearLpTheory`, `SchedulingProofTheory`, `Cumulative`, `AllDiff`, `Diffn`, `Regular`, `Circuit`) | `CdclSolver` & 12-worker CP portfolio |
| **`core::accel`** (`AccelProtocol` IPC + `Certificate` trait) | Zero-unsafe IPC boundary to `accelerators/{metal,wgpu,cuda,blas3}` (`lp-bin`, `spmm-batch-bin`, `ldl-front-bin`) + universal VIPR/DRAT/BPC proof emission | All engines, CLI, C-ABI, Python/Julia bindings |

---

## 3. Execution Order Driven Strictly by Full 7-Suite Nightly Failure Logs
1. **Wave 1 (Empirical Truth Machine):** Mirror all 7 full official public suites (`240` MIPLIB, `65` Mittelmann LP, `47` AMPL-NLP, `100` MiniZinc, `100` CVRPLIB X + `10` AGS 30k, `332` JSSP, `200+` MINLPLib) into nightly CI (`scripts/full-7suite-ci.py`) and sort every engineering sprint strictly by the worst failure/gap logs.
2. **Wave 2 (Core Unification — DRY/SOLID Foundation):** Extract `core::{matrix, clauses, tree, cuts, propagator}` so MILP + MINLP run on ONE deterministic `WorkEpochTree`, and `LinearLpTheory` + `SchedulingProofTheory` plug into ONE `CdclSolver`.
3. **Wave 3 (Commercial Core Dominance):** Presolve 5.0 + PAMI minor-iteration LU + Full Saucy/Orbitopes (MILP `190–225/240`), Dynamic Bucket-Graph + `DNG` + Sparse `100+` `lm-R1C` + concurrent HGS-BPC triad (VRPSolver parity at 150–300 stops).
4. **Wave 4 (Silicon & GPU Unfair Advantage):** Batched GPU `SpMM` for 64-probe strong branching & 256-LP OBBT, `TemplateBlock` 2nd-order HVP + 8×8 safe-SIMD supernodal $LDL^T$ + IPM→SQP crossover, and live Linux H100/B200 CUDA certification vs. cuOpt 26.06.
5. **Wave 5 (Zero-Friction Production Polish):** Pre-built PyPI wheels (`zz-solver`), native Julia `MathOptInterface.jl`, stateful `SolverSession` warm-start persistence, lexicographic multi-objective API, and universal proof certification.
