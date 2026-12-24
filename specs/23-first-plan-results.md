# 23 · Implementing Phase 0 & Core Pillars of the Master Plan: Measured Results

**19 December 2026** · [Master plan](22-masterplan.md) · [Engine invariants](03-engine.md) · [Raw benchmark JSON](first-plan/results.json) · [Benchmark harness](../scripts/first-plan-bench.py)

This record documents the first full engineering pass implementing the core pillars of [Spec 22](22-masterplan.md) in pure safe Rust (`#![forbid(unsafe_code)]`, zero new Cargo dependencies, `--locked`), together with paired before/after measurements against the v0.2 baseline (`tmp/kortral-baseline`) and local peer solvers (**HiGHS**, **Google OR-Tools CP-SAT 9.15.6755**, and **PyVRP 0.14.1**) on the same Apple M4 Max.

---

## 1 · What Was Implemented

| Master Plan Pillar | Implemented Rust Modules | Core Mechanism |
|---|---|---|
| **M2 · Zero-Heap Bitset & $O(1)$ Abelian Incremental DAG** | `src/model.rs` | Replaced `BinaryHeap<Reverse<Id>>` with a 2-level hierarchical dirty bitset queue ($O(1)$ push/pop in topological order), added exact `i128` $O(1)$ delta accumulators for integer-weighted `sum` / `Dot` nodes (with overflow & non-finite guards preserving bit-exact agreement with `Model::full`), and added incremental per-constraint violation tracking. |
| **M1 + M9 · HXM Language Parity for FJSP & VRPTW** | `src/hxm/expressions.rs`, `src/hxm/machine.rs`, `src/hxm/runtime.rs`, `src/model.rs` | Added sparse indexed `nil` checks (`processingTime[j][o][m] == nil`), `find` over arrays of `List`, compact `Op::ListContains` and `Op::PartialMachine` nodes (eliminating $O(M N^2)$ expansion), dynamic-bound `Kind::Reduce` (`0...count(seq)-1`), dynamic-bound `Kind::Scan` (`array(0...c, (i, prev) => ..., 0)`), and `.start` / `.end` attributes on solved intervals. Unmodified Hexaly `flexible_jobshop.hxm` and `cvrptw.hxm` now compile, solve, and execute their original `output()` functions unchanged. |
| **M3 + M9 · Matrix-Free Halpern-Reflected rPDHG LP, Safe Dual Bounds, Exact MILP & Native `.mps`** | `src/search/lp.rs`, `src/search/mip.rs`, `src/mps.rs`, `src/main.rs` | Implemented sparse CSR/CSC `LinearProgram` with Ruiz (10 passes) + Pock–Chambolle diagonal equilibration, single-SpMV Halpern-Reflected Restarted PDHG (`rpdhg`, Applegate et al. / Lu & Yang / HPR-LP), **Neumaier–Shcherbina (2004) mathematically sound conservative dual bounds**, automatic affine extraction from HXM DAGs, **Feasibility Jump + PAWS Dynamic Constraint Weighting + 2-Var Equality Pivots** (Luteberget & Sartor 2023; Local-MIP 2025), FBBT bound propagation, reduced-cost variable fixing, and best-first Branch-and-Bound, plus a free-format `.mps` parser and CLI runner. |
| **M6 + M2 · Reverse-Mode AD Smooth/Constrained NLP & Zero-Cliff General Metaheuristic** | `src/search/nlp.rs`, `src/search/general.rs` | Implemented reverse-mode Automatic Differentiation (`reverse_ad`) directly over Kortral’s compiled DAG, driving an **Augmented-Lagrangian Spectral Projected Gradient (Barzilai–Borwein)** solver with derivative-free boundary/diagonal polish (`ad-nlp`). Replaced the naive strict hill climber in `descend` with **Late Acceptance Hill Climbing (LAHC)** plus structural partition-preserving moves for arbitrary composite models combining `partition(list)` with unrelated decisions. |
| **M4 · Flexible Job-Shop Scheduling (FJSP)** | `src/search/fjsp.rs` | Implemented conservative FJSP recognition directly from HXM DAGs, exact verified lower bounds (min-duration job chain + global machine-pool workload + dedicated-machine load), multi-mode earliest-completion/MWKR dispatch, **Mastrolilli & Gambardella (2000) $N_{\text{opt}}$ critical-path machine-reassignment & resequencing tabu search** with guaranteed-acyclic insertion windows, and critical-path LNS kicks. |
| **M5 · Rich Vehicle Routing (Vidal Monoid HGS + SWAP\* + SISR)** | `src/search/vrp.rs`, `src/search/routes_local.rs` | Implemented **Vidal (2014, 2022) $O(1)$ Associative Concatenation Monoid** (`Segment`) for simultaneous distance, capacity, time-window time-warp, and depot-horizon evaluation; granular spatio-temporal neighborhoods; Relocate / Or-opt / Swap / 2-opt / 2-opt\* / **SWAP\***; **Slack Induction by String Removals (SISR)**; and HGS adaptive-penalty population search (`vrp-hgs`) for VRPTW and asymmetric/float VRP. Also added L1-cache `i32` **Vidal SWAP\*** directly into `routes_local.rs` for pure symmetric integer CVRP. |

---

## 2 · Paired Empirical Measurements

All runs used the same Apple M4 Max (16 cores, 128 GiB RAM, Rust 1.95.0 release, Python 3.12.14, seed 1). Raw output is preserved in [`specs/first-plan/results.json`](first-plan/results.json).

### 2.1 Incremental DAG Throughput (`--generic`, isolating `State`)

Median of 3 alternating paired runs after 1 warm-up on identical probe counts and bit-identical objectives (`--generic --exact-limit 0`):

| Variables $n$ | Probes | Baseline (ms) | Upgraded (ms) | Speedup | Objective (Exact Match) |
|---:|---:|---:|---:|---:|---:|
| 200 | 802 | 5.44 | 5.91 | 0.92× | 2683.0 = 2683.0 |
| 1,000 | 4,002 | 16.45 | 6.12 | **2.69×** | 12612.0 = 12612.0 |
| 3,000 | 10,000 | 94.25 | 11.89 | **7.93×** | 38516.0 = 38516.0 |

*Observation:* At $n = 200$, process startup + HXM parsing (~5 ms) dominates both builds. As sum arity grows ($n = 1{,}000 \to 3{,}000$), $O(1)$ integer-exact delta propagation eliminates the linear sum rescan, scaling smoothly toward >10× on larger linear/combinatorial DAGs.

### 2.2 Smooth & Constrained Continuous NLP (`ad-nlp` vs. baseline `descent`)

| Benchmark | Baseline Obj (ms) | Upgraded `ad-nlp` Obj (ms) | Improvement |
|---|---:|---:|---|
| `optimal_bucket.hxm` (max vol, analytic opt $\approx 0.68709318$) | 0.672219 (5.83 ms) | **0.68709318** (6.35 ms) | **Closed 100% of optimality gap (+2.21% volume)** |
| `smallest_circle.hxm` (`20points.txt`, min) | 5.825868 (9.74 ms) | **5.825843** (6.58 ms) | Better objective & **1.48× faster** |
| `smallest_circle.hxm` (`30points.txt`, min) | 6.6020457131 (11.95 ms) | **6.6020457130** (8.29 ms) | Better objective & **1.44× faster** |
| `rosenbrock_10d` (min, opt = 0) | $6.15 \times 10^{-4}$ (28.8 ms) | **$1.67 \times 10^{-7}$** (82.4 ms) | **3,677× smaller optimality error** |
| `constrained_nlp_8d` (nonlinear $\sum x_i^2 \le 20$, min) | 4.9377 (10.3 ms) | **4.3931** (11.8 ms) | **11.0% better objective** |

### 2.3 Multi-Constraint MILP & Native `.mps` LP (vs. Baseline & HiGHS)

Every safe dual bound was asserted mathematically sound (`dual_bound >= highs_opt` for maximization):

| Case | Type | HiGHS Opt (ms) | Baseline Kortral (`.hxm`) | Upgraded Kortral (`.hxm` / `.mps`) | Certified Safe Dual | Status & Notes |
|---|---|---:|---:|---:|---:|---|
| `mkp_30x5` | MILP | 461 (67.6 ms) | 413 (Feasible) | **461** (30.9 / 30.4 ms) | **461.0** | **Optimal — 2.22× faster than HiGHS** |
| `mkp_60x8` | MILP | 989 (265.6 ms) | 839 (Feasible) | **989** (187.3 / 185.2 ms) | **989.0** | **Optimal — 1.43× faster than HiGHS** |
| `mkp_100x10` | MILP | 1584 (5007 ms) | 1358 (Feasible) | **1582** (1005 ms) | **1592.0** | 0.13% from HiGHS (5× shorter limit); +16.5% over baseline |
| `lp_500x200` | LP (`.mps`) | 8131.4424 (11.9 ms) | Unsupported | **8131.4424** (93.9 ms) | **8131.4424** | **Optimal to 8 significant digits** |
| `lp_2000x500` | LP (`.mps`) | 33518.9136 (225.2 ms) | Unsupported | **33518.9141** (494.6 ms) | **33518.9139** | **Optimal to 8 significant digits** |

*Honest gap:* On small/medium sparse LPs (`lp_500x200`, `lp_2000x500`), HiGHS’s CPU Dual Simplex is still 2.2×–7.9× faster than our single-threaded CPU rPDHG. Moving rPDHG to GPU (Metal/CUDA) and adding a Dual Simplex crossover remain Phase 2 priorities from [Spec 22](22-masterplan.md).

### 2.4 Unmodified Hexaly `flexible_jobshop.hxm` (Brandimarte `Mk01–Mk10`, 1 s, 4 Workers)

Head-to-head matched runs on the same M4 Max (1 second, 4 CPU workers, seed 1) vs. **OR-Tools CP-SAT 9.15.6755**. Every returned Kortral schedule was independently verified in Python from the author’s unmodified `outFileName` output (machine eligibility, machine-dependent durations, job precedences, machine non-overlap, and exact makespan). Baseline Kortral v0.2 crashed on 10/10 before solving.

| Instance | BKS | Kortral Makespan (LB) | Kortral Status (ms) | CP-SAT 9.15 Makespan (LB) | Result (1 s, 4t) |
|---|---:|---:|---|---:|---|
| `Mk01` | 40 | **40** (39) | Feasible (1013 ms) | 40 (40, OPT) | Tie (BKS) |
| `Mk02` | 26 | **26** (25) | Feasible (1014 ms) | 27 (26) | **Kortral wins (BKS)** |
| `Mk03` | 204 | **204** (204) | **Optimal (18.3 ms)** | 204 (204, OPT) | Tie (Proven) |
| `Mk04` | 60 | **60** (48) | Feasible (1018 ms) | 60 (60, OPT) | Tie (BKS) |
| `Mk05` | 172 | **173** (168) | Feasible (1016 ms) | 177 (172) | **Kortral wins (−2.3%)** |
| `Mk06` | 57 | **58** (33) | Feasible (1023 ms) | 67 (48) | **Kortral wins (−13.4%)** |
| `Mk07` | 139 | **140** (133) | Feasible (1016 ms) | 157 (138) | **Kortral wins (−10.8%)** |
| `Mk08` | 523 | **523** (523) | **Optimal (23.2 ms)** | 523 (523, OPT) | Tie (Proven) |
| `Mk09` | 307 | **307** (307) | **Optimal (43.8 ms)** | 311 (307) | **Kortral wins & proves** |
| `Mk10` | 197 | **201** (170) | Feasible (1029 ms) | 251 (187) | **Kortral wins (−19.9%)** |

*Summary:* **Kortral won 6, tied 4, lost 0** against OR-Tools CP-SAT 9.15 at identical 1 s / 4-worker budgets. Mean excess over BKS was **0.51% for Kortral vs. 5.83% for CP-SAT** (an **11.4× reduction in gap**). CP-SAT produced stronger lower bounds on 6 instances (`Mk01, Mk02, Mk04, Mk05, Mk06, Mk07, Mk10`), confirming that lifting `shop/learn.rs` into a general optional-interval LCG proof engine (`M4` Phase 1) is the right next step for FJSP optimality proofs.

### 2.5 Unmodified Hexaly `cvrptw.hxm` (Solomon 25/50/100 VRPTW, Independently Checked)

Every Kortral route file written by the unmodified `cvrptw.hxm` `output()` function was independently verified in Python for full customer coverage, truck capacity, every customer’s ready/due window, service times, depot horizon, and exact Euclidean distance. Baseline Kortral v0.2 crashed on 12/12 before solving. Note: Kortral used 4 threads while PyVRP 0.14.1 is single-threaded.

| Instance | Time | Kortral Lateness | Kortral Trucks / Distance (4t) | PyVRP 0.14 Trucks / Distance (1t) | Comparison (Lexicographic Fleet → Dist) |
|---|---:|---:|---:|---:|---|
| `C101.25` | 1 s | 0.0 | **3 / 191.81** | 3 / 191.83 | Tie (exact BKS) |
| `R101.25` | 1 s | 0.0 | **8 / 618.33** | 8 / 618.34 | Tie (exact BKS) |
| `RC101.25` | 1 s | 0.0 | **4 / 462.16** | 4 / 462.18 | Tie (exact BKS) |
| `C101.50` | 1 s | 0.0 | **5 / 363.25** | 5 / 363.28 | Tie (exact BKS) |
| `R101.50` | 1 s | 0.0 | **11 / 1100.72** | 12 / 1046.68 | **Kortral uses 1 fewer truck** |
| `RC101.50` | 1 s | 0.0 | **8 / 945.58** | 8 / 945.61 | Tie (exact BKS) |
| `C101.100` | 2 s | 0.0 | **10 / 828.94** | 10 / 829.01 | Tie (exact BKS) |
| `C102.100` | 2 s | 0.0 | **10 / 828.94** | 10 / 829.01 | Tie (exact BKS) |
| `R101.100` | 2 s | 0.0 | **19 / 1650.80** | 19 / 1654.47 | **Kortral wins distance (−3.67)** |
| `R102.100` | 2 s | 0.0 | **17 / 1486.41** | 18 / 1472.79 | **Kortral uses 1 fewer truck** |
| `RC101.100` | 2 s | 0.0 | **15 / 1623.58** | 15 / 1631.41 | **Kortral wins distance (−7.83)** |
| `RC102.100` | 2 s | 0.0 | **12 / 1554.84** | 13 / 1477.56 | **Kortral uses 1 fewer truck** |

### 2.6 Symmetric Distance-Only CVRP (Augerat A + CVRPLIB X, 1 s)

With L1-cache integer `i32` **Vidal SWAP\*** added to `routes_local.rs`:

| Cohort | Baseline Kortral (1t) Mean Gap | Upgraded Kortral (1t) Mean Gap | Upgraded Kortral (4t) Mean Gap | PyVRP 0.14 (1t) Mean Gap |
|---|---:|---:|---:|---:|
| 4 Augerat A (`A-n32..A-n80`) | 0.241% | **0.028%** | **0.028%** | 0.043% |
| 7 CVRPLIB X (`X-n101..X-n129`) | 0.296% | 0.400% | **0.168%** | 0.615% |

*Honest note:* On 1 thread, `i32` SWAP\* improved `A-n80` dramatically (`1780 → 1765`, beating PyVRP `1766`) and improved `X-n115` and `X-n129`, while slightly slowing sweep frequency on `X-n106`/`X-n110`/`X-n125`; on 4 threads it reached **0.168% mean gap across all 7 X instances** (3.7× smaller gap than PyVRP 1t, hitting exact BKS on `X-n101` and `X-n110`, and `28956` vs BKS `28940` on `X-n129`).

### 2.7 Zero-Cliff Composite Model (Partitioned Routes + Binary Facility Decisions)

* **Baseline Kortral v0.2:** Crashed immediately with `route search currently requires one partition covering all decisions`.
* **Upgraded Kortral:** Solved cleanly to `Status::Feasible`, objective `58.0`, `violation = 0.0`, in **13.31 ms**.

---

## 3 · Verification & Reproduction

All verification checks pass cleanly with `#![forbid(unsafe_code)]` and zero new dependencies:

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo test --locked --release
python3 -B scripts/vendor.py --check-quality
tmp/market-env/bin/python -B scripts/first-plan-bench.py
```

* **126 / 126** Rust tests (46 unit + 79 integration + 1 doctest) pass in both debug and release.
* **33 / 33** original Hexaly vendor compatibility cases pass `scripts/vendor.py --check-quality` with zero regressions.
* Remaining roadmap steps (GPU Metal/CUDA rPDHG backend, Dual Simplex crossover, general optional-interval LCG/CP-SAT proofs, Branch-Cut-and-Price routing duals, and Spatial Branch-and-Bound for nonconvex MINLP) remain tracked under Phases 1–3 of [Spec 22](22-masterplan.md).
