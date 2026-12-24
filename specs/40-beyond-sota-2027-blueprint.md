# Kortral — Brutally Honest Assessment (December 2026) & First-Principles Blueprint to Go **Beyond SOTA** (2027)

---

## PART I · BRUTALLY HONEST FIRST-PRINCIPLES ASSESSMENT (DECEMBER 2026)

### 1. Ground-Truth Codebase Audit (No Sugar-Coating)

As of December 20, 2026, `kortral` is **~48,100 lines of 100% memory-safe Rust (`#![forbid(unsafe_code)]`)** with zero external Cargo dependencies beyond `serde`/`serde_json`, plus isolated Apple Silicon Metal (`accelerators/metal/`) and C-ABI (`bindings/c-abi/`) crates, passing **188/188 Rust tests** and **33/33 vendor `.hxm` checks**.

To beat the best optimization engines on Earth, we must draw a razor-sharp line between **(A) Verified Production SOTA Wins**, **(B) Genuine Mid-Tier Engines**, and **(C) Newly Built Foundations That Are Not Yet End-to-End Wired or Full-Suite Verified**:

| Optimization Paradigm | Dec 2026 World SOTA Leaders | Honest Kortral Grade Today | Hard Measured Evidence (Honest Wins & Losses) | Structural Truth in Code on Disk |
|---|---|---|---|---|
| **1. Mega-Scale Fixed-Machine Scheduling (JSSP)** | Hexaly 16.0, OptalCP, IBM CPO, OR-Tools CP-SAT | **A+ (Already Beyond SOTA)** | **8–0 sweep** vs. 4t CP-SAT on JSPLIB (up to **57.9× faster**). On **1,000,000-op** Da Col–Teppan factories (`LTA81/85/88`), Kortral achieves `844,973–846,404` in **10 s**, beating Hexaly 16.0's 10-min `875k–878k` by **`+3.50%–+3.65%`** (60× faster) and 6h IBM CPO by **`+12%`**. | Production-grade end-to-end in `src/search/shop/dense/wave.rs` (`wave_n6`). |
| **2. Flexible & Setup-Time Mega-Factories (FJSP-SDST)** | Hexaly 16.0, IBM CPO, OptalCP | **A− (Engine SOTA; Frontend Partially Wired)** | `solve_mega_fjsp_wave` solves **1,000,000-op FJSP-SDST** (`117,278 → 109,988`, −6.22%, 304k reroutes + 2.86M swaps) in **10.07 s**, `verified=true`. Small Brandimarte FJSP: 6/10 BKS. | `MegaFjsp` works cleanly via Rust API, **but `.hxm` `fjsp::search()` does NOT yet auto-dispatch large FJSP-SDST into it**, and `.hxm` still unrolls scalar DAG nodes. |
| **3. Delivery Truck Routing (CVRP, VRPTW, PDPTW, Exact BPC)** | HGS-CVRP, PyVRP 0.14, Hexaly 16.0, AILS-II, VRPSolver | **A (Primal SOTA 30–1k; Exact BPC SOTA ≤45; 30k Prototype)** | Beats **PyVRP 0.14** on real CVRPLIB X-set (`+0.20%` vs `+0.42%` avg gap in 2 s). Hits **9/10 World BKS** on Li & Lim PDPTW. Exact Rank-1 SR BPC proves **4/8 real Augerat CVRPLIB instances to `0.00%` Optimal in `< 1 s`** (`A-n32-k5` in `0.11 s`, `A-n33-k5` `0.41 s`, `A-n36-k5` `0.78 s`, `A-n37-k5` `0.90 s`; `A-n45-k6: 0.42%`). `solve_mega_cvrp_kd` solves **30,000 stops in `0.65 s` (−22.87%)**. | **Fragmented across 5 files** (`vrp.rs`, `rich_vrp.rs`, `pdptw.rs`, `routes_local.rs`, `composite_vrp.rs`). `solve_mega_cvrp_kd` lacks HGS diversity, SISR ruin-recreate, Time Windows, and `.hxm` dispatch. Exact BPC above 60 stops still trails VRPSolver (needs bidirectional labeling + strong branching + limited-memory Rank-1 memory sets). |
| **4. Massive Pure LP (CPU + GPU)** | COPT 9.0 / COPT-GPU, NVIDIA cuOpt 26.06, Gurobi 12/13, HiGHS 1.16 | **B+ (Apple GPU Beats CPU HiGHS; Behind COPT-GPU / Full Mittelmann)** | Auto Metal GPU HPR-LP solves **100k-row × 200k-col × 1M-NNZ LP** to `Optimal` (`viol = 0.0`, `gap = 0.01%`) in **`1.80–3.18 s`** vs 4t HiGHS `15 s` timeout. CPU Sparse IPM beats 4t HiGHS **1.48×** on 50k 8-OOM LP. | **No live Linux NVIDIA/AMD GPU runner yet** (`hpr_lp.wgsl` is shader-only, no `wgpu`/`cuda` host executor). Has NOT yet been benchmarked across all **49 public Mittelmann LPfeas/LPopt** instances. |
| **5. General MILP (MIPLIB 2017)** | COPT 9.0 (`225/240`), Gurobi 12/13 (`225/240`), HiGHS 1.16 (`~185/240`) | **C+ / B− (Strong Emerging; Clear Gap to Top Tier)** | On **12 blind real MIPLIB 2017 instances (5 s)**: **12/12 feasible, 100% sound**, beats 4t HiGHS on **2/12** (`gen-ip054`, `eil33-2` on BOTH primal & dual), within `0.16%–1.7%` on **3/12** (`gmu-35-40`, `binkar10_1`, `50v-10`), **loses clearly on 7/12** (`p200x1188c`, `neos-3083819-nubu`, `tr12-30`, `ran14x18-disj-8`, `k16x240b`, `n5-3`, `pk1`). Estimated `~50–75 / 240` on full MIPLIB 2017 vs HiGHS `~185` and COPT/Gurobi `~225`. | Missing industrial-grade **presolve** (implied integer/cliques/probing/symmetry/dual-fix/dominance/aggregations at Gurobi scale), **parallel PAMI/SIP simplex**, **multi-round global cut management (MIR/RLT/zero-half/knapsack/odd-cycle/clique/flow-path + aging + parallel separation)**, **RINS/DINS/Crossover/Undercover/Graph-Induced LNS primal heuristics**, **tree-wide orbital/lex-leader symmetry**, and **full-tree VIPR emission**. |
| **6. Smooth Nonlinear Programming (NLP)** | COPT 9, KNITRO 16, POUNCE 0.14, IPOPT (HSL MA57/MA97) | **B (Fast on Meshed AC-OPF & 2D PDEs; Behind on General AMPL-NLP)** | Solves **100,000-var (50,001 trig eqs) Meshed AC-OPF in `6.60 s`** (`6.88e-18` avg error). Nested Dissection factors **`100×100` 2D Poisson PDE in `4 ms` (`1.24e-14`)**. | `sparse_ldl.rs` is **single-threaded scalar/2-col** (no multithreaded BLAS-3 supernodal multifrontal panels for 3D PDEs/dense Schur complements). `solve_active_set_sqp` uses diagonal BFGS rather than exact sparse Hessian + active-set QP solver. `nl_fmt.rs` parses **linear/MILP `.nl` only — NOT nonlinear AMPL expression trees**, so cannot yet run the 47 Mittelmann AMPL-NLP suite! |
| **7. General Constraint Programming (MiniZinc)** | OR-Tools CP-SAT 9.15, Huub (Rust), Chuffed | **C+ (Fast Specialist; Early Generalist)** | Beats 4t CP-SAT **3.3×–4.6×** on Sudoku/N-Queens, matches CP-SAT on hybrid `distinct+linear`, solves **`10^9`-domain lazy CP with `< 200` SAT vars**, has Hall `AllDifferent` + Difference-Logic + Energetic `Cumulative`. | `fzn_fmt.rs` covers only ~15–20% of FlatZinc (`_reif`, `element`, `int_times`, `bool_clause`, `circuit`, `disjunctive`, `table` missing). Missing **NoOverlap/Edge-Finding/Not-First-Not-Last**, **Circuit/Subtour**, **Table/MDD**, **Large Neighborhood Search (CP-LNS)**, and **multi-threaded portfolio workers** (CP-SAT's real secret weapon!). |
| **8. Global Nonconvex MINLP (MINLPLib)** | BARON 24, Gurobi Global, SCIP 9, Alpine | **C+ (Strong Structured; Early General)** | Proves 1,800-var pooling, trig AC-OPF switching, perspective dispatch, and indefinite QP MINLPs `Optimal` (`0.0%` gap). Has RCBT, OBBT, Spectral $\alpha$-BB, Perspective, `sin`/`cos` envelopes. | Still **separate B&B tree from `mip.rs`** (cannot share Forrest–Tomlin LU, Marchand–Wolsey cuts, FP 2.0, Local Branching, or Farkas conflicts). Lacks arbitrary factorable DAG reformulation (`x/y`, `x^p`, multilinear `xyz` convex hulls, SDP cuts) and has NOT been tested on the 1,500+ public **MINLPLib** suite. |
| **9. Multi-Paradigm Orchestration & Ecosystem** | Hexaly 16.0 (modeling), Gurobi/HiGHS (ecosystem) | **C+ (Foundations Built, Not Yet Unified)** | `BoundBus`, `ViprCertificate`, `DratCertificate`, `.lp`, `.fzn`, `.nl`, C-ABI, LSP all exist and pass unit tests. | **`src/search.rs` STILL uses a sequential `if/else if` waterfall** — `BoundBus` is NOT yet wired into live multi-engine concurrent solving! No JuMP/Pyomo drop-in packages yet; no automated public full-suite blind CI dashboard yet. |

---

### 2. Why Do December 2026 SOTA Solvers STILL Beat Kortral in MILP, CP, NLP, & MINLP? (Root-Cause Physics)

1. **In MILP (`COPT 9 / Gurobi 13 / HiGHS 1.16`):**
   - **Presolve is 50% of modern MILP.** Gurobi runs 35+ interacting presolve passes (probing implications graph, clique table construction, two-column substitution, parallel row/column hashing, dual reductions, sparsification/row-cancellation, bound strengthening) that routinely shrink MIPLIB matrices by **50%–90%** before the root LP even begins. On `p200x1188c`, HiGHS closes the entire problem to `15,078` in **`0.31 s`** purely from stronger probing + cover/MIR + clique cuts; Kortral still sits at `LB = 12,515`.
   - **LP Throughput at Large $m$:** On `neos-3083819-nubu` (4,725 rows), Kortral explores only 19 nodes in 5 s vs HiGHS solving to proven optimality in 4.06 s. Why? Commercial simplex kernels use **Hyper-Sparse Markowitz + Complete Bixby Crash + Dual Suboptimization (PAMI) + Exact Bound-Flipping Ratio Test (BFRT) + Cost Shifting + Block-LU Refactorization** that execute **5×–15× more pivots/sec** on 3,000–50,000 row bases.
   - **Primal Heuristics Portfolio:** Gurobi/HiGHS run 15+ specialized primal heuristics continuously (Fractional/Guided/Coef/Vector-Length/Linesearch/Objective Diving, RINS, DINS, Crossover, Local Branching, Undercover, Feasibility Pump 2.0, Proximity Search, Zero-Objective Sub-MIP) so feasible incumbents drop early and trigger massive reduced-cost fixing.
2. **In General CP (`OR-Tools CP-SAT 9.15 / Huub`):**
   - CP-SAT's #1 unfair advantage is NOT one propagator — it is a **16-thread heterogeneous portfolio** running **Pure SAT/LCG**, **LP-heavy cutting planes**, **No-LP fast restarts**, **Fixed Search**, and **10+ Parallel CP-LNS workers** sharing every unit literal, primal bound, and learned clause across threads!
   - Huub's #1 advantage is **universal lazy-domain explanations** for *every* global constraint (`AllDifferent`, `Cumulative`, `Disjunctive`, `Element`, `Table`, `Circuit`) over full FlatZinc.
3. **In General Smooth NLP (`KNITRO 16 / COPT 9 / IPOPT-MA97`):**
   - Dense-core 3D PDE and chemical engineering KKT matrices need **multithreaded BLAS-3 supernodal multifrontal $LDL^T$** (dense `dgemm`/`dsyrk` kernels on 32×32–128×128 frontal blocks) + **full `.nl` nonlinear expression tree compilation** + **exact-Hessian Active-Set SQP** (for active-set warm starts and degenerate NLP sequences).
4. **In Global MINLP (`BARON 24 / Gurobi Global`):**
   - BARON's real superpower is **factorable reformulation + Range Reduction (FBBT + Parallel Tree-Wide OBBT + Marginals + Probing)** fused seamlessly inside a **single commercial-strength MILP Branch-and-Cut tree** (so integer cutting planes, nonlinear convexification cuts, and spatial branching strengthen each other at every node!).

---

## PART II · DEEP FIRST-PRINCIPLES PLAN TO GO **BEYOND SOTA** ON EVERY ASPECT (2027)

To merely *catch up* to 2026 SOTA is not enough — catching up takes years if you copy 1990s C++ architectures. To **LEAPFROG** Gurobi 13, COPT 9.0, Hexaly 16.0, OR-Tools CP-SAT 9.15, BARON 24, KNITRO 16, and NVIDIA cuOpt 26.06, Kortral will exploit **7 Structural Blind Spots** that legacy solvers cannot easily fix without a ground-up rewrite:

---

### Pillar 1 · Homomorphic Vectorized `TemplateBlock` IR (Kills the Unrolling Bottleneck Forever)
*Why this beats SOTA:* AMPL, JuMP, Hexaly, BARON, and Pyomo unroll `for i in 0..100,000` into millions of scalar DAG nodes — blowing L3 cache and blocking SIMD/GPU compilation.
- **First-Principles Design (`src/ir/template_block.rs`):**
  - Detect repeated loop bodies during `.hxm` / `.nl` / `.fzn` compilation and compile them into a **single flat-bytecode `TemplateBlock`** indexed over contiguous SoA parameter & variable slices (`x_slice[i]`, `p_slice[i]`).
  - Execute forward evaluation, reverse-mode AD gradients, exact 2nd-order HVPs, McCormick/interval FBBT, AND incremental local-search move deltas in **SIMD-vectorized 4/8-wide `f64` loops (auto-vectorized NEON/AVX-512)** and **GPU compute shaders**!
  - **Target Impact:** **10×–50× faster compile times & 5×–20× faster NLP/MINLP/LNS evaluation** on 100k–10M variable industrial models (AC-OPF, 1M-op FJSP-SDST, 30k-stop routing, 3D PDEs).

---

### Pillar 2 · World-Class Commercial-Grade MILP + GPU-Accelerated B&C (Targeting `200+/240` MIPLIB 2017 & Beyond)
*Closing the exact 7/12 blind MIPLIB gaps AND leapfrogging CPU-only B&C:*
1. **Industrial Presolve Engine 2.0 (`src/search/presolve.rs`):**
   - Full **Implication Graph & Bron–Kerbosch Clique Table** built via parallel 0–1 probing (locks, transitive binary implications, clique merging, exact variable-bound inference $x_j \le u_j y_k$).
   - **Row Sparsification (Triangle Cancellation):** subtract scaled sparse rows from denser rows to slash $A$ nonzeros before simplex/IPM.
   - **Two-Column Substitution, Parallel Row/Column Hashing, Dominated Column Elimination, & Complete Dual Presolve Reductions.**
   - **Instant Validation Target:** Close `p200x1188c` to exact `Optimal = 15,078` in `< 0.5 s` (matching/beating HiGHS `0.31 s`)!
2. **Hyper-Performance Sparse Simplex & Multithreaded PAMI (`src/search/sparse_simplex.rs`):**
   - **Full Bixby (1992) Priority Crash** (free/slack/equality/inequality priority tiers, not just zero-cost columns) + **Exact Bound-Flipping Ratio Test (BFRT)** with **Steepest-Edge Block Updates** + **Markowitz Block-Triangular (BTF) Dulmage–Mendelsohn Decomposition**!
   - **Parallel Minor Iterations (PAMI — Huangfu & Hall 2018):** choose $k = 8$ simultaneous leaving rows in Dual Simplex, batch-compute FTRAN/BTRAN across CPU cores, and pivot in lock-step (2×–4× simplex speedup on 2,000–50,000 row LPs like `neos-3083819-nubu`!).
3. **Industrial Cut Manager & Full Separation Suite (`src/search/cuts.rs`):**
   - **Cut-Pool Aging, Orthogonality/Parallelism Filtering, & Dynamic Efficacy Scoring** across **both root AND tree nodes (depths 0–8)** with safe cut-row deletion.
   - Add **Odd-Cycle / Odd-Hole Cuts** (from implication graph), **Exact Knapsack Cover Lifting via DP**, **General Multi-Row Aggregated MIR + Complemented Flow-Path Cuts**, and **RLT-1 Product Cuts** on binary-continuous products.
4. **Full Primal Heuristic Suite (`src/search/heuristics.rs`):**
   - **6-Rule Parallel Diving** (Fractional, Vector-Length, Coefficient, Linesearch, Guided, Farkas-Repair), **Crossover** (combining 2+ incumbents), **DINS**, **Proximity Search** (Fischetti & Monaci 2014 — flips objective to Hamming distance while enforcing $c^T x \le z^* - \Delta$!), and **Zero-Objective Feasibility Sub-MIP**.
5. **Beyond-SOTA Leap · GPU-Batched Strong Branching & GPU-Parallel Node Bounding (`accelerators/`):**
   - Offload batches of **256–1,024 candidate branch subproblems** (or cut-pool efficacy evaluations) to Apple Metal / NVIDIA CUDA / WGPU using warm-started `f32` HPR-LP sweeps in a single GPU launch, returning exact ranking scores in `< 2 ms` — **breaking the 40-year single-node CPU strong-branching bottleneck**!
6. **Full-Tree Symmetry Breaking:**
   - Exact **Saucy/Bliss-style Partition-Refinement Graph Automorphism Finder** computing full permutation group generators of any MILP, powering **Dynamic Orbital Branching + Orbitopal Fixing + Schreier–Sims Stabilizer Updates** at every B&B node!

---

### Pillar 3 · Universal Portable GPU Engine (`Metal` + `CUDA` + `WGPU`) & HPR-LP 2.0 (Beyond COPT-GPU & cuOpt 26.06)
- **Host-Side Portable GPU Runner (`accelerators/wgpu/` + `accelerators/cuda/`):**
  - Execute `hpr_lp.wgsl` natively across Linux/Windows/macOS (NVIDIA H100/B200, AMD MI300, Apple M-series) via a unified `GpuBackend` IPC bridge preserving `#![forbid(unsafe_code)]` in root `kortral`!
- **Algorithmic Beyond-SOTA (`HPR-LP` 2.0 + Mixed-Precision Iterative Refinement):**
  - Full **Chen–Sun–Toh (2026) Halpern Peaceman–Rachford** with **Diagonal/Ruiz/Pock–Chambolle Adaptive Preconditioning**, **Mixed-Precision `f32` SpMV + `f64` Residual Correction / Defect Polishing** (achieving $10^{-10}$ exact KKT accuracy at $f32$ GPU memory bandwidth!), **GPU-Native Farkas Ray Extraction**, and **GPU-Warm-Started Sparse Crossover** for exact basis recovery!
- **Benchmark Target:** Run and publish all **49 public Mittelmann LPfeas & LPopt** benchmarks beating CPU HiGHS by **10×–30×** and matching/beating COPT-GPU & NVIDIA cuOpt 26.06!

---

### Pillar 4 · Unified Hyper-Scale Routing & Exact VRPSolver-Class BPC (`src/search/vrp_unified/`)
- **Consolidate all 5 fragmented VRP modules** into **one clean Universal Routing Engine** supporting CVRP, VRPTW, PDPTW, MDVRP, HFVRP, SDVRP, Open VRP, and Backhauls without a specialization cliff!
- **3,000–30,000+ Stop Beyond-SOTA Primal (`Mega-HGS-SISR`):**
  - Upgrade `solve_mega_cvrp_kd` with **$k$-d Tree / Spatial-Hash Granular HGS Population Diversity + Biased Fitness + Christiaens–Vanden Berghe SISR (Slack Induction by String Removals) + Constant-Time Vidal Time-Window Concatenation Monoids + Parallel 8-Island Genetic Exchange**!
  - **Benchmark Target:** Match/beat Hexaly 16.0 & AILS-II on all **10 Arnold–Gendreau–Sörensen (AGS) 3,000–30,000 stop benchmarks (`Leuven1..Flanders2`)** AND beat PyVRP 0.14 across **all 100 public CVRPLIB X-instances**!
- **Exact Branch-Price-and-Cut Beyond 100 Stops (`vrp_cg.rs` 2.0):**
  - **Bidirectional $ng$-Route Resource-Constrained Labeling** (meet-in-the-middle at half vehicle capacity $Q/2$ — cuts label space by $\sqrt{\cdot}$, i.e., **10×–50× faster pricing**!).
  - **Limited-Memory Rank-1 Cuts (`lm-R1C` — Pecin et al. 2017)** up to 5-node subsets with minimal arc/node memory sets (keeping pricing tractable with 20+ active Rank-1 cuts!).
  - **3-Phase Strong Branching on Arcs + Vehicle Count + Customer Subsets + Primal MIP Diving on Master Columns** — proving **all 27 Augerat Set A instances (up to 80 stops)** and **100–200 stop CVRPLIB X-instances** to certified `0.00%` `Optimal`!

---

### Pillar 5 · Next-Generation Portfolio CP-SAT / Huub-Killer & Complete FlatZinc (`src/search/cdcl.rs` + `src/fzn_fmt.rs`)
- **Complete FlatZinc 2.x Front-End (`src/fzn_fmt.rs`):**
  - Support reified constraints (`int_lin_le_reif`, `int_eq_reif`, `bool_clause`, `bool_and/or/xor`), `array_var_int_element`, `int_times`, `int_div`, `int_abs`, `fzn_disjunctive`, `fzn_circuit`, `fzn_table_int`, and `set_in`.
- **Full Universal Lazy-Domain LCG Global Propagator Suite:**
  - **Edge-Finding + Not-First/Not-Last `Disjunctive`/`NoOverlap`** with exact 1-UIP explanations (scheduling killer!).
  - **Tarjan SCC / Subtour-Elimination `Circuit`** + **Compact-Table (Bitset) `Table`** + **Bounds-Consistent `Element`**.
- **Beyond-SOTA Leap · 8-Thread Heterogeneous CP-SAT + CP-LNS + Native Specialist Portfolio:**
  - Run simultaneous workers sharing unit literals, learned clauses, and primal bounds via `BoundBus`:
    1. Core CDCL+LCG (Luby restarts + VSIDS)
    2. LP-Heavy CDCL+LCG (Embedded Dual Simplex + Polymatroid/MIR cuts)
    3. Pure First-Fail / Impact-Based Search
    4. 4× **Parallel CP-LNS Workers** (relaxing random variable/time-window/resource neighborhoods and re-solving with 500-conflict CDCL sub-solves — the exact mechanism behind CP-SAT's MiniZinc dominance!)
    5. Direct Native Specialist sidecar (e.g. `wave_n6` / `MegaFjsp` when scheduling structure is detected!)
  - **Benchmark Target:** Run all **100 official MiniZinc Challenge 2026 `.fzn` benchmarks** head-to-head against 8-thread OR-Tools CP-SAT 9.15 & Huub!

---

### Pillar 6 · Multithreaded BLAS-3 Supernodal NLP + Exact-Hessian Active-Set SQP + Full AMPL `.nl` (`sparse_ldl.rs`, `ipopt_nlp.rs`, `nl_fmt.rs`)
- **Full Nonlinear AMPL `.nl` Expression-Tree Compiler (`src/nl_fmt.rs`):**
  - Parse all 80+ AMPL `.nl` nonlinear opcodes (`o0..o80`: `+`, `-`, `*`, `/`, `^`, `sin`, `cos`, `tan`, `exp`, `log`, `sqrt`, `abs`, `min`, `max`, `if-then-else`, `sum`) directly into Kortral's `Model` / `TemplateBlock` IR!
- **Multithreaded Supernodal Panel / Multifrontal $LDL^T$ (`sparse_ldl.rs` 2.0):**
  - Group contiguous elimination-tree supernodes into **dense panel blocks (`32×32`–`64×64`)** factored with cache-blocked register-tiled microkernels + **elimination-tree subtree parallelism across CPU cores** (matching HSL MA97 / PARDISO speeds on 3D PDEs and dense-core CUTEst NLPs in 100% safe Rust!).
- **Exact-Hessian Active-Set SQP + Filter-IPM Hybrid (`ipopt_nlp.rs` 2.0):**
  - Upgrade `solve_active_set_sqp` to use **exact 2nd-order AD Lagrangian Hessian** + **bounded-variable Dual-Simplex/Projected-CG inner QP solver** + **watchdog / second-order correction (SOC)** — giving KNITRO-grade warm-start speed on sequences of NLPs & MINLP subproblems!
- **Benchmark Target:** Run and publish all **47 public Mittelmann AMPL-NLP** benchmarks head-to-head against IPOPT & KNITRO!

---

### Pillar 7 · Unified Spatial-MILP + Spectral/SDP Global MINLP (`minlp.rs` ⊕ `mip.rs` — Beyond BARON 24)
- **Merge `minlp.rs` directly into `mip.rs`'s Single Branch-and-Cut Core:**
  - Every MINLP node automatically inherits **Forrest–Tomlin LU, Bixby Crash, PAMI, Marchand–Wolsey Aggregated VUB c-MIR, Clique/Cover Cuts, Feasibility Pump 2.0, RINS/Local Branching, Dynamic Orbital Symmetry, AND General-Integer Farkas Conflict Analysis!**
- **Beyond-SOTA Convexification Suite:**
  - **Universal Factorable DAG Reformulation** (arbitrary `x/y`, `x^p`, `x*y*z` exact Meyer–Floudas multilinear convex hulls, `sin`/`cos`/`exp`/`log`/`sqrt`, bilinear & perspective cones).
  - **Lazy Burer–Monteiro / Spectral-Bundle SDP Cuts inside Spatial B&C:** separate violated PSD cuts $v^T X v \ge 0$ (`v` = minimum eigenvector of lifted moment matrix $X - x x^T$) and inject them as linear outer-approximation rows into the node LP — closing indefinite quadratic gaps **10× tighter than BARON 24's pure McCormick LP envelopes**!
  - **Tree-Wide Parallel OBBT + Dual Marginals + Nonlinear Active-Set SQP Primal Polishing** at every high-value node.
- **Benchmark Target:** Run **MINLPLib (200+ standard convex & nonconvex instances)** head-to-head against SCIP 9 / BARON 24 / Gurobi Global!

---

### Pillar 8 · Zero-Cliff Concurrent `BoundBus` 2.0, Online Learned Control, Machine-Checkable Proofs & Public Blind CI
1. **Replace `src/search.rs`'s Sequential `if/else if` Waterfall with Live Concurrent `BoundBus` 2.0 Orchestration:**
   - Every complex industrial `.hxm` model runs a **Primal Portfolio Worker** (native structure-aware local search / HGS / `wave_n6` / `MegaFjsp` / 4-island composable AD) **concurrently alongside** an **Exact Dual-Bound Worker** (MILP B&C / Rank-1 BPC / Spatial MINLP / LCG CP) streaming incumbents, fixed variables, and dual lower bounds in real time!
   - Wire `MegaFjsp` and `MegaCvrp` automatically from `.hxm` AND direct data formats!
2. **Ultra-Lightweight Online Bandit + Int8 Neural Guidance (`src/search/policy.rs`, `< 50 µs`, zero external deps):**
   - Online UCB1/EXP3 bandits adapting LNS destroy/repair operators, diving strategies, and cut-family priorities per instance.
   - Compact hand-rolled `f32`/`i8` bipartite variable-constraint GNN/MLP scoring for strong-branching candidate pre-filtering (5× fewer LP probes per node!).
3. **End-to-End Streaming Machine-Checkable Proof Certificates (`--proof out.vipr` / `--proof out.drat`):**
   - Wire `ViprCertificate` directly into `mip.rs`'s B&C tree & presolve/cut generators (recording every GMI/MIR/cover/Farkas derivation + branching split!) and wire `DratCertificate` directly into `cdcl.rs` (including theory-lemma RUP/RAT justifications!), verified automatically by independent third-party checkers (`viprchk`, `drat-trim`)!
4. **Universal Drop-In Ecosystem & Automated Public Blind CI (`scripts/sota-full-ci.py`):**
   - One-line install drop-in drivers: **Python (`pip install kortral`, Pyomo & OR-Tools adapter)**, **Julia (`Kortral.jl` MathOptInterface for JuMP)**, **C/C++ (`libkortral_capi`)**, and **WebAssembly (`kortral-wasm`)**.
   - Weekly automated **Blind Full-Suite Benchmark Scorecard** on:
     - **240 MIPLIB 2017** (vs. HiGHS / COPT / Gurobi)
     - **49 Mittelmann LPfeas + LPopt** (vs. HiGHS / COPT-GPU / cuOpt)
     - **47 Mittelmann AMPL-NLP** (vs. IPOPT / KNITRO)
     - **100 MiniZinc Challenge 2026** (vs. OR-Tools CP-SAT / Huub)
     - **100 CVRPLIB X-set + 27 Set A + 10 AGS 3k–30k** (vs. PyVRP / Hexaly / VRPSolver)
     - **80+ JSPLIB + Da Col–Teppan 1M-op JSSP & FJSP-SDST** (vs. Hexaly / CP-SAT / OptalCP)
     - **200+ MINLPLib** (vs. SCIP / BARON / Gurobi Global)

---

## PART III · RECOMMENDED 4-QUARTER EXECUTION SEQUENCE (HIGHEST ROI FIRST)

| Quarter | Core Milestones | Concrete, Measurable Exit Criteria |
|---|---|---|
| **Q1 · MILP & Architecture Unification** | Presolve 2.0 (implication graph, clique table, probing, row sparsification) + Full Bixby Crash + PAMI Simplex + Cut-Pool Manager + Proximity Search + Live `BoundBus` 2.0 in `src/search.rs` + Full `.hxm` wiring for `MegaFjsp`/`MegaCvrp` | Solve `p200x1188c` in `< 0.5 s`; win/tie **≥ 8/12** on our blind MIPLIB 12; solve **≥ 160/240** on full MIPLIB 2017; zero sequential specialization cliff. |
| **Q2 · Universal GPU + Full `.nl`/`.fzn` + Multifrontal $LDL^T$** | Native `wgpu` + `cuda` HPR-LP 2.0 mixed-precision runner; full nonlinear AMPL `.nl` parser; multithreaded BLAS-3 supernodal $LDL^T$ + Exact-Hessian SQP; complete FlatZinc 2.x + 8-thread CP-SAT/CP-LNS portfolio | Run & beat CPU HiGHS **10×–30×** on all **49 Mittelmann LPs**; run all **47 Mittelmann AMPL-NLP**; run all **100 MiniZinc 2026 `.fzn`** matching/beating Huub & challenging CP-SAT. |
| **Q3 · Unified Routing, Bidirectional Rank-1 BPC & Merged Spectral-SDP MINLP** | Consolidate 5 VRP engines → `Mega-HGS-SISR` (30k stops w/ TW); bidirectional `lm-R1C` BPC; merge `minlp.rs` into `mip.rs` + lazy Burer–Monteiro SDP cuts + full factorable DAG | Prove **20+/27 Augerat CVRPLIB Set A** & **100-stop X-instances** to `0.00%`; match/beat Hexaly 16 on **AGS 30k**; beat SCIP 9 & challenge BARON 24 on **200+ MINLPLib**. |
| **Q4 · Beyond-SOTA Leapfrog (`TemplateBlock` IR, GPU Strong-Branching, Bandit/GNN Control, Streaming VIPR/DRAT, JuMP/Pyomo)** | Homomorphic SIMD/GPU `TemplateBlock` IR; GPU-batched 1,024-candidate Strong Branching; `< 50 µs` online bandit/GNN policies; end-to-end `viprchk`/`drat-trim` verified proofs; `Kortral.jl` + `Pyomo` + Public Blind CI | **≥ 200/240** MIPLIB 2017; **10×** faster 100k–1M var compile/eval; first multi-paradigm solver with **machine-checkable proofs** beating commercial incumbents across blind public leaderboards. |
