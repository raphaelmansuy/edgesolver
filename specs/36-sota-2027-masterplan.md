# 36 · First-Principles Master Plan to Become Indisputable Market SOTA Across All Optimization Paradigms (December 2026 → 2027)

## Executive Thesis

As of **December 2026**, the optimization market is fractured across seven incompatible silos:
- **MILP / LP (CPU):** COPT 9.0 (`225/240` MIPLIB 2017, `71 s` SGM), Gurobi 12/13, OptVerse 2.0 (`210/240`), HiGHS 1.16 (`185/240`, #1 open-source).
- **Massive LP (GPU):** COPT-GPU (`64/65` Mittelmann LPfeas, `1.00×`), NVIDIA cuOpt 26.06 (`62/65`, `1.07×`), HPR-LP-C (`58/65`, `1.36×`).
- **Constraint Programming:** Google OR-Tools CP-SAT (#1 Gold MiniZinc 2026), Huub (#2 Rust LCG + Difference Logic), IBM CP Optimizer (#4).
- **Scheduling:** OptalCP (`191/332` MDPI JSSP 2026 proofs) and Hexaly 16.0 (industrial mega-scale scheduling & flexible shops).
- **Smooth NLP:** COPT 9.0 (`47/47` Mittelmann AMPL-NLP, `1.00×`), KNITRO 16 (`47/47`, `1.26×`), POUNCE 0.14 (`47/47`, `6.48×`), IPOPT (`42/47`).
- **Global Nonconvex MINLP:** BARON 24, Gurobi 12/13 Global, SCIP 10.
- **Vehicle Routing:** HGS-CVRP (`0.11%` CVRPLIB X), AILS-II (`0.08%–0.19%` XL), PyVRP 0.14 (`0.31%` CVRP / `0.65%` VRPTW / `0.45%` PDPTW), Hexaly 16.0 (`0.5–0.7%` X, 9 new XTW World BKS Dec 2026, `2.7%` on 30k-stop AGS), VRPSolver (exact BPC).

**ZZ Solver's unfair structural advantage** is that it is ONE `#![forbid(unsafe_code)]`, zero-dependency safe Rust core (~51k LOC) that ALREADY beats 4-thread HiGHS on 3/12 blind MIPLIB 2017 instances and 5.6×–7.3× on structured MILPs, sweeps 4-thread CP-SAT 8–0 on classic JSPLIB, beats PyVRP 0.14 (`+0.20%` vs `+0.42%`) on real CVRPLIB X-instances while proving `A-n32-k5` and `A-n37-k5` to exact `0.00%` optimality, solves 100,000-var AC-OPF in `7.36 s`, and already beats Hexaly 16.0 by `~2.0%` on 1,000,000-operation `LTA81–90` JSSP (`specs/20-exchanges.md`).

To move from **strong challenger / specialist leader** to **indisputable market SOTA across every single benchmark above**, we must execute **seven First-Principles breakthroughs** — each attacking a fundamental mathematical, algorithmic, or hardware law rather than tuning heuristics.

---

## Pillar 1 · Catching COPT 9.0 & Gurobi 12/13 on All 240 MIPLIB 2017 & Mittelmann LPopt

### 1.1 Forrest–Tomlin In-Place Sparse LU + PAMI Parallel Dual Simplex + Primal Simplex (`src/search/sparse_simplex.rs`)
- **Why we currently lag on 1,000–10,000-row LPs (`neos-3083819-nubu`, `crew_setpart_60x360`, Mittelmann LPopt):**
  - Our current `SparseBasis` uses Product-Form Eta (PFI) updates, whose nonzeros grow quadratically with pivot count and force expensive full Markowitz refactorization every 112 pivots.
  - We have no **Primal Simplex** for recovering gracefully from degenerate dual-infeasible bases after cutting-plane bursts or crossover push phases, and no **Bixby Triangular Crash** for cold starts.
- **First-Principles Engineering:**
  1. **Forrest–Tomlin (FT) In-Place Sparse LU Update (Forrest & Tomlin 1972; Suhl & Suhl 1993):**
     - On pivot `(leave_r, enter_j)`, compute spike $\bar{a}_q = L^{-1} a_q$ via hypersparse `ftran_L`, replace column `leave_r` of $U$, permute row `leave_r` to the bottom of the spike bump $U_{p:k, p:k}$, and eliminate ONLY the resulting single sparse row spike $r_p^T$ with one row-eta $R_t$ appended to $L$.
     - Result: $U$ stays strictly upper triangular in-place, fill grows linearly instead of quadratically, refactor interval stretches from `112 → 500+` pivots, and child node LP time drops **4×–8×**.
  2. **Bixby (1992) Triangular Crash Basis:** Construct a sparse lower-triangular initial basis prioritizing free/low-cost structural columns and equality rows, cutting cold-start pivots by **3×–5×** on `neos-3083819-nubu` and Mittelmann LPopt.
  3. **Primal Simplex Phase-I/II with Exact Devex/Steepest-Edge Pricing + Bound-Shifting EXPAND:** Automatically switch to Primal Simplex whenever a basis is primal-feasible but dual-infeasible (crossover, cut-pool pruning, degenerate set partitioning).
  4. **PAMI Parallel Dual Simplex Minor Iterations (Huangfu & Hall 2018):** On LPs with $m \ge 1,000$, select $k \in \{4, 8\}$ leaving rows simultaneously, run $k$ parallel hypersparse BTRANs across CPU cores, and perform batched minor pivots inside the $k \times k$ Schur submatrix.

### 1.2 Depth-Limited Local Tree Cuts + Sequential Facet Lifting + Dynamic Orbital Branching (`src/search/cuts.rs`, `src/search/mip.rs`)
- **First-Principles Engineering:**
  1. **Local Tree Cutting Planes (depth $d \le 6$):** Separate local GMI, local Marchand–Wolsey Aggregated VUB c-MIR, and Strong-CG cuts inside the B&C tree using the node's tightened `[w_lx, w_ux]` bounds; tag local cuts with `node_depth` so they automatically pop on backtrack while globally valid root cuts live in a dynamic **Cut Pool** scored by `efficacy × (1 - max_cos) × exp(-age / 20)`.
  2. **Exact Sequential Lifting of Knapsack & Flow Covers (Gu–Nemhauser–Savelsbergh 1998):** Run exact 1D DP lifting over cover complements so every cover cut is a genuine facet of the local knapsack/flow polytope rather than a weak unlifted inequality.
  3. **Dynamic Orbital & Orbitopal Symmetry Branching (Ostrowski et al. 2011):** Compute exact 1-WL color orbits *dynamically at active B&C nodes* (not just root!) and branch on the entire orbit (`x_j = 1` vs. `x_k = 0 for ALL k in Orbit(j)`), collapsing symmetric MIPLIB trees exponentially.
  4. **General-Integer Farkas Conflict Analysis + Optional VIPR Proof Logging:** Generalize `ConflictPool::learn_from_farkas` from pure binary clauses to general bound literals `(x_j <= v)` / `(x_j >= v)` AND emit optional machine-verifiable **VIPR** certificates.

### 1.3 SOTA Primal Heuristic Portfolio (`src/search/mip.rs`)
- **Why `ran14x18-disj-8`, `n5-3`, and `50v-10` still lag HiGHS on primal objective:**
  1. **Objective Feasibility Pump 2.0 (Achterberg & Berthold 2007):** Alternate between rounding `x*` with FBBT propagation (`[x_j]` rounded one-by-one with constraint propagation!) and projecting onto the LP polytope under blended objective $(1 - \alpha) \|x - \tilde{x}\|_1 + \alpha c^T x$, with cycle-breaking multi-flip perturbations. Finds near-optimal feasible solutions on mixed-integer continuous-equality models (`n5-3`, `ran14x18-disj-8`) in milliseconds.
  2. **Local Branching (Fischetti & Lodi 2003) + Proximity Search (Fischetti & Monaci 2014):** Given any feasible incumbent $\bar{x}$, solve a tiny 60-node sub-MIP minimizing Hamming distance $\Delta(x, \bar{x})$ subject to strict improvement $c^T x \le c^T \bar{x} - \delta$ (or minimizing $c^T x$ inside Hamming ball $\Delta(x, \bar{x}) \le k$). Consistently slashes MIPLIB primal gaps by **40%–80%**.
  3. **Adaptive LNS Portfolio (RINS + DINS + Crossover + Mutation):** Combine two distinct pool incumbents (fixing variables where they agree) and run a 40-node sub-MIP.

**Target Gate (Pillar 1):** On all **240 MIPLIB 2017 benchmark instances** (120 s / 2 h), surpass HiGHS 1.16 (`> 190/240` solved, SGM `< 350 s`), zero false optimals, and beat HiGHS on 8+/12 of our blind MIPLIB 12 subset at 5 s.

---

## Pillar 2 · Matching & Beating COPT-GPU & NVIDIA cuOpt 26.06 on Mittelmann LPfeas (100k–30M Row LPs)

### 2.1 Halpern Peaceman–Rachford LP (`HPR-LP`, Chen–Sun–Toh 2025/2026) + Unified `Accelerator` Bridge
- **Why 2026 GPU LP solvers (`COPT-GPU 1.00×`, `cuOpt 26.06 1.07×`, `HPR-LP 1.36×`) beat CPU HiGHS by `16×` on Mittelmann LPfeas:**
  - Classic PDHG converges at $O(1/\sqrt{k})$ in non-ergodic residuals; **Halpern Peaceman–Rachford (`HPR-LP`)** with semi-proximal operator splitting and adaptive primal-dual metric balancing ($\sigma_{k+1}$ updated at every restart using $\sqrt{\|r_p\|/\|r_d\|}$) achieves **$O(1/k)$ non-ergodic KKT convergence** and rapid linear convergence on sharp polyhedra.
- **First-Principles Engineering:**
  1. **Upgrade `accelerators/metal/src/rpdhg.metal` to Fused HPR-LP + `f64`/`f32`-Mixed-Precision Iterative Refinement:**
     - Run fused 40-step command-buffer batches of **Halpern Peaceman–Rachford** in `f32` (4× memory bandwidth on Apple Silicon Metal & NVIDIA Tensor/FP32 units!) with **exact `f64` residual computation & iterative refinement** to reach `1e-8` barrier-class accuracy!
     - Add **Farkas Infimal-Displacement Infeasibility Certificate** ($v_k = z_k - z_{k-1}$) directly on GPU so infeasible/unbounded LPs certify immediately without stalling.
  2. **Seamless `Accelerator` Trait inside `zz-solver` (`src/search/gpu.rs`):**
     - Auto-detect Apple Silicon Metal (`libzz_metal` / dynamic bridge) AND add a portable **WGPU / CUDA backend** (`accelerators/gpu/`) for Linux NVIDIA H100/B200 servers.
     - **Automatic Hybrid Dispatch Policy:**
       - `m <= 6,000`: CPU Forrest–Tomlin Dual/Primal Simplex.
       - `6,000 < m <= 80,000` (sparse banded/AMD): CPU Supernodal $LDL^T$ Mehrotra IPM + Crossover.
       - `m > 50,000` or `nnz > 1,000,000` (when GPU available): **GPU HPR-LP (`1e-6`–`1e-8`) → optional CPU Megiddo–Bixby + FT Crossover**!

**Target Gate (Pillar 2):** Solve all 49 public **Mittelmann LPfeas** instances to `1e-6` (and `1e-8` with iterative refinement) within `1.5×` of NVIDIA cuOpt 26.06 on GPU and **> 10× faster than CPU HiGHS 1.16**.

---

## Pillar 3 · Blowing Out Hexaly 16.0 on Gigantic 100,000–1,000,000-Operation Factories

### 3.1 Honesty Baseline & Why We Can Push Far Past Hexaly 16.0
On the 10 public **1,000 × 1,000 (1,000,000-operation)** Da Col–Teppan JSSP benchmarks (`tai_j1000_m1000_1..10`, i.e., `LTA81–LTA90`):
- **Hexaly 16.0 (10 minutes):** `875,021 – 878,270` (CP Optimizer takes 6 hours for `955k–964k`; OR-Tools, Gurobi, CPLEX fail to find any feasible schedule).
- **ZZ Solver today (`specs/20-exchanges.md`, 10 seconds):** `856,913 – 859,601` (already **2.0% shorter than Hexaly 16.0 in 1/60th the time** via `wave.rs` dependency-aware adjacent swaps!).
- **Why both Hexaly 16 AND our current `wave.rs` still leave 3%–6% makespan on the table (and why Hexaly 16 still wins on 100k–1M-op *Flexible* & *Setup-Time* factories):**
  1. `wave.rs` only tests **distance-1 adjacent swaps `(x, y)`**; an urgent operation buried 5 positions behind non-critical tasks cannot leap forward in a single pass and gets trapped in adjacent-swap local minima.
  2. There is no **macroscopic corridor reorganization** (re-optimizing an entire congested time slice `[t_0, t_0 + W]` across all 1,000 machines simultaneously).
  3. `dense.rs` + `wave.rs` only handles **fixed-machine classical JSSP** — not **100k–1M-operation Flexible Job-Shops (FJSP)**, **Sequence-Dependent Setup Times (SDST)**, or **Multi-Resource Cumulative Factories**.

### 3.2 Five First-Principles Mega-Factory Breakthroughs (`src/search/shop/dense/`)
1. **Generalized Window-$K$ Block-Jump Topological Waves (`wave_n6` in `wave.rs`):**
   - At ready operation `x`, scan forward along consecutive machine successors `y_1 -> y_2 -> ... -> y_K` ($K \le 8$) while every `y_r` has `ready == 1` (exact acyclicity invariant: zero indirect job paths exist from `x` to any `y_r`!).
   - Evaluate **exact Balas–Vazacopoulos N6 block-head insertions** (`y_r` leaps directly ahead of `x -> y_1 -> ... -> y_{r-1}`) and **block-tail deferrals** (`x` drops behind `y_1 -> ... -> y_r`) in $O(K)$ time per ready node, breaking every adjacent-swap plateau with **mathematical zero-cycle guarantee**.
2. **Max-Plus Critical-Corridor Time-Slice Ruin-and-Recreate (`corridor_lns.rs`):**
   - Identify the most congested 15,000–40,000-operation time corridor `[t_0, t_0 + W]` straddling the global critical path.
   - Freeze the exact prefix (`finish <= t_0`) and exact suffix (`start >= t_0 + W`), keeping exact release dates $r_i$ and exact tail delivery times $q_i$ at the boundaries, and re-schedule the active corridor using **Shifting-Bottleneck / Jackson Preemptive Priority (Schrage) + Critical-Block Tabu** — performing macroscopic multi-machine re-orderings impossible for local sweeps!
3. **Physics Renormalization Coarsening for 1M-Op Factories:**
   - Coarsen consecutive non-bottleneck job chains into macro-tasks (`1,000,000 → 50,000` ops), rapidly solve global bottleneck congestion & machine-load balance, then uncoarsen into full Window-$K$ topological wave refinement.
4. **1,000,000-Operation *Flexible* Job-Shop (FJSP) + Setup-Time (SDST) Wave Engine (`dense/fjsp_wave.rs`):**
   - Extend the `Vertex` struct (28 bytes/op = 28 MB for 1M ops!) with eligible-machine lists and setup-class IDs.
   - During every topological wave, evaluate **O(1) cross-machine load-balancing insertions** (moving critical operation `x` off overloaded machine `m_1` into the exact release-time slot on its fastest underloaded eligible machine `m_2`, incorporating `setup[pred_class][x_class] + setup[x_class][succ_class] - setup[pred_class][succ_class]`!) while maintaining exact topological feasibility.
   - Unlocks **100,000 to 1,000,000-operation Flexible + Setup-Time Industrial Factories** running at **> 50 full sweeps/second**!
5. **GPU Parallel Multi-Trajectory Wavefront Engine (`accelerators/metal/src/wave_jsp.metal`):**
   - Pack the 1M-op DAG in 16 MB SoA, run **32–64 parallel randomized/bottleneck-guided wavefront trajectories** directly on GPU unified memory, extract the top-4 schedules + **critical-arc frequency heatmap**, and feed them into CPU Window-$K$ + Corridor LNS!

**Target Gate (Pillar 3):**
- On **1,000,000-operation `LTA81–90` (`tai_j1000_m1000_1..10`)**: push makespan below **`835,000`** in 10–60 s — beating Hexaly 16.0's 10-minute `875k–878k` by **`> 4.5%–5.0%`** (over 40,000 time units shorter!) and 6-hour CP Optimizer by **`> 13%`**.
- On **100,000–1,000,000-operation Flexible + Setup-Time Factories**: compile in `< 1 s`, zero violation, and outperform generic/Hexaly-template schedules by **`> 5%`** in 10 s.

---

## Pillar 4 · Catching COPT 9.0, KNITRO 16 & POUNCE 0.14 on Mittelmann AMPL-NLP & PGLib-OPF

1. **Multilevel Nested Dissection + Supernodal BLAS-3 Safe-Rust $LDL^T$ (`src/search/sparse_ldl.rs`):**
   - Add multilevel graph bisection (Metis-style Nested Dissection) alongside Quotient-Graph AMD for 2D/3D PDEs and non-banded power grids.
   - Amalgamate adjacent elimination-tree columns with identical sparsity into **supernodes** (`width >= 4`), execute dense panel updates with stack-allocated **8×4 safe-Rust FMA microkernels** (auto-vectorized to NEON/AVX-512), and factor independent elimination-tree subtrees in parallel across CPU cores!
2. **Homomorphic Loop-Template SIMD IR (`TemplateBlock` in `src/hxm/` & `src/model.rs`):**
   - Detect repeated `for [i in 0...N]` constraint/objective templates at compile time; store in contiguous **Struct-of-Arrays (SoA)** layout.
   - Execute Function Eval, Reverse-Mode AD Gradient, and **Exact Template-Local Analytic Hessian** (zero graph coloring even with dense global linking constraints!) as branchless 4-wide/8-wide SIMD & GPU kernels — slashing 100k-var AC-OPF from `7.36 s` to **`< 1.5 s`** and scaling to **500,000-variable NLPs**!
3. **Active-Set SQP Engine (`src/search/sqp_nlp.rs`) + Native AMPL `.nl` Reader (`src/nl.rs`):**
   - Warm-startable Active-Set SLQP/SQP (for parametric NLP sequences and MINLP B&B leaf solves) + `.nl` binary/ASCII reader to run all **47 Mittelmann AMPL-NLP benchmarks** unmodified.

**Target Gate (Pillar 4):** Solve **`47/47`** Mittelmann AMPL-NLP instances, beat IPOPT & UNO in shifted geometric mean, and solve 100k-var AC-OPF in `< 1.5 s`.

---

## Pillar 5 · Catching OR-Tools CP-SAT & Huub on MiniZinc Challenge 2026

1. **Lazy On-Demand Integer Literals (`src/search/cdcl.rs`):** Allocate `[x <= v]` Boolean literals only when a propagator or branching decision actually touches threshold `v`, unlocking integer domains up to $\pm 10^9$ (makespans, budgets, coordinates) with zero memory blowup.
2. **Incremental Difference-Logic Theory Solver (`x - y <= c` with Negative-Cycle 1-UIP Explanations):** Directly mirrors **Huub (Difference Logic)**'s #2 MiniZinc 2026 breakthrough — propagating temporal/precedence networks in $O(E)$ with minimal negative-cycle conflict clauses.
3. **Unified LCG Global Propagator Library + 8-Thread Shared-Clause Portfolio + FlatZinc (`.fzn`) Reader:**
   - Pluggable LCG propagators emitting minimal 1-UIP explanations: **Régin/Hall-Set `AllDifferent`**, **Energetic + Timetable `Cumulative`**, **Edge-Finding `NoOverlap`**, **`Circuit`**, **`Table`**, and **`Element`**.
   - 8 concurrent workers (Core-Guided OLL/MaxHS + LP-Guided + Pure CDCL + Difference-Logic + CP-LNS + Feasibility Jump) exchanging unit/binary/LBD≤3 clauses and atomic bounds.

**Target Gate (Pillar 5):** Top-3 overall on the official **100-instance MiniZinc Challenge 2026** suite (challenging OR-Tools CP-SAT and Huub).

---

## Pillar 6 · Global Nonconvex MINLP (MINLPLib) & Exact/Mega-Scale Routing (CVRPLIB X/XL/XTW/AGS)

1. **Global MINLP (`src/search/minlp.rs` merged into MILP B&C):**
   - Run Spatial Branching & McCormick/OA/Trig separation *directly inside* the Pillar-1 Forrest–Tomlin + Marchand–Wolsey + Farkas-Conflict MILP B&C engine.
   - Add **Spectral Eigenvalue Quadratic Cuts ($x^T Q x$)**, **Perspective Reformulation ($x^2/y$)**, **Edge-Concave Multilinear Facets ($xyz$)**, **Tree-Wide Dual-Multiplier Marginals + Selective OBBT**, and **Warm-Started Active-Set SQP leaf solves**.
2. **Routing Unification (`src/search/vrp.rs` + `vrp_cg.rs`):**
   - Unify the 5 routing engines behind ONE **Parametric Vidal-Monoid REF Engine** with **$k$-d Tree Granular Neighborhoods** and **Bi-Level Sector Decomposition** scaling cleanly to **30,000-stop AGS (`Leuven1..Flanders2`)** and **1,000-stop XTW VRPTW**.
   - Add **Bidirectional $ng$-Route Labeling + Limited-Memory Rank-1 (Subset-Row) Cuts + Strong Arc/Fleet Branching** in `vrp_cg.rs` to prove exact `0.00%` optimality on CVRPLIB X-instances up to `n = 150`.

---

## Pillar 7 · Execution Roadmap & Blind Public Benchmark CI Contract

| Wave | Focus | Exact Modules | Hardest Public Exit Gate |
|---|---|---|---|
| **Wave A** | **Forrest–Tomlin LU + Primal Simplex + Local Tree Cuts + Feasibility Pump 2.0 + Local Branching** | `sparse_simplex.rs`, `cuts.rs`, `mip.rs` | Beat HiGHS 1.16 on `>= 8/12` blind MIPLIB 2017 (5 s); `> 190/240` full MIPLIB 2017 |
| **Wave B** | **Window-$K$ Block-Jump Waves + Corridor LNS + 1M-Op Flexible/SDST Factory Engine** | `shop/dense/wave.rs`, `shop/dense/corridor.rs`, `shop/dense/fjsp_wave.rs` | `< 835,000` on all 10 `LTA81–90` (`> 4.5%` better than Hexaly 16 in 10–60 s); 1M-op FJSP `< 1 s` compile |
| **Wave C** | **GPU HPR-LP (`f32` + `f64` Refinement) + Unified `Accelerator` Bridge (Metal + WGPU/CUDA)** | `accelerators/metal/src/rpdhg.metal`, `src/search/gpu.rs` | Within `1.5×` of cuOpt 26.06 on 49 public Mittelmann LPfeas; `> 10×` faster than CPU HiGHS |
| **Wave D** | **Supernodal BLAS-3 Multifrontal $LDL^T$ + Homomorphic `TemplateBlock` SIMD IR + Active-Set SQP + `.nl`** | `sparse_ldl.rs`, `model.rs`, `hxm/`, `sqp_nlp.rs`, `nl.rs` | `47/47` Mittelmann AMPL-NLP; 100k-var AC-OPF `< 1.5 s` |
| **Wave E** | **Lazy-Literal Difference-Logic CDCL + LCG Global Propagators + `.fzn` + Unified BPC/30k-Stop VRP + Global MINLP** | `cdcl.rs`, `minlp.rs`, `vrp.rs`, `vrp_cg.rs` | Top-3 MiniZinc 2026; `< 0.20%` CVRPLIB X; `< 1.5%` 30k-stop AGS; `0.00%` BPC up to `n=150` |

**Non-Negotiable Verification Rules:**
- Every wave must pass `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `#![forbid(unsafe_code)]` in root crate, zero external Cargo dependencies in root `Cargo.toml`, 100% unit/integration tests, 33/33 original vendor `.hxm` quality checks, **zero dual-bound soundness violations**, and **blind public benchmark regression CI** reporting Shifted Geometric Mean (SGM10), Primal Integral, and worst-decile latency.
