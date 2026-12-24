# 28 · Beyond Hexaly: Multidisciplinary First-Principles Blueprint (Optimization, Mathematics, Physics & Software/GPU Engineering)

**20 December 2026** · [Phase 5 results](27-phase5-results.md) · [Master plan](22-masterplan.md)

After Phase 5 (`36,412` lines of `#![forbid(unsafe_code)]` Rust + Apple Silicon Metal GPU kernels, `141/141` tests, `33/33` vendor checks), Kortral already matches or exceeds Hexaly 16.0 on clean JSSP, FJSP, RCPSP, CVRP, 1,000-stop VRPTW, 100-stop Li & Lim PDPTW (9/10 World BKS), MD-HFVRP, dense/Big-M/clique MILPs, 1.2M-nnz GPU LPs, 10,000-variable constrained NLPs, small global nonconvex MINLPs, and sparse+dense GPU spin glasses.

This document lays out the **first-principles multidisciplinary architecture** required to close *every* remaining gap—including **100% Hexaly Modeler (`.hxm`) language completeness**—and **exceed Hexaly 16.0 by a large margin across every problem family**.

---

## 1 · Complete Hexaly Modeler (`.hxm`) Full-Language Audit & Completion Plan

Auditing `src/hxm/{parser.rs, mod.rs, expressions.rs, runtime.rs, machine.rs}` against the complete Hexaly Modeler specification exposes the exact language gaps to close for **100% drop-in `.hxm` compatibility**:

### 1.1 Core Syntax, Types & Control Flow (`src/hxm/parser.rs`, `src/hxm/mod.rs`)
* **First-Class Maps / Dictionaries & Structs/Objects (`m["key"] = val`, `obj.field`, `{ k: v }`, `for [k, v in map]`):** Hexaly Modeler relies heavily on associative maps (`map()`), string-keyed arrays, and anonymous records/classes for real industrial data ingestion. Add `Val::Map(usize)` (`IndexMap`-style ordered key-value store with string/number keys) and dot-property access (`a.b = c`) alongside array indexing.
* **First-Class Lambdas & Higher-Order Functions (`local f = x => ...;`, `local f = function(a, b) { ... };`):** Needed for custom cost functions, `sort(arr, (a, b) => ...)`, `filter`, `map`, and reusable model components (`src/hxm/expressions.rs`).
* **Missing Control Flow & Error Handling:** `switch / case / default`, `try { ... } catch (e) { ... }`, `do { ... } while (...)` edge cases, `in` membership operator (`x in arr`), string interpolation / escape sequences (`\n`, `\t`, `\"`), `++` / `--` unary inc/dec, bitwise operators, `true`/`false`/`Infinity`/`NaN` literals, and `import` / multi-file `use` modules.
* **Dynamic Array Methods:** `arr.add(x)`, `arr.remove(i)`, `arr.clear()`, `arr.sort()`, `arr.contains(x)`, `arr.indexOf(x)`, `arr.keys()`, `arr.values()`, `arr.reverse()`.

### 1.2 Full Standard Libraries (`src/hxm/runtime.rs`)
* **`math`:** `PI`, `E`, `abs`, `min`, `max`, `floor`, `ceil`, `round`, `trunc`, `sign`, `sqrt`, `cbrt`, `pow`, `exp`, `log`, `log10`, `log2`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `sinh`, `cosh`, `tanh`, `hypot`, `random()` (seeded deterministic PRNG!).
* **`io` & File Formats:** Multiple simultaneous `io.openRead` / `io.openWrite` handles (currently `Compiler` holds only 1 `data` and 1 `file`!), `io.readFile`, `io.writeFile`, `io.exists`, CSV parsing (`csv` module), and native **`json` module** (`json.parse`, `json.stringify` — zero extra deps since `serde_json` is already in `Cargo.toml`!).
* **`string`:** `substring`, `replace`, `toLowerCase`, `toUpperCase`, `indexOf`, `lastIndexOf`, `padLeft`, `format`, `regex`/glob matching.
* **`time` / `date`:** ISO-8601 date/timestamp parsing to epoch seconds (essential for enterprise shift/routing/supply-chain `.hxm` models!).

### 1.3 Full Optimization Modeling Primitives (`src/hxm/expressions.rs`, `src/model.rs`)
* **Collection Operators on Lists & Sets:**
  * `disjoint(list_1, ..., list_k)` and `cover(list_1, ..., list_k)` on **`list`** variables (currently `collections()` line 1029 rejects `disjoint`/`cover` on lists — vital for **prize-collecting VRP, selective routing, optional customer visits, and shift assignment**!).
  * `distinct(x_1, ..., x_k)` (`AllDifferent` global constraint — lifted to a native `Op::AllDifferent` with $O(k)$ incremental collision delta!).
  * `sort(arr)` / `sort(list, key)` and `sum(list, ...)` / `min(list, ...)` / `max(list, ...)` / `prod(list, ...)` with **arbitrary lambdas** (not only `table[j]`).
  * `at(array, expr)` with nested dynamic dimensions (`a[i][j][k]`) and **lifted `Op::Table3D`** + safe `default` on out-of-bounds.
  * **Route & Optional-Interval Warm Starts (`param()`):** Lift the `"route warm starts unsupported"` restriction in `src/hxm/mod.rs:360`, and support full `optionalInterval` inside `disjoint` / `cumulative` / `Machine` constraints!
  * **Black-Box External Functions (`doubleFunction` / `intFunction`):** Wire directly into our `src/search/bbo.rs` (IPOP-CMA-ES + surrogate-assisted RBF/GP optimization!).
  * **Multi-Objective & Solver Parameters (`param()`):** `hxObjectiveBound[k]`, `hxObjectiveThreshold[k]`, `hxTimeBetweenDisplays`, `hxVerbosity`, `hxIterationLimit`, `hxNbThreads`, plus **solution status / bound inspection inside `output()`** (`hxSolution.status`, `hxSolution.objectiveBound`, `hxSolution.gap`) and **user progress callbacks (`hxCallback`)**!
  * **General Lifted Scan Compiler:** Replace the 3 hand-matched scan templates (`ListSumTable`, `ListTwLate`, `ListMaxPrefixSum`) with a **Universal Monoid/Scan Bytecode Op (`Op::ListScan(ScanKernel)`)** so *any* recursive route/schedule scan (time windows + driver breaks + battery SoC recharging + temperature decay + multi-compartment loads) compiles to **1 single DAG node** instead of $O(K \cdot N)$ unrolling!

---

## 2 · Multidisciplinary First-Principles Breakthroughs to Exceed Hexaly

Hexaly's core strength is an incremental CPU local-search DAG coupled with CPU MIP/NLP/CP/CG relaxations. To **exceed Hexaly by a large margin on every aspect**, Kortral should combine four disciplines that Hexaly does not unify:

### Discipline A · Optimization (Closing Every Algorithmic Frontier)

1. **Full Industrial MIPLIB 2017 Supremacy (50,000+ Constraints):**
   * **Sparse Interior-Point Barrier Solver (Mehrotra Predictor–Corrector IPM + AMD Fill-Reducing Sparse Cholesky $LDL^T$):** Dual Simplex slows down on dense-basis / ultra-degenerate 50,000-row network/supply-chain LPs, while first-order rPDHG slows down on ill-conditioned $10^{10}$ matrices. Adding a **Sparse AMD-Ordered Supernodal $LDL^T$ Mehrotra IPM** (in pure safe Rust, parallelized on CPU + GPU SpMV!) + **Simplex Crossover** gives exact $10^{-10}$ solutions in 15–30 iterations regardless of degeneracy or condition number.
   * **Group-Theoretic Symmetry Breaking (Orbital Branching & Orbitopes — Ostrowski et al. 2011; Kaibel–Pfetsch):** Detect column permutations preserving $(A, b, c, l, u)$ via **Weisfeiler–Leman 1-WL color refinement** on the bipartite constraint-variable graph in $O(\text{nnz} \log n)$, automatically breaking symmetry on identical trucks, identical bins, identical machines, and identical warehouses (often slashing B&B trees by **$100\times\text{–}10{,}000\times$**!).
   * **Full Industrial Cut Suite:** Add **Flow-Cover Cuts** (Padberg–Van Roy–Wolsey, huge on fixed-charge network design), **RLT-1 (Reformulation-Linearization Technique) Cuts** for quadratic/bilinear MIPs, **Strong-CG / Gomory with Cut-Pool Aging & Row-Aggregation**, and **1-UIP Conflict-Driven Clause Learning (CDCL, Achterberg 2007)** when FBBT/Dual Simplex detects node infeasibility.
   * **Sparse-Dual-Simplex Warm-Start & Hyper-Sparse Gilbert–Peierls DFS FTRAN/BTRAN:** Upgrade `sparse_simplex.rs` from dense `work[0..m]` scan to true $O(\text{nnz}(\text{result}))$ **topological DFS reachability** (`Gilbert–Peierls 1988`), boosting large sparse pivot speed by **10×–30×** on $m = 5{,}000\text{–}30{,}000$.

2. **Branch-Price-and-Cut (BPC) & Universal Routing Bounds (`< 1%` Gap Across ALL CVRPLIB X & Solomon VRPTW):**
   * **Metal GPU Parallel $ng$-Route & Resource-Constrained Shortest-Path (RCSPP) Pricing:** Move `vrp_cg.rs`'s $ng$-route DP onto Apple Silicon Metal GPU (1 threadgroup per `(q, i)` or parallel over all $n$ nodes & 32 masks simultaneously!) — achieving **20×–50× faster pricing** so even $Q = 1{,}000$ instances (`X-n106..X-n129` and 500-stop VRPTW) converge to **`0.5%–2.5%` certified gaps in <200 ms**!
   * **Rounded Capacity Cuts (RCCs — Lysgaard–Letchford–Eglese 2004) + Limited-Memory Rank-1 Subset-Row Cuts (Pecin–Pessoa–Poggi–Uchoa 2017):** Separating RCCs and 3-customer Chvátal–Gomory rank-1 cuts inside the $ng$-route master closes the remaining LP integrality gap on CVRP/VRPTW/PDPTW from ~2.5% straight to **`0.0%–0.5%`** (matching VRPSolver / exceeding Hexaly's column-generation bounds!).
   * **Branching on Arcs & Ryan–Foster Pairs:** Turns our certified lower bound into an **exact Branch-Price-and-Cut optimality prover** for CVRP, VRPTW, and PDPTW!

3. **Large-Scale (10,000-Variable) Nonconvex Global MINLP & Sparse-Hessian Interior-Point NLP:**
   * **Exact Pearlmutter Forward-over-Reverse Hessian-Vector Products ($H v$) & Sparse Hessian Coloring (Curtis–Powell–Reid / Gebremedhin–Manne–Pothen):** Compute the exact sparse Hessian of a 10,000-variable NLP DAG in ~10–20 AD passes (instead of 10,000!) and solve via **Primal-Dual Interior-Point Filter-Line-Search (Wächter–Biegler IPOPT architecture)** with Sparse $LDL^T$ KKT inertia correction — handling 10,000-variable AC-OPF, chemical processes, and trajectory optimization to $10^{-10}$ feasibility!
   * **10,000-Var MINLP via Feasibility-Pump MINLP + Outer-Approximation / Extended Cutting Planes (Bonami–Biegler / Quesada–Grossmann) + Optimality-Based Bound Tightening (OBBT) + Affine Arithmetic:**
     * Replace pure interval arithmetic in `minlp.rs` with **First-Order Affine Arithmetic** ($\hat{x} = x_0 + \sum x_i \varepsilon_i$, canceling linear dependencies like $x - x = 0$ instead of $[-2, 2]$!) — shrinking spatial B&B boxes by **$5\times\text{–}50\times$**!
     * Use **Parallel Multi-Threaded Spatial B&B** + **GPU-Batched McCormick LP Screening** for 500–5,000 variable nonconvex MINLPs!

4. **Universal Automatic Model Decomposition (The True Killer for "Messy Enterprise Soup"):**
   * **Bipartite Community Detection (Louvain / Spectral Modularity) on the Compiled DAG:** Automatically partition any arbitrary user `.hxm` model into coupled structural blocks: `{Routing Blocks} ∪ {Scheduling Blocks} ∪ {MILP Linear Core} ∪ {Continuous NLP Core}` connected by coupling variables `y`.
   * **Hybrid Benders / Lagrangian / ADMM Matheuristic Orchestrator:**
     * Routing blocks run Vidal-monoid HGS/ALNS with Lagrangian dual prices from the coupling constraints;
     * Scheduling blocks run Disjunctive/Cumulative CP-SAT + Critical-Path Tabu;
     * Linear/Binary blocks run Exact Dual-Simplex MILP / RINS;
     * Continuous nonlinear blocks run Reverse-Mode AD L-BFGS / IPM;
     * **All running cooperatively in parallel, exchanging primal incumbents and Lagrangian dual multipliers** so adding a warehouse binary or nonlinear fuel equation to a 1,000-stop VRPTW NEVER degrades routing speed!

---

### Discipline B · Mathematics (Deeper Structural Leverage)

1. **Monoid-Algebraic Segment Trees for Incremental $O(\log L)$ General Scans (`Op::ListScan`):**
   * Any associative operator $(S, \oplus)$ — distance, cumulative load, max-prefix load (PDPTW!), Vidal time-window time-warp, battery SoC with linear/piecewise charging, sequence-dependent setup times, makespan critical path — forms a **monoid**.
   * Maintaining a flat binary **Segment Tree** per list inside `Model::State` makes *any* splice/relocate/2-opt/swap evaluation **$O(\log L)$ instead of $O(L)$** directly inside the generic DAG evaluator — giving Hexaly-beating incremental speed on *arbitrary* user-defined business constraints!
2. **Burer–Monteiro Low-Rank Riemannian SDP Relaxation on Apple Silicon Metal GPU:**
   * For Max-Cut, QUBO, QAP, Graph Partitioning, Community Detection, and Nonconvex QCQP/MINLP: factor the PSD matrix $X = V V^T$ ($V \in \mathbb{R}^{n \times r}$, $r \approx \sqrt{2m}$) on the **Oblique Riemannian Manifold** ($\|v_i\|_2 = 1$).
   * Optimize $\max \langle W, V V^T \rangle$ on Metal GPU via **Riemannian L-BFGS / Barzilai–Borwein** in milliseconds for $n = 10{,}000+$ vertices — yielding:
     * **Goemans–Williamson hyperplane-rounded primal warm starts** within 1% of global optimum in milliseconds, AND
     * **Exact Certified Spectral/SDP Global Upper Bounds** (via dual eigenvalue shift $\lambda_{\max}(L(y))$ with exact Weyl/Gershgorin safe error margin!) — giving **proven tight optimality gaps on Max-Cut, QUBO, and nonconvex QCQPs where LP relaxations have 30%–50% gaps!**
3. **Tropical (Max-Plus) Algebra for Exact Scheduling Sensitivity & Lookahead:**
   * Represent JSSP/FJSP/RCPSP precedence networks as linear operators over the **Max-Plus Semiring** $(\mathbb{R} \cup \{-\infty\}, \max, +)$. Criticality, head/tail $(r_i, q_i)$ bounds, and exact lower-bound impact of adding disjunctive arcs become sparse tropical matrix-vector products—unifying JSSP, FJSP, Flow-Shop, and RCPSP under one exact algebraic propagation engine!
4. **Affine Arithmetic + McCormick–Tsoukalas–Mitsos Multivariate Envelopes:**
   * Tighter than factorable binary McCormick on trilinear ($x y z$) and fractional ($x / (y + z)$) terms common in blending, pooling, and chemical engineering.

---

### Discipline C · Physics (Escaping Glassy Rugged Landscapes Where Classical Solvers Stall)

1. **Isoenergetic Cluster Moves (ICM / Houdayer 2001 — Zhu–Ochoa–Katzgraber 2015) on Metal GPU:**
   * Standard single-spin Parallel Tempering stalls on frustrated spin glasses and QUBO/Max-Cut/QAP/MIS landscapes with macro-scale domain walls.
   * **Physics Breakthrough:** Run **two independent replica ladders $(A, B)$** at every temperature $\beta_r$. Compute the overlap mask $q_i = s_i^{(A)} \cdot s_i^{(B)}$; identify a connected percolation cluster of sites where $s^{(A)}$ and $s^{(B)}$ disagree, and **swap the entire cluster simultaneously between replicas $A$ and $B$**!
   * Because the boundary energy change is **identically zero** ($\Delta H_{\text{total}} = 0$), the swap is accepted with **probability 1.0 (exact detailed balance!)** while tunneling instantaneously across massive Hamming-distance barriers!
   * Adding ICM to `accelerators/metal/src/ising.metal` turns Kortral's Metal GPU engine into a **supercomputer-class spin-glass/QUBO solver** orders of magnitude stronger than classical CPU Tabu or Simulated Annealing.
2. **Simulated Quantum Annealing (SQA / Path-Integral Monte Carlo via Suzuki–Trotter Decomposition) on Metal GPU:**
   * Map a discrete binary optimization problem $H_P(s)$ onto $P = 32\text{–}64$ coupled Trotter slices with transverse tunneling field $\Gamma(t)$:
     $$H_{\text{eff}} = \frac{1}{P} \sum_{\tau=1}^P H_P(s^{(\tau)}) - J_\perp(t) \sum_{\tau, i} s_i^{(\tau)} s_i^{(\tau+1)}, \qquad J_\perp = -\frac{T}{2} \ln \tanh\!\left(\frac{\Gamma}{P T}\right).$$
   * Thin, tall energy barriers (common in binary MILP feasibility, SAT, QAP, and scheduling) are **quantum-tunneled through** rather than thermally climbed over! Each GPU threadgroup owns the $P$ Trotter slices of a replica in **fast 32 KB threadgroup SRAM**!
3. **Symplectic Hamiltonian / Underdamped Langevin Dynamics (HMC / Stormer–Verlet) for Nonconvex Multimodal Continuous NLPs:**
   * On rough, multimodal high-dimensional continuous landscapes (molecular conformation, portfolio/pricing with trigonometric/log-barrier traps, neural/black-box simulators), pure L-BFGS traps in the nearest local basin while CMA-ES slows down past $n = 200$.
   * **Symplectic Leapfrog (Velocity-Verlet) Momentum Dynamics** with exact Reverse-Mode AD gradients $\nabla f(x)$ + periodic momentum refresh + L-BFGS local quenches explores high-dimensional multimodal basins in $O(n)$ per step!
4. **Feedback-Optimized Temperature Ladders (Katzgraber–Trebst–Huse–Troyer 2006):**
   * Automatically concentrate Parallel Tempering replicas around the **statistical-mechanics phase-transition critical temperature $\beta_c$** (maximizing round-trip replica diffusion flow across the ladder instead of fixed geometric spacing!).
5. **Renormalization-Group Multi-Level Coarsening (for 10,000–1,000,000-Variable Routing, Partitioning & Scheduling):**
   * Recursively contract strongly coupled customers/vertices/tasks into super-nodes, solve the coarse problem rapidly to global quality, then uncoarsen level-by-level with fast local refinement (Vidal/SISR/Tabu) — scaling Kortral cleanly to **100,000-stop routing and 1,000,000-vertex graph partitioning**.

---

### Discipline D · Software, Systems & Hardware Engineering

1. **Flat-Arena Bytecode / SIMD-Vectorized DAG Evaluator:**
   * Currently `Model::eval` interprets `enum Op` with `String` matches (`Op::Call(String)` matching `"+"`, `"*"`, `"sum"`, ... on EVERY node evaluation!).
   * **First-Principles Systems Win:** Replace `Op::Call(String)` with a **compact `u8` Opcode enum (`OpCode::Add`, `Sub`, `Mul`, `Div`, `Sum`, `Max`, ...)** + contiguous flat argument index arena `arg_pool: Vec<u32>` (eliminating pointer-chasing `Vec<Id>` per node!).
   * Expected speedup across ALL DAG evaluations (NLP, AD, MINLP, General/Composite LAHC, Verification): **4×–8× faster raw evaluation & 3× lower cache footprint** with `#![forbid(unsafe_code)]` intact!
2. **Unified Native C-ABI Shared Library (`libkortral.dylib` / `.so` / `.dll`) + Zero-Overhead In-Process SDKs:**
   * Expose a clean `extern "C"` FFI crate (`bindings/c-abi/`, keeping root crate `#![forbid(unsafe_code)]`!) enabling **zero-serialization, in-process Python (`ctypes`), C, C++, C#, Java (Panama/JNI), and Go SDKs** with real-time progress callbacks, warm-start injection, incremental re-optimization (modify one parameter/bound and re-solve in microseconds!), and thread-safe cancellation.
3. **Adaptive GPU/CPU Heterogenous Scheduler (Metal + Multi-Core CPU Cooperative Portfolio):**
   * Automatically launch Apple Silicon Metal GPU alongside 8 CPU P-cores in one unified `solve()` call:
     * **LP/MILP:** Metal GPU rPDHG + CPU Sparse Simplex / IPM race & exchange bounds;
     * **Max-Cut / QUBO / QAP:** Metal GPU Hybrid PT+ICM+SQA+Tabu + CPU Burer–Monteiro SDP bound;
     * **CVRP / VRPTW / PDPTW:** CPU HGS/ALNS primal search + Metal GPU $ng$-Route Column Generation pricing running *simultaneously* so primal search loses ZERO wall-clock time while producing `< 2%` certified bounds!
4. **Independent Mathematical Proof Certificates & Deterministic Replay:**
   * Emit auditable certificates (DRAT/LRAT-inspired disjunctive proof logs for JSSP/FJSP, Neumaier–Shcherbina dual certificates for LP/MILP, Dinkelbach–Farley $ng$-route dual certificates for CVRP, outward-rounded interval/McCormick spatial-tree certificates for MINLP) — a level of **verifiable mathematical trust** that closed-source black-box commercial solvers do not give users.

---

## 3 · Phased Execution Roadmap (Phases 6 → 8)

| Phase | Target Milestones | Falsifiable Exit Gate |
|---|---|---|
| **Phase 6 · Full `.hxm` Language + Flat-Arena `OpCode` Engine + Native C-ABI** | Complete `.hxm` language parity (`Map`, first-class lambdas, `switch`, `try/catch`, multi-stream `io`/`json`/`csv`/`math`/`string`, `disjoint`/`cover` on lists, `distinct`, universal `Op::ListScan`, route warm starts, `output()` solution metadata); replace `Op::Call(String)` with flat `OpCode` + `arg_pool`; add `bindings/c-abi` in-process Python SDK. | 100% of Hexaly public `.hxm` example idioms compile & verify; ≥3× raw DAG/AD eval speedup; 10,000-var NLP drops from 0.41 s → <0.15 s. |
| **Phase 7 · GPU $ng$-Route BPC + Burer–Monteiro GPU SDP + Physics ICM/SQA GPU** | Metal GPU $ng$-route pricing + RCC/Subset-Row cuts (simultaneous with CPU HGS); Metal GPU Burer–Monteiro Riemannian SDP (primal + certified spectral bound for Max-Cut/QUBO/QCQP); Metal GPU Houdayer ICM + Suzuki–Trotter SQA + adaptive phase-transition $\beta$-ladder. | `< 3%` certified CVRP gap across *all* `A-n32..A-n80` and `X-n101..X-n129` in <1 s; certified SDP bounds `< 2%` on Max-Cut/Ising; beats classical Tabu & SA across 1,000–10,000 spin QUBOs. |
| **Phase 8 · Full MIPLIB 2017 & 10,000-Var Global MINLP / Automatic DAG Decomposition** | Sparse AMD-Cholesky Mehrotra IPM + Crossover; 1-WL Orbital Symmetry Breaking; Flow-Cover + RLT + CDCL conflicts; Gilbert–Peierls hyper-sparse FTRAN/BTRAN; Affine-Arithmetic + OBBT + Sparse-Hessian IPOPT-style NLP/MINLP; Louvain Automatic DAG Decomposition + ADMM/Lagrangian Matheuristic Orchestrator. | Solves 50,000-constraint degenerate MIPLIB LPs to $10^{-9}$; proves 10× more symmetric MILPs optimal faster than HiGHS; solves 5,000-var OPF/NLP & 1,000-var nonconvex MINLP; matches specialist speed on messy 1,000-stop Location-Routing+Scheduling+NLP composite models. |
