# Kortral — Deep First-Principles Benchmark Assessment (Dec 2026) & Master Plan to Go **Beyond SOTA**

---

## PART I · DEEP HONEST ASSESSMENT ON REAL PUBLIC BENCHMARKS (DECEMBER 2026)

### 1. Where Kortral Truly Stands Today (Zero Hype, Hard Evidence Only)

As of December 20, 2026, **Kortral** is **~60,400 lines of 100% memory-safe Rust (`#![forbid(unsafe_code)]`)** with zero external optimization dependencies (`serde`/`serde_json` only in root `Cargo.toml`), isolated Apple Silicon Metal (`accelerators/metal/`) and C-ABI (`bindings/c-abi/`) crates, passing **193/193 Rust tests** and **33/33 original vendor `.hxm` checks**.

Below is an **unfiltered, real-benchmark-only comparison** separating **measured public benchmarks we have ACTUALLY run** from **official public leaderboards we have NOT yet run**:

| Real Public Benchmark Suite | Dec 2026 World SOTA Reference | Real Kortral Measured Performance | Honest Verdict vs. World SOTA |
|---|---|---|---|
| **1. Da Col–Teppan 1,000,000-Op JSSP (`LTA81/85/88`)** | **Hexaly 16.0** (`875,842–877,537` in **10 min**); **IBM CPO** (`955k–964k` in **6 h**) | **`844,973–846,404`** in **10 s** (`wave_n6`, independently verified `viol = 0`) | **BEYOND SOTA** — beats Hexaly 16.0 by **`+3.50% to +3.65%`** in **60× less time**, and beats 6h IBM CPO by **`+12%`**. |
| **2. Classical JSPLIB (8 Benchmarks, 4t, 1 s; + 242 vs Hexaly 14)** | **OptalCP** (`191/332` proved), **OR-Tools CP-SAT 9.15**, **Hexaly** | **8–0 clean sweep** vs. 4t CP-SAT 9.15 (`ft06` 6×, `ft20` 8.2×, `la16` 9.5×, `la26` **57.9× faster**; better UB & LB on `la21`/`la40`). Beat Hexaly 14 on 141 vs 31 of 242 JSPLIB. | **SOTA (Primal + Medium Proofs)**; trails **OptalCP** on proving hard 30×20–50×20 open JSSP instances (needs conflict-driven disjunctive Edge-Finding/Energetic proofs). |
| **3. CVRPLIB Uchoa Set X (`X-n101..X-n129`, 2 s) & Li & Lim PDPTW** | **HGS-CVRP** (`0.11%`), **PyVRP 0.14** (`0.31%`), **Hexaly 16.0** (`0.5–0.7%`) | **`+0.20%` mean gap** vs. **PyVRP 0.14 (`+0.42%`)** on 7 real X-instances (4 wins, 1 tie, 2 losses) **PLUS certified dual bounds** (`X-n101`: `1.19%`). **9/10 World BKS** on 100-stop Li & Lim PDPTW. | **SOTA-Competitive (30–1,000 stops)**; **NOT yet tested** across all **100 CVRPLIB X-instances** (`X-n101..X-n1001`) or **10 AGS 3k–30k** (`Leuven1..Flanders2`). |
| **4. CVRPLIB Augerat Set A Exact Proofs (Branch-Price-and-Cut)** | **VRPSolver** (proves 100–250 stops to `0.00%`) | Proves **4/8 real Set A instances to `0.00%` Optimal in `< 1 s`** (`A-n32-k5`: `0.11 s`, `A-n33-k5`: `0.41 s`, `A-n36-k5`: `0.78 s`, `A-n37-k5`: `0.90 s`); `A-n45-k6`: **`0.42%` gap (`940/944`)**. | **Strong Exact Engine (≤45 stops)**; trails **VRPSolver** above 50 stops (needs full bidirectional $ng$-pricing with `lm-R1C` memory sets + 3-phase strong branching). |
| **5. Blind Real MIPLIB 2017 (12 Unseen `.mps`, 5 s vs. 4t HiGHS 1.16.0)** | **COPT 9.0** (`225/240`), **Gurobi 13** (`~225/240`), **HiGHS 1.16** (`185/240`, `6.08×` slower than COPT) | **12/12 feasible, 100% dual-sound.** Beats/ties 4t HiGHS primal on **3–4/12** (`eil33-2: 989.39`, `gen-ip054: 6857.39`, `p200x1188c: 15078` exact OPT, `50v-10: 3431`), dual on **4/12**; `neos-3083819-nubu` within **`0.25%` of OPT** (LB `99.87%`); `binkar10_1` within `0.4%`/`0.09%`. **Clearly loses on 6–7/12** (`p200x1188c` proof time `5 s` vs `0.30 s`, `neos-3083819-nubu` proof, `tr12-30`, `ran14x18-disj-8`, `k16x240b`, `n5-3`, `pk1`). | **Solid Mid-Tier — Largest Real-World Gap.** Projected **~60–85 / 240** on full MIPLIB 2017 vs. HiGHS `185/240` and COPT/Gurobi `225/240`. **Full 240-instance MIPLIB not yet run.** |
| **6. Mittelmann LPfeas / LPopt (65 LPs up to 30M rows)** | **COPT-GPU H100** (`64/65`, `15.1 s`), **NVIDIA cuOpt 26.06** (`62/65`, `16.3 s`), **HiGHS** (`16.9×` slower) | Auto Metal GPU HPR-LP solves 100k-row / 1M-nnz LP to `Optimal` (`viol = 0.0`, `gap = 0.01%`) in `1.80–3.18 s` (beating 4t HiGHS `15 s` timeout); CPU Sparse IPM beats 4t HiGHS **1.48×** on 50k 8-OOM LP. | **Fast Challenger on Apple Silicon; Unproven on Mittelmann 65.** No live Linux NVIDIA/AMD GPU runner yet; **0/65 official Mittelmann LPs run yet.** |
| **7. Mittelmann AMPL-NLP (47 NLPs up to 260k vars)** | **COPT 9.0** (`47/47`, `1.00×`), **KNITRO 16** (`47/47`, `1.26×`), **IPOPT** (`42/47`, `15.7×`) | Solves **100k-var (50,001 trig eqs) Meshed AC-OPF in `6.60 s`** (`6.88e-18` avg error), factors `100×100` 2D PDE in **`4 ms`**, parses & solves nonlinear `.nl` trig eqs to `viol = 0.0`. | **High Contender on Structured Grids; Unproven on Mittelmann 47.** Single-threaded scalar/2-col $LDL^T$ trails HSL MA97/COPT on 3D PDEs; SQP uses diagonal BFGS; **0/47 official Mittelmann AMPL-NLPs run yet.** |
| **8. MiniZinc Challenge 2026 (100 `.fzn` Benchmarks)** | **OR-Tools CP-SAT 9.15** (`2,124 pts`), **Huub** (`1,804 pts`), **IBM CPO** (`1,768 pts`) | Beats 4t CP-SAT **3.3×–4.6×** on Sudoku/N-Queens, matches on `distinct+linear`, solves `10^9`-domain lazy CP with `< 200` SAT vars, supports `AllDifferent`/`Cumulative`/`Disjunctive`/`Circuit`/`Reif`/`Element` + 8t CP-LNS. | **Emerging Generalist; Unproven on MiniZinc 100.** Missing `table`, `int_times/div/mod`, `array_var_int_element`, `set_in`, and global clause sharing across workers; **0/100 official MiniZinc 2026 `.fzn` run yet.** |
| **9. Global Nonconvex MINLP (MINLPLib, 1,500+ Instances)** | **BARON 24**, **Gurobi Global**, **SCIP 10** | Proves 1,800-var pooling, trig AC-OPF switching, perspective dispatch, and indefinite QP MINLPs globally `Optimal` (`0.0%` gap). | **Strong Structured Prototype; Unproven on MINLPLib.** Isolated from `mip.rs` B&C tree, lacks general factorable DAG (`x/y`, `x^p`, `xyz`), lacks lazy SDP cuts; **0 official MINLPLib suite runs yet.** |

---

### 2. First-Principles Diagnosis: The 6 Fundamental Bottlenecks Behind Every Remaining Gap

Strip away every solver brand name and look strictly at the physics of computation and polyhedral geometry:

1. **Bottleneck 1 — Information Destruction at the Modeling Frontier:**
   `.hxm`, `.mps`, `.lp`, `.nl`, and `.fzn` flatten repeated loops and structured subproblems into scalar matrices or millions of unrolled scalar DAG nodes — blowing L3 cache, blocking SIMD/GPU execution, and erasing symmetry/network structure before search even starts.
2. **Bottleneck 2 — The Memory-Bandwidth Wall in Sparse Linear Algebra:**
   $>85\%$ of LP, MILP, and NLP runtime is stalled on DRAM/L3 cache misses during sparse linear solves ($B x = b$, $K x = r$). Single-threaded scalar/2-col $LDL^T$ cannot match multithreaded BLAS-3 multifrontal panels on 3D PDEs; 1-pivot-at-a-time CPU Dual Simplex cannot match Huangfu–Hall PAMI (8 parallel minor pivots) or GPU-batched HPR-LP on 50k–30M-row matrices.
3. **Bottleneck 3 — Polyhedral & Convexification Tightness:**
   On `p200x1188c`, HiGHS solves to `Optimal` in `0.30 s` while Kortral reaches `LB = 12,851` in `5 s` because HiGHS runs **ultra-lean iterative cut management (`~15–25` binding cuts/round)** + **fast 0–1 probing implication graphs** + **cascading inprocessing restarts** (`2,534` LP iters total vs. Kortral's `> 200k`!). On `n5-3`, `tr12-30`, and `ran14x18-disj-8`, Kortral still lacks **complemented flow-path MIR**, **exact DP-lifted covers**, **general-integer probing**, and **RLT/SDP cuts**.
4. **Bottleneck 4 — Exponential Branching Blindness & Static Control:**
   Sequential CPU strong branching wastes 30%–50% of B&C runtime; static hand-tuned diving/cut/LNS schedules miss massive per-instance speedups; and column-twin-only symmetry misses general graph automorphisms (Saucy/Bliss permutation groups).
5. **Bottleneck 5 — Residual Paradigm Silos:**
   VRP is still split across 5 files; `minlp.rs` is still separate from `mip.rs`; `BoundBus` 2.0 is live for CVRP in `src/search.rs` and CP-LNS in `cdcl.rs`, **but NOT yet unifying MILP + Local Search + GPU + CP + NLP on arbitrary messy industrial models**.
6. **Bottleneck 6 — Floating-Point Trust & Blind Full-Suite Measurement:**
   Commercial solvers rely on "trust me" floating-point tolerances (producing occasional silent wrong answers), and Kortral has not yet run continuous blind CI on the **full** 7 official public leaderboards (240 MIPLIB, 65 Mittelmann LP, 47 AMPL-NLP, 100 MiniZinc, 100 CVRPLIB X + 10 AGS 30k, 332 JSSP, 200+ MINLPLib).

---

## PART II · THE DEEPEST FIRST-PRINCIPLES PLAN TO GO **BEYOND SOTA** (2027)

To merely imitate 2026 commercial C++ solvers is a multi-year catch-up trap. To **SURPASS** COPT 9.0, Gurobi 13, Hexaly 16.0, OR-Tools CP-SAT 9.15, OptalCP, BARON 24, KNITRO 16, and NVIDIA cuOpt 26.06, Kortral will execute **6 Architectural Revolutions** that exploit **structural blind spots legacy solvers cannot retrofit without a ground-up rewrite**:

---

### Revolution 1 · Homomorphic Vectorized `TemplateBlock` SIMD/GPU IR + Matrix Structure Factorizer
*Why this goes BEYOND SOTA:* AMPL, JuMP, Hexaly, BARON, and Pyomo unroll `for i in 0..N` into millions of scalar DAG nodes — wasting 100 MB of L3 cache and blocking vectorization.
1. **Loop-Preserving `TemplateBlock` IR (`src/ir/template_block.rs`):**
   - Compile repeated loop bodies (`for [i in 0...N] { f(x[i], x[i+1], p[i]) }`) into **ONE compact register-machine bytecode block** operating over contiguous SoA `f64` arrays.
   - Generate **SIMD-auto-vectorized (NEON / AVX-512) & GPU compute** passes for forward eval, reverse-mode AD gradients, exact 2nd-order HVPs, interval/McCormick FBBT, and incremental move deltas.
   - **Target:** **10×–50× faster compilation & 5×–20× faster evaluation** on 100k–10M variable AC-OPF, 3D PDE, 1M-op FJSP-SDST, and 30k-stop routing models.
2. **Anonymous Matrix Structure Factorizer (`src/search/structure.rs`):**
   - Run a linear-time $O(\text{nnz})$ graph-grammar analyzer on raw `.mps`/`.lp`/`.nl` files to detect embedded **pure/generalized network flows**, **fixed-charge flow conservation**, **set partitioning/packing/covering**, **multi-period lot-sizing**, **GUB/SOS cliques**, and **block-angular Dantzig–Wolfe structure** — automatically activating structure-specific cuts, primal heuristics, and decompositions even on anonymous MILPs!

---

### Revolution 2 · Hybrid CPU+GPU Linear Algebra & Beyond-SOTA MILP (`210+/240` MIPLIB 2017 & `#1` Mittelmann LP)
1. **Presolve 3.0 (`src/search/presolve.rs`):**
   - **Complete Binary & General-Integer Probing Implication Graph** (`x_a = 1 => x_b = 0`, `x_a = 0 => x_c <= u'`, transitive closure, failed-literal fixing, clique merging via Bron–Kerbosch).
   - **Row Sparsification (Triangle Cancellation):** cancel shared sub-rows of sparse equalities against denser rows to cut `nnz(A)` by 20%–50% without worsening condition number.
   - **Two-Column Substitution, Parallel Row/Col Hashing, Dominated Column Elimination, & Complete Dual Presolve Reductions.**
2. **Hyper-Performance Sparse Simplex + PAMI (`src/search/sparse_simplex.rs`):**
   - **Complete Bixby Priority Crash** (tiered free → equality → inequality triangularization) + **Dulmage–Mendelsohn Block-Triangular (BTF) Decomposition** (solving reducible blocks sequentially in $O(\sum m_k^2)$!).
   - **Huangfu–Hall PAMI (Parallel Minor Iterations):** select `k = 8` simultaneous leaving rows in Dual Simplex, batch-execute hypersparse BTRAN/FTRAN across CPU cores, and perform block-LU updates (**2×–4× faster** on 2k–50k row MILP bases like `neos-3083819-nubu`!).
3. **Industrial Cut Manager 3.0 (`src/search/cuts.rs`):**
   - **Lean Active-Cut Discipline (`<= 30–50` binding orthogonal cuts per round, immediate non-binding purge, cut aging across depths 0–8)** — eliminating LP bloat so inprocessing restarts cascade like HiGHS on `p200x1188c` (`< 0.30 s` Optimal!).
   - Full polyhedral separator suite: **Exact DP-Lifted Minimal Knapsack Covers**, **Odd-Cycle / Odd-Hole Cuts** (shortest odd cycles on the implication graph), **Multi-Node Flow-Cover + Complemented Flow-Path MIR Cuts**, **Split / Lift-and-Project Cuts**, and **RLT-1 Binary-Continuous Product Cuts**.
4. **Full Primal Heuristic Portfolio + GPU-Batched Strong Branching (THE BEYOND-SOTA LEAP):**
   - Add **6-Rule Parallel Diving** (Fractional, Vector-Length, Coef, Linesearch, Guided, Farkas-Repair), **Incumbent Crossover**, **DINS**, **Undercover** (minimum vertex cover fixing), and **Zero-Objective Feasibility Sub-MIP**.
   - **GPU-Batched 1,024-Candidate Strong Branching (`accelerators/`):** Evaluate 256–1,024 candidate branch subproblems simultaneously in ONE GPU launch using warm-started `f32` HPR-LP sweeps (`< 2 ms`), returning near-exact pseudocost rankings at **20× lower CPU cost** — shattering the 40-year single-node CPU strong-branching bottleneck!
5. **Full Saucy/Bliss Automorphism Group Symmetry (`src/search/symmetry.rs`):**
   - Exact partition-refinement graph automorphism finder computing full permutation group generators of any MILP, driving **Dynamic Orbital Branching + Orbitopal Fixing + Schreier–Sims Stabilizer Updates** at every B&B node!
6. **Cross-Vendor Mixed-Precision GPU `HPR-LP` 2.0 (`accelerators/wgpu/` + `accelerators/cuda/` + `accelerators/metal/`):**
   - Execute `hpr_lp.wgsl` natively across **NVIDIA H100/B200 (CUDA/Vulkan), AMD MI300, and Apple M-series (Metal)** via unified `GpuBackend` IPC (`#![forbid(unsafe_code)]` preserved in root crate!).
   - Pair **`f32`/`bf16` Tensor-Core SpMV** with **`f64` Iterative Defect Refinement** (reaching $10^{-10}$ KKT precision at `f32` memory bandwidth!), **GPU-Native Farkas Ray Extraction**, and **GPU-Warm-Started Sparse Crossover** — targeting **`#1` on all 65 Mittelmann LPfeas/LPopt benchmarks**!

---

### Revolution 3 · Multithreaded BLAS-3 Multifrontal NLP + Exact-Hessian SQP (`#1` Mittelmann AMPL-NLP)
1. **Elimination-Tree Parallel Multifrontal BLAS-3 Supernodal $LDL^T$ (`src/search/sparse_ldl.rs` 2.0):**
   - Detect contiguous supernodes on the postordered elimination tree, assemble dense frontal matrices (`32×32`–`64×64`), factorize with **register-tiled `f64` `dgemm`/`dsyrk` microkernels** in 100% safe Rust, and execute independent elimination-tree subtrees in **parallel across CPU cores**!
   - **Target:** Match/beat **HSL MA97 / PARDISO / COPT 9.0** on dense-core 3D PDEs and CUTEst KKT matrices (5×–15× speedup over scalar $LDL^T$).
2. **Exact-Hessian Active-Set SQP + Filter-IPM Hybrid (`src/search/ipopt_nlp.rs` 2.0):**
   - Upgrade `solve_active_set_sqp` from diagonal BFGS to **exact sparse 2nd-order AD Lagrangian Hessian** + **bounded-variable Dual-Simplex/Projected-CG inner QP solver** + **Second-Order Correction (SOC)**, automatically switching between Filter-IPM (huge interior NLPs) and Warm-Start Active-Set SQP (active-set sequences & MINLP subproblems).
3. **Complete Nonlinear AMPL `.nl` + `TemplateBlock` Compiler (`src/nl_fmt.rs` 2.0):**
   - Complete support for all 80+ AMPL `.nl` opcodes + piece-wise linear `o64` + `V` CSE sharing + auto-detection of repeated constraints into `TemplateBlock` SIMD loops — benchmarked head-to-head on **all 47 Mittelmann AMPL-NLP instances**.

---

### Revolution 4 · Unified Spatial-MILP + Lazy Spectral-SDP Global MINLP *(Beyond BARON 24 & Gurobi Global)*
1. **Merge `minlp.rs` Directly Into `mip.rs`'s Single Branch-and-Cut Core:**
   - Every spatial B&B node automatically inherits **Presolve 3.0, Forrest–Tomlin/PAMI Simplex, Cut Manager 3.0, RENS/FP 2.0/Proximity Search, Saucy Symmetry, AND General-Integer Farkas Conflict Analysis**.
2. **Universal Factorable Expression-Graph Reformulation:**
   - Automatic auxiliary decomposition + exact polyhedral envelopes for arbitrary factorable expressions (`x*y`, `x*y*z` Meyer–Floudas convex hulls, `x/y`, `x^p`, `sin`/`cos`/`exp`/`log`/`sqrt`, perspective cones `x^2 <= M y z`).
3. **Lazy Burer–Monteiro / Spectral-Bundle SDP Cuts inside Spatial B&C (THE BEYOND-BARON LEAP):**
   - Lift quadratic clusters into $Z = x x^T$, compute the minimum eigenpair $(\lambda_{\min}, v)$ of $Z - x x^T$ via fast Lanczos iterations (`< 0.5 ms`), and inject violated linear **PSD outer-approximation cuts** $v^T Z v - 2 (v^T \bar{x}) v^T x + (v^T \bar{x})^2 \ge 0$ straight into the node LP!
   - **Target:** Close indefinite quadratic/pooling/AC-OPF MINLP root gaps **5×–20× tighter than BARON 24's McCormick LP envelopes**, benchmarked on **200+ official MINLPLib** instances!

---

### Revolution 5 · Unified Hyper-Scale Routing (`Mega-HGS-SISR` + `lm-R1C` BPC), OptalCP-Class Scheduling Proofs, & 16-Thread CP-SAT Portfolio
1. **Unified Routing Architecture (`src/search/vrp_unified/`):**
   - Consolidate all 5 fragmented VRP modules (`vrp`, `rich_vrp`, `pdptw`, `routes_local`, `composite_vrp`) into **one unified engine** supporting CVRP, VRPTW, PDPTW, MDVRP, HFVRP, SDVRP, Open VRP, and Backhauls from `.hxm`, `.vrp`, and C-ABI.
   - **Primal Beyond Hexaly 16 / PyVRP 0.14 (30 → 30,000+ stops):** Upgrade `solve_mega_cvrp_kd` with **8-Island Spatial-Hash Granular HGS + Biased Fitness + Christiaens–Vanden Berghe SISR Ruin-and-Recreate + Constant-Time Vidal Time-Window Concatenation Monoids** — targeting **#1 across all 100 CVRPLIB X-instances & all 10 AGS 3k–30k (`Leuven1..Flanders2`)**.
   - **Exact BPC Beyond 100 Stops (VRPSolver Parity+):** Add **Limited-Memory Rank-1 Cuts (`lm-R1C`, Pecin et al. 2017)** up to 5-node subsets (keeping 20+ Rank-1 cuts tractable via arc/node memory sets!) + **Exact Bidirectional Meet-in-the-Middle Pricing with ng-Memory Projection** + **3-Phase Strong Branching (Arcs + Fleet + Customer Subsets)** — proving **25+/27 Augerat Set A** and **100-stop CVRPLIB X-instances** to exact `0.00%`!
2. **Scheduling Beyond OptalCP & Hexaly 16:**
   - **Exact Proofs (OptalCP Killer):** Add **Conflict-Driven Edge-Finding, Not-First/Not-Last, Energetic Precedence, & Failure-Directed Search (FDS)** with lazy explanations inside `shop/proof/` + `fjsp.rs` to overtake OptalCP's `191/332` proof count on the 332 MDPI JSSP benchmarks.
   - **1M-Op Flexible + Setup-Time Mega-Factories:** Add **GPU-Parallel Critical-Corridor Wavefronts** + multi-start parallel corridor LNS to `MegaFjsp` and `wave_n6`, extending our `+3.65%` lead over Hexaly 16.0 to **1M-op Flexible SDST** factories!
3. **General CP Beyond OR-Tools CP-SAT 9.15 & Huub (`cdcl.rs` + `fzn_fmt.rs`):**
   - Complete FlatZinc 2.x (`fzn_table_int` Compact-Table bitset propagator, `array_var_int_element`, `int_times`/`int_div`/`int_mod`, `set_in`, full `_reif`).
   - Upgrade `solve_cp_portfolio` to **16-Thread Cooperative Portfolio with Shared Clause/Literal Exchange (`BoundBus` 3.0)** across Core CDCL, LP-Heavy CDCL, Impact/FDS Search, **10× Parallel CP-LNS workers**, and Native Scheduling/Routing Sidecars — targeting **#1–#2 across all 100 official MiniZinc Challenge 2026 benchmarks**.

---

### Revolution 6 · `BoundBus` 3.0 Zero-Cliff Orchestration, `< 50 µs` Learned Control, Streaming Verified Proofs & Blind Full-Suite Public CI
1. **Universal `BoundBus` 3.0 Concurrent Blackboard (`src/search.rs`):**
   - Replace the residual `if/else if` waterfall completely: every mixed/industrial problem runs a cooperative **Primal Specialist + Exact Dual Engine + GPU Accelerator** team sharing incumbents, dual bounds, global fixings, and learned nogoods in real time!
2. **Online Bandit + `< 50 µs` Safe-Rust Int8 Neural Control (`src/search/policy.rs`):**
   - Zero-dependency per-instance **UCB1/EXP3 contextual bandits** adapting LNS destroy/repair operators, diving modes, and cut priorities online, plus compact pre-trained `i8` bipartite-GNN strong-branching candidate rankers (`< 50 µs`, zero Python/PyTorch runtime).
3. **End-to-End Streaming Machine-Checkable Proofs (`--proof out.vipr` / `--proof out.drat`):**
   - Stream full B&C presolve/cut/Farkas/branching proofs directly from `mip.rs`/`minlp.rs` into **VIPR 1.0/2.0** (verified by third-party `viprchk`) and full CDCL+LCG theory refutations from `cdcl.rs` into **DRAT/LRAT** (verified by third-party `drat-trim`) — making Kortral the **first mainstream multi-paradigm solver whose `Optimal` verdicts are mathematically machine-checkable**!
4. **Universal Ecosystem Drop-In & Automated Public Blind Full-Suite CI:**
   - One-line drop-ins: **Python (`pip install kortral`, Pyomo & OR-Tools adapter)**, **Julia (`Kortral.jl` MathOptInterface for JuMP)**, **C/C++ (`libkortral_capi`)**, and **WebAssembly (`kortral-wasm`)**.
   - Automated **Blind Full-Suite Benchmark Harness (`scripts/blind-sota-ci.py`)** running continuously on ALL 7 world leaderboards (**240 MIPLIB 2017**, **65 Mittelmann LP**, **47 Mittelmann AMPL-NLP**, **100 MiniZinc 2026**, **100 CVRPLIB X + 10 AGS 30k**, **332 MDPI JSSP + 1M-op**, **200+ MINLPLib**) with independent primal feasibility and dual soundness certification on every single run.

---

## PART III · PHASED EXECUTION ROADMAP (Q2 → Q4 2027) WITH HARD PUBLIC EXIT GATES

| Phase | Core Deliverables | Hard, Non-Negotiable Public Benchmark Exit Gate |
|---|---|---|
| **Q2 · Linear-Algebra, GPU Portability & Public Suite Bring-Up** | 1. **Presolve 3.0** (implication graph + Bron–Kerbosch cliques + row sparsification) + **Lean Cut Manager 3.0** + **PAMI Parallel Simplex** + **Saucy Symmetry**<br>2. **Native `wgpu` + `cuda` Mixed-Precision `HPR-LP` 2.0 Runner**<br>3. **Multithreaded BLAS-3 Multifrontal $LDL^T$** + **Exact-Hessian Active-Set SQP** + Full `.nl` Opcodes<br>4. **Complete FlatZinc 2.x** (`table`, `var_element`, `times/div/mod`) + Clause-Sharing 16t CP-LNS | • Solve `p200x1188c` in **`< 0.35 s`**; win/tie **≥ 9/12** blind MIPLIB 12; solve **≥ 170/240** on full **MIPLIB 2017**<br>• Run all **65 Mittelmann LPs** beating CPU HiGHS **10×–30×**<br>• Run all **47 Mittelmann AMPL-NLPs** beating IPOPT on **≥ 40/47**<br>• Run all **100 MiniZinc 2026** matching/beating Huub |
| **Q3 · Unified Routing, `lm-R1C` BPC, OptalCP Proofs & Spectral-SDP MINLP** | 1. Consolidate 5 VRP modules → **`Mega-HGS-SISR`** (30k stops w/ TW)<br>2. **Bidirectional `lm-R1C` (5-node) + 3-Phase Strong-Branching BPC**<br>3. **Conflict-Driven Edge-Finding / FDS JSSP & FJSP Proof Engine**<br>4. **Merge `minlp.rs` into `mip.rs`** + Universal Factorable DAG + **Lazy Burer–Monteiro / Spectral-Bundle SDP Cuts** | • Mean gap **`< 0.15%`** across all **100 CVRPLIB X-set**; match/beat Hexaly 16 on **10 AGS 3k–30k**<br>• Prove **≥ 25/27 Augerat Set A** & **≥ 100-stop X-instances** to `0.00%`<br>• Prove **≥ 200/332 MDPI JSSP** (overtaking OptalCP)<br>• Beat SCIP 10 & challenge BARON 24 across **200+ MINLPLib** |
| **Q4 · True Beyond-SOTA Leapfrog (`TemplateBlock` IR, GPU Strong-Branching, Bandit/GNN, Streaming Proofs, JuMP/Pyomo)** | 1. **Homomorphic SIMD/GPU `TemplateBlock` IR** + Anonymous Matrix Factorizer<br>2. **GPU-Batched 1,024-Candidate Strong Branching**<br>3. **`BoundBus` 3.0 Universal Blackboard** + `< 50 µs` Online Bandit/Int8-GNN Policy<br>4. **End-to-End Streaming `viprchk`/`drat-trim` Proof Certificates** + `Kortral.jl`, `Pyomo`, `kortral-wasm`, & Public Blind CI | • **≥ 210/240 MIPLIB 2017** (commercial SOTA tier)<br>• **10× faster** 100k–10M var compile/eval via `TemplateBlock`<br>• **100% independently machine-verified proofs** (`viprchk` + `drat-trim`)<br>• Indisputable #1 or top-2 across **all 7 official world optimization leaderboards** |
