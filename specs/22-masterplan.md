# 22 · First-principles master plan: transforming Kortral into a 100× next-generation universal optimizer

**19 December 2026** · [Design record](README.md) · [Engine invariants](03-engine.md) · [15.0 gap analysis](07-gap-analysis.md) · [Frontier comparison](15-frontier.md) · [Relaxations](21-relaxation.md)

**Scope.** This document is a research and architecture specification, not a report of completed code. It formalizes a first-principles engineering blueprint to evolve Kortral from a 13.5k-line Rust specialist (v0.2) into a unified, open-source, hardware-native mathematical optimizer designed to outperform Hexaly by **10×–100×** in time-to-target, scale ceiling, and primal–dual convergence across broad optimization families—while preserving Kortral’s core invariants of inspectability, determinism, independent verification, and scientific honesty.

---

## 0 · First-principles diagnosis: what "100× better" actually means, and where it is physically possible

### The honest boundary of a 100× claim

No algorithm can beat a mature commercial solver by 100× on *every* instance uniformly. Three physical and mathematical ceilings apply:

1. **No Free Lunch & NP-hardness.** Worst-case exponential trees exist for every complete algorithm on NP-hard problems.
2. **Amdahl’s Law on tiny instances.** If a small LP or job shop already finishes in 0.5 ms due to memory-access latency, a 100× speedup (5 µs) is bounded by L1/DRAM physics and process overhead.
3. **Saturated optimal baselines.** On classic single-family benchmarks where specialized solvers already reach optimality in sub-second time (e.g., small TSPs or easy 1D knapsacks), there is no 100× quality gap left to capture.

Therefore, **"100× better than Hexaly"** must be formalized as a **multi-metric, falsifiable engineering objective** evaluated on **identical hardware, identical wall-clock budgets, and unseen holdout instances**:

| Dimension | Formal Metric | Where 10×–100× is physically achievable |
|---|---|---|
| **Time-to-Target (TTT)** | Shifted geometric mean wall time to reach the incumbent quality (or primal–dual gap) achieved by Hexaly at 60 s / 600 s | Large-scale LP/MILP/network models (via GPU rPDHG), large routing & scheduling (via compiled monoid moves + GPU parallel neighborhoods), hard CP/scheduling proofs (via unified LCG + conflict learning) |
| **Anytime Primal–Dual Integral** | $\int_{t_0}^{T} \frac{U(t) - L(t)}{\max(|U(t)|, 1)} \, d(\log t)$ | Hybrid models where dual bounds currently stall in pure local search or explode in pure MIP |
| **Scale Ceiling** | Maximum variables / operations / stops solved to $<1\%$ gap within 60 s and fixed RAM | 1M–100M variable LP/supply-chain, 100k-stop routing, 1M–10M-operation flexible/industrial scheduling |
| **Zero-Cliff Generality** | Performance degradation when adding realistic side constraints (time windows, alternative resources, nonlinear costs, binary coupling) | Replacing whole-model pattern recognition with composable sub-structure decomposition |
| **Worst-Decile Reliability (P90)** | 90th-percentile optimality gap across unseen industrial instances | Cooperative heterogeneous CPU+GPU portfolio with adaptive online credit assignment |

### Why v0.2 cannot get there incrementally: the "Cliff of Specialization"

An audit of Kortral v0.2 (`13,576` lines of Rust in `src/`) exposes its exact structural bottleneck:

* **46% (`6,250` LOC — `src/search/shop*`):** World-class classical fixed-machine, fixed-duration Job-Shop Scheduling (already beating published Hexaly 16.0 10-minute makespans on 1,000 × 1,000 million-operation instances in ~10 s on M4 Max).
* **26% (`3,526` LOC — `src/hxm/`):** Partial `.hxm` parser/interpreter/dense-lowering frontend (15 tested templates; fails before search on `flexible_jobshop.hxm`).
* **19% (`2,545` LOC — `src/search/*.rs`, `cluster.rs`, `median.rs`):** Eight narrow whole-model pattern recognizers (symmetric integer CVRP, 1D knapsack, pure Max-Cut, pure flow shop, pure QAP, identical-capacity bin packing, k-means, p-median).
* **9% (`1,255` LOC — `src/model.rs`, `src/search.rs`):** The generic fallback engine—a single-threaded `BinaryHeap` DAG propagator paired with a 60-line first-improvement hill climber (`descend`), **no** LP/Simplex/Interior-Point solver, **no** Branch-and-Cut, **no** general CP propagation, **no** metaheuristic escape, and **no** general dual bounds.

Whenever a user adds **one realistic business constraint**—delivery time windows, asymmetric street distances, flexible machine choices, sequence-dependent setups, or a second knapsack dimension—v0.2’s whole-model recognizer returns `None` and the solver falls off a cliff into `descend`.

### Where Hexaly itself has structural vulnerabilities

Hexaly (evolved over ~15 years from CPU-centric LocalSolver 2010–2014 into an enriched MIP/CP/local-search hybrid) has four deep architectural constraints that a clean-sheet 2026 Rust + GPU design can exploit for order-of-magnitude gains:

1. **CPU-bound linear & conic algebra.** Traditional Simplex and sparse-factorization Interior-Point methods hit memory-bandwidth and sequential fill-in walls at $10^6\text{–}10^8$ variables. Modern matrix-free **GPU First-Order Primal-Dual methods (rPDHG / cuPDLPx / HPR-LP)** run at 1–3 TB/s HBM bandwidth and deliver $10\times\text{–}100\times$ faster LP/QP relaxations and dual bounds at massive scale.
2. **Interpreter / dynamic-graph overhead inside inner search loops.** Evaluating general expression graphs via virtual dispatch or heap-scheduled queues wastes 10×–30× CPU cycles compared to **static bitset-leveled incremental monoids and JIT-compiled native/SIMD move kernels**.
3. **Bolt-on vs. IR-native decomposition.** Retrofitting automatic Dantzig-Wolfe, Benders, and LCG onto an existing engine forces awkward bridges between representations. Making **lifted symbolic blocks + equality-saturation (e-graph) canonicalization** the primary IR lets every exact and heuristic engine share one zero-copy view of structure.
4. **Under-exploited parallel heterogeneous cooperation.** Modern hardware pairs wide high-bandwidth GPUs (ideal for matrix-free duals, batched granular move sweeps, and parallel population evolution) with fast low-latency CPUs (ideal for branchy CDCL/LCG proof trees, exact simplex crossover, and ejection chains). Co-designing the solver around an asynchronous **CPU+GPU Blackboard** unlocks compounding speedups that neither pure CPU nor pure GPU can achieve alone.

---

## 1 · Target Architecture: The Ten Pillars of Kortral-Next

```text
┌──────────────────────────────────────────────────────────────────────────────┐
│ M9 · Universal Frontends & Zero-Copy Bindings                                │
│   Full .hxm (100% parity) │ .mps/.lp │ FlatZinc │ .nl/OSiL │ Python/Rust/C   │
└───────────────────────────────────────┬──────────────────────────────────────┘
                                        ▼
┌──────────────────────────────────────────────────────────────────────────────┐
│ M1 · Lifted Symbolic IR + E-Graph Presolve + Automatic Block Decomposition   │
│   Tensors, Lists, Sets, Partitions, Optional/Alt Intervals, Cumul, BlackBox  │
│   E-graph canonicalization │ Symmetry (dejavu) │ DW / Benders / Factor split │
└───────────────────────────────────────┬──────────────────────────────────────┘
                                        ▼
┌──────────────────────────────────────────────────────────────────────────────┐
│ M7 · Lock-Free Asynchronous CPU + GPU Blackboard ("Zero-Lock Swarm")         │
│   Diverse Primal Pool │ Certified Global Duals │ Reduced-Cost Fixings        │
│   Shared LBD≤3 Nogoods │ Valid Cuts │ Dynamic Lagrangian Multipliers (λ)     │
└────┬───────────────┬───────────────┬───────────────┬───────────────┬─────────┘
     ▼               ▼               ▼               ▼               ▼
┌─────────┐   ┌─────────────┐   ┌──────────┐   ┌───────────┐   ┌───────────────┐
│ M2      │   │ M3          │   │ M4       │   │ M5        │   │ M6            │
│ Monoid  │   │ GPU Matrix- │   │ Unified  │   │ Universal │   │ AD + IPM NLP  │
│ CBLS &  │   │ Free rPDHG  │   │ LCG /    │   │ Rich      │   │ + Global      │
│ JIT     │   │ LP/QP/SDP + │   │ CP-SAT + │   │ Routing   │   │ Spatial B&B   │
│ Kernels │   │ Exact MIP   │   │ PB-SAT   │   │ (HGS+BCP) │   │ + BBO / ML    │
└────┬────┘   └──────┬──────┘   └────┬─────┘   └─────┬─────┘   └───────┬───────┘
     └───────────────┴───────────────┴───────────────┴─────────────────┘
                                     ▼
┌──────────────────────────────────────────────────────────────────────────────┐
│ M8 · High-Leverage Adaptive & Neural Meta-Controller (Strictly Optional)     │
│   Contextual-Bandit Portfolio │ Neural LNS Destroy │ Cut/Branch Distillation │
├──────────────────────────────────────────────────────────────────────────────┤
│ M10 · Independent Verification & Proof Certificates (Always On)              │
│   Exact Primal Oracle │ Neumaier-Shcherbina Safe Duals │ VeriPB / VIPR / DRAT│
└──────────────────────────────────────────────────────────────────────────────┘
```

---

## M1 · Lifted Symbolic IR, E-Graph Canonicalization, and Composable Decomposition

**Goal:** Eliminate the Cliff of Specialization forever. Never expand regular structure eagerly into $O(N^2)$ scalar nodes, and never discard the whole model because of one extra constraint.

### 1.1 Lifted Typed IR (`kortral-ir`)
Replace the flat scalar-only `Model { nodes: Vec<Node> }` with a **two-level IR**:
* **Lifted Symbolic Layer:** First-class symbolic primitives retained without scalar unrolling:
  * **Scalar variables:** `Bool`, `Int(lo, hi)` (exact `i64`), `Real(lo, hi)` (`f64` + exact rational/interval metadata for certificates).
  * **Combinatorial variables:** `List(domain, min_len, max_len)`, `Set(domain, min_card, max_card)`, `Partition(k, domain)` (disjoint cover of `List` or `Set`), `Interval(start, end, dur, optional: Bool)` and `Alternative(parent, children[])`.
  * **Global & Resource functions:** `Cumulative(intervals, heights, cap)`, `NoOverlap(intervals, transition_matrix?)`, `StateFunction`, `AllDifferent`, `Circuit`, `Table(MDD/bitsets)`, `PiecewiseLinear`, `SparseAffine(CSR)`, `SparseQuadratic(CSC)`, `BlackBox(fn_id, args, grad_fn?)`.
  * **Higher-order lifted loops:** `Map`, `Reduce(monoid, list/set, body)`, `Scan(recurrence, list, init)` — preserving the *exact* algebraic structure of user `lambda`s.
* **Exact Lowering Bridges:** Any lifted block can be lowered on-demand into:
  * an **Exact MILP / LP relaxation** (for `M3`),
  * a **CP-SAT / LCG propagator set** (for `M4`),
  * a **Monoid-Delta incremental evaluator** (for `M2` / `M5`),
  * a **Differentiable tape** (for `M6`),
  * or a **Reference Scalar Oracle** (for `M10` differential verification on small instances).

### 1.2 E-Graph Algebraic & Combinatorial Presolve
Instead of writing brittle AST pattern matchers (`kernels.rs`, `packing.rs`, `shop.rs`), pass the lifted IR through an **Equality Saturation (e-graph)** rewrite engine (inspired by `egg` / `egglog`, Willsey et al., POPL 2021):
* Canonicalizes equivalent expressions automatically (e.g., linearizing `x ? a : 0` into `a * x`, detecting `abs`/`max`/`min` epigraphs, recognizing quadratic forms, fusing nested sums/products, extracting implied indicator constraints and clique covers, and identifying commutative-associative monoids inside `Scan`/`Reduce` lambdas).
* **Industrial Presolve Suite** (Achterberg et al. 2020):
  * Bound strengthening / FBBT, probing & implication graph construction, clique table extraction, doubleton/singleton equation elimination, dominated-column removal, coefficient tightening, and **automorphism symmetry detection** (using sparse graph automorphism algorithms like `dejavu` / `bliss`) emitting orbital fixings and orbitope/symresack inequalities.

### 1.3 Composable Sub-Structure Decomposition (Zero-Cliff Design)
Given an arbitrary mixed model, compute its **variable–constraint hypergraph** and partition it (via hypergraph partitioning / KaHyPar-style min-cut + structural typing) into **coupled sub-blocks**:
* **Automatic Dantzig-Wolfe / Branch-Price-and-Cut (GCG / Coluna / Darlay 2024):** Whenever a model contains `Partition` of `List`/`Set` variables or weakly coupled block-angular constraints, automatically form a **Restricted Master Problem (RMP)** in `M3` whose columns are feasible routes/shifts/bins/patterns, and delegate pricing to exact resource-constrained shortest-path (`M5`) or CP-SAT (`M4`) subproblem solvers.
* **Automatic Benders / Logic-Based Benders Decomposition (LBBD — Hooker 2019):** Split master location/assignment/investment decisions (`M3`) from scheduling (`M4`) or continuous recourse (`M3`/`M6`) subproblems, lifting subproblem infeasibility explanations directly into master no-good and optimality cuts.
* **Lagrangian Dual Coupling:** When blocks are coupled by soft or hard linking constraints ($Ax + By \le b$), pass dynamic Lagrangian multipliers $\lambda$ through the Blackboard (`M7`) so every heuristic block optimizes its reduced cost $c^T x + \lambda^T A x$ in concert with the global relaxation.

**Falsifiable Gate M1:** Compile a 1,000 × 1,000 JSSP, a 10,000-customer VRPTW, and a 5M-nonzero MILP in $< 200\text{ ms}$ with $O(\text{nonzeros})$ memory; run Hexaly’s `flexible_jobshop.hxm` (`Mk01.fjs`) and a composite *Location + VRPTW + Flexible Scheduling* model without falling out of structured search.

---

## M2 · $O(1)$ Monoid-Calculus CBLS & JIT-Compiled Native Move Kernels

**Goal:** Make Kortral’s *generic* local search 20×–100× faster and strictly stronger than v0.2—eliminating `BinaryHeap`, $O(n)$ sum rescans, and local-minimum traps on *any* model.

### 2.1 Incremental Invariant Calculus (Zero-Drift, Zero-Heap)
Grounded in Constraint-Based Local Search theory (Van Hentenryck & Michel; Björdal et al.; **Knutar Lewander, Flener & Pearson, JAIR 2025**):
* **Static Topological Leveling + Hierarchical Bitsets:** Replace `BinaryHeap<Reverse<Id>>` with fixed-size topological-layer dirty bitsets (`[u64; W]`). Dirty propagation uses `trailing_zeros()` bit scans with zero heap overhead and predictable branch behavior.
* **Adaptive Forward vs. Demand-Driven Switching:** Use forward delta propagation for static-fanout invariants and demand-driven / lazy invalidation for high-fanout dynamic table/array lookups (`At`, `Element`), directly following JAIR 2025’s cost-regime separation.
* **$O(1)$ Algebraic & Monoid Updates:**
  * **Abelian Groups (`sum`, `Dot`, `xor`):** Exact $O(1)$ delta updates (`old + (v_new - v_old)`), using exact `i128` fixed-point accumulators for integer terms (zero roundoff drift!) and compensated Kahan/Neumaier deltas for floats.
  * **Idempotent Aggregates (`min`, `max`, `count`):** Maintain cache-local tournament trees / count histograms for $O(\log d)$ or amortized $O(1)$ updates.
  * **Exact Violation Gradients:** Every constraint exposes not just a scalar violation, but **differentiable violation-change queries** per variable (enabling Feastibility Jump / Local-MIP variable selection).

### 2.2 Automatic Sequence-Monoid Synthesis (The Secret Weapon for Lists)
Inspired by **Vidal (2014, 2022) Concatenation Machinery**:
* Whenever a user writes a recursive accumulation over a `List` (e.g., arrival times, cumulative loads, battery state-of-charge, time-window lateness, sequence-dependent setup times, flow-shop makespans), the compiler (`M1`) attempts to lift the recurrence step into an **associative monoid** $(S, \oplus, e)$ via affine/tropical/piecewise-linear function composition:
  * *Max-plus / Tropical monoid:* Time windows, arrival times, linear time-warp penalties, flow-shop completion times.
  * *Additive / Min-Max Prefix monoid:* Capacities, pickup-and-delivery peak load profiles, EV battery min/max excursion envelopes.
* For sequences of length $L \le 64$, maintain flat subsequence summary tables ($O(L^2)$ bytes, fits in L1/L2 cache); for massive sequences ($L > 64$), maintain a **cache-blocked B-tree / skip-monoid rope** ($O(\log L)$ split/concat).
* **Consequence:** *Any* k-opt, 2-opt\*, relocate, Or-opt, swap, or cross-exchange move across arbitrary user-defined list constraints evaluates in **$O(1)$** (or $O(\log L)$) monoid concatenations—**even when the user invents brand-new constraints that no developer ever saw before!**

### 2.3 Universal Escape Metaheuristics (Replacing Naive `descend`)
Replace v0.2’s pure hill climber with a principled, parameter-adaptive general search stack:
* **Feasibility Jump (Luteberget & Sartor 2023) & Local-MIP (Lin et al., AIJ 2025):**
  * Maintain dynamic constraint weights (updated on local minima via PAWS/smoothed weighting so infeasible tight constraints get amplified automatically).
  * For every variable appearing in violated constraints, compute the exact optimal single-variable jump value by scanning its piecewise-linear violation breakpoints in $O(\deg \log \deg)$—jumping straight across huge integer/real domains instead of stepping by $\pm 1$!
  * Add **2-variable lift/pivot moves** along linear equalities ($a_i \Delta x_i + a_j \Delta x_j = 0$) and **compound ejection chains** (Glover) to traverse tightly coupled equality manifolds (e.g., network flow, shift rostering, multi-knapsack).
* **Adaptive Large Neighborhood Search (ALNS) + Guided Local Search + Parallel Tempering / Simulated Annealing** with automatic scale calibration derived from observed initial delta distributions.
* **Cranelift / Native JIT Compilation (Optional Tier):** For runs exceeding 50 ms on complex non-standard models, JIT-compile the hot delta-evaluation graph and monoid operators directly into native AVX-512 / Apple Silicon NEON machine code, eliminating interpreter dispatch completely.

**Falsifiable Gate M2:** On 50 unseen composite models where *no* v0.2 specialist kernel matches, M2 must achieve $\ge 20\times$ higher move-evaluation throughput than v0.2 generic search and close $\ge 90\%$ of the primal quality gap vs. Hexaly within equal wall time.

---

## M3 · GPU-First First-Order LP/QP/SDP Engine + Exact Industrial MIP Core

**Goal:** Deliver the biggest raw **10×–100× wall-clock advantage over CPU-bound solvers** on large-scale LP, QP, supply-chain network design, and MIP dual relaxations, while supporting exact MIP proofs on MIPLIB.

### 3.1 Matrix-Free GPU First-Order LP/QP Solver (`kortral-pdlp`)
Building on **PDLP / cuPDLP / cuPDLPx (Applegate et al. 2021–2024; Lu & Yang 2023–2025)**, **HPR-LP (Chen et al. 2024–2025)**, and **NVIDIA cuOpt (2025)**:
* Formulate the LP/QP relaxation in saddle-point form:
  $$\min_{x \in X} \max_{y \in Y} \; \tfrac{1}{2} x^T Q x + c^T x - y^T (Ax - b)$$
* Implement **Halpern / Reflected Restarted Primal-Dual Hybrid Gradient (rPDHG)** in Rust with dual GPU backends (**CUDA** via PTX/cuSPARSE-style custom SpMV kernels + **Metal** for Apple Silicon + **wgpu/Vulkan** fallback + **AVX-512/NEON CPU** backend):
  * **Preconditioning:** Alternating Ruiz + Pock-Chambolle diagonal equilibration (runs in $<5$ SpMV sweeps on GPU).
  * **Step-size & Restarts:** Adaptive primal-dual weight balancing + normalized duality-gap restart triggers + Halpern anchoring for accelerated linear convergence near optima.
  * **Infeasibility Detection:** Built-in Farkas / primal-dual ray certificate extraction directly from iterate differences.
  * **Hardware Advantage:** SpMV ($Ax, A^T y$) saturates 1–3 TB/s GPU memory bandwidth with zero factorization fill-in—solving 10M–100M nonzero LPs in seconds where CPU Simplex/Barrier runs out of RAM or takes hours.
* **Certified Dual Bounds at Every Iteration:** Even before reaching $10^{-8}$ tolerance, project the dual iterate $y$ to strict dual feasibility using **Neumaier–Shcherbina safe bounding** (bound-variable reduced-cost correction in directed rounding) to publish a **100% mathematically sound global lower bound** to the Blackboard (`M7`) within milliseconds!

### 3.2 Hybrid Exact LP & Industrial Branch-and-Cut MIP (`kortral-mip`)
Because First-Order LP is weak at warm-starting deep branch-and-bound trees with tiny cut additions (where Dual Simplex shines), combine **three LP engines seamlessly**:
1. **GPU rPDHG (`kortral-pdlp`):** Root relaxation for large LPs ($>10^5$ nonzeros), massive network/supply-chain problems, and parallel batched subproblem relaxations.
2. **CPU Dual/Primal Simplex (`kortral-simplex`, HiGHS-inspired):** Crisp Markowitz / Forrest-Tomlin / PFI LU updates, Devex/Steepest-Edge pricing, bound flipping ratio test (BFRT), hyper-sparse FTRAN/BTRAN — used for small/medium LPs, exact crossover from rPDHG when a basic vertex is needed, and fast re-optimization inside Branch-and-Cut nodes.
3. **Sparse Cholesky Barrier IPM (`kortral-ipm`):** For ill-conditioned LPs and convex QPs/SOCPs where first-order convergence slows down.

On top of the LP triad, build a modern **Parallel Branch-and-Cut** engine:
* **Cutting Plane Separation Engine:** GMI, MIR, Knapsack Cover (lifted), Flow Cover, Implied Bound, Clique / Odd-Hole, Zero-Half, RLT, and Benders cuts, managed by an efficacy + orthogonality + density scoring filter.
* **Branching & Node Selection:** Reliability Pseudocost Branching (RPB) with hybrid strong-branching initialization, conflict-driven variable scoring, and Plunging + Best-Estimate node selection.
* **MIP Primal Heuristics:** Feasibility Jump (`M2`), RINS, DINS, Crossover, Local Branching, Feasibility Pump 2.0, Shifting/Rounding, and **Sub-MIP LNS** fed by the Blackboard’s elite pool.

### 3.3 Low-Rank GPU SDP / Conic Relaxations (`kortral-conic`)
For QAP, Max-Cut, graph partitioning, and nonconvex quadratic models (where LP relaxations are notoriously weak):
* Implement **Burer–Monteiro / Spectral Bundle / LoRADS** low-rank SDP relaxations on GPU, delivering tight semidefinite lower bounds at $n = 1{,}000\text{–}50{,}000$ without $O(n^3)$ interior-point blowup.

**Falsifiable Gate M3:**
* Beat CPU Simplex/Barrier (and Hexaly’s LP/MIP path) by **10×–100×** wall time on large-scale Mittelmann LP / supply-chain instances ($>10^6$ nonzeros) using GPU rPDHG with certified dual bounds.
* Solve $\ge 190/240$ MIPLIB 2017 benchmark instances within standard 2-hour limits (entering the HiGHS/commercial tier) with zero invalid dual bounds.

---

## M4 · Unified Lazy Clause Generation (LCG) / CP-SAT Engine

**Goal:** Generalize Kortral v0.2’s proven job-shop conflict learner (`src/search/shop/learn.rs`) into a **universal exact scheduling & constraint programming engine** that competes head-to-head with OptalCP and OR-Tools CP-SAT—and eliminates Kortral’s Flexible Job-Shop and RCPSP blind spots.

### 4.1 Core CDCL + Lazy Integer Explanations (`kortral-lcg`)
Drawing from **Chuffed**, **OR-Tools CP-SAT**, **Pumpkin (Rust LCG)**, **Tempo**, and **OptalCP**:
* **Unified Literal Representation:** Boolean literals and lazy integer-bound literals `[x >= v]`, `[x <= v]` created on demand (exactly extending the `cuts` structure already proven in `src/search/shop/learn.rs`).
* **1-UIP Conflict Analysis & Clause Management:** Minimal lazy explanation generation from every propagator, recursive clause minimization, LBD-based tiering, clause vivification, chronological backtracking, target-phase saving, and adaptive Glucose/Luby restarts.
* **Pseudo-Boolean / Cutting-Plane Conflict Learning (RoundingSat style):** Allow linear integer propagators to resolve conflicts via division/saturation cutting-plane steps (exponentially stronger than pure resolution on pigeonhole, cardinality, and knapsack-like constraints!).

### 4.2 Full Industrial Scheduling & Global Propagator Suite
Every global propagator supports **optional intervals** (`present: BoolLit`) and **lazy explanations**:
* **Disjunctive Resource (`NoOverlap` with optional tasks & sequence-dependent transition times):**
  * $O(n \log n)$ Vilím $\Theta$-$\Lambda$ tree **Overload Checking**, **Edge-Finding**, **Not-First / Not-Last**, **Detectable Precedences**, and **Precedence Energy Reasoning**.
  * Exact **Carlier 1-machine** & **Multi-Job Delay Projection** relaxations (generalizing `src/search/shop/relax.rs` to release dates, due dates, optional tasks, and setup times!).
  * **Alternative-Resource Propagation** (`Alternative(task, [opt_m1, opt_m2, ...])`): Immediately unlocks **Flexible Job-Shop Scheduling (FJSP)** with zero fallback cliff.
* **Cumulative Resource (`Cumulative` / `Reservoir`):**
  * Time-Tabling, Time-Table Edge-Finding (TTEF), Energetic Reasoning, and Disjunctive Decomposition — directly unlocking **RCPSP**, multi-mode project scheduling, energy/battery scheduling, and workforce capacity.
* **Combinatorial Globals:** `AllDifferent` (Regin / Tarjan SCC with Hall-set explanations), `Circuit` / `SubCircuit` (with MST/1-tree lower bounds), `Table` (Compact-Table bitwise `u64` word propagation — Demeulenaere et al. 2016), `Element`, `Automaton` / `Regular` (shift rostering & car sequencing).

### 4.3 Million-Operation Scheduling Scaling (Extending `dense/wave.rs`)
Extend Kortral v0.2’s breakthrough dependency-aware topological wave engine (`src/search/shop/dense/wave.rs`) from fixed-machine JSSP to **general flexible & cumulative industrial shops**:
* Support **machine reassignment + wave exchange** (moving an operation to an alternate machine *during* the topological pass while updating ready counts and earliest/latest labels in $O(1)$ amortized work).
* Support **sequence-dependent setup matrices** and **calendar/unavailable intervals** natively inside the 32–48 byte cache-packed vertex struct.
* Support **GPU-batched parallel critical-path & LNS window repair** across thousands of independent time-window subgraphs simultaneously.

**Falsifiable Gate M4:**
* Pass and solve Hexaly’s `flexible_jobshop.hxm` (Brandimarte `Mk01–Mk10`, Hurink, Fattahi) and PSPLIB RCPSP (`j30–j120`) with mean gaps matching or beating Hexaly 15/16 and OptalCP.
* Retain and improve Kortral’s million-operation JSSP advantage while scaling **Flexible JSSP** to 1,000,000 operations in $< 30\text{ s}$.

---

## M5 · Universal Composable Vehicle Routing Engine (HGS + Monoids + GPU + Exact BCP)

**Goal:** Match and surpass Hexaly, HGS-CVRP, and PyVRP across **all** rich industrial routing variants—while providing **provable lower bounds** that pure heuristics cannot.

### 5.1 Rich Routing Descriptor (No Symmetric-CVRP Cliff)
Automatically extract routing structure from any `Partition(List)` block in `M1` (even when coupled to inventory, scheduling, or facility-opening variables!):
* **Full Real-World Variant Coverage:** Asymmetric & time-dependent travel matrices, multi-depot, heterogeneous fleets (vehicle-dependent fixed costs, capacities, speeds, site compatibilities), multi-dimensional capacities (weight + volume + pallets), hard & soft multiple time windows, pickup-and-delivery with LIFO/pairing, optional stops with prizes/penalties, multi-trip routes, driver shift/break rules, and electric-vehicle recharging stations.

### 5.2 Primal Routing Engine: Generalized HGS + Granular Monoid Search + GPU Batches
Building on **Vidal (2022) HGS-CVRP**, **PyVRP (Wouda et al. 2024)**, and **NVIDIA cuOpt**:
* **Compiled Monoid Evaluation (`M2`):** Every move (`Relocate`, `Swap`, `2-opt`, `2-opt*`, `Or-opt (1..3)`, `Cross-Exchange`, `SWAP*` with cached best-insertion pairs, `Relocate-Pair` for PDP) checks **cost + capacity + time-warp + battery + pairing** in $O(1)$ via subsequence concatenation!
* **Granular Spatio-Temporal Pruning:** Restrict candidate neighborhoods to $\Gamma \approx 20\text{–}40$ nearest neighbors in **spatio-temporal proximity** (combining travel cost + time-window overlap compatibility), cutting sweep complexity from $O(n^2)$ to $O(n \Gamma)$ — critical for $1{,}000\text{–}100{,}000$ stops.
* **Biased Fitness Population & Adaptive Time-Warp/Load Penalties:** Allow temporary controlled infeasibility (linear capacity excess + linear time-warp penalties, Nagata et al. 2010), auto-tuned online to keep 20–30% feasible population diversity, paired with **SREX / OX / Optimal-Split** crossovers and **Ruins-and-Recreate (Slack Induction by String Removals — Christiaens & Vanden Berghe 2020)** which dominates very large and time-windowed VRPs!
* **GPU-Parallel Population & Large-Scale Sweep Engine:** For $n > 1{,}000$ stops, run batched string-removal LNS and granular neighborhood evaluations across GPU warps, syncing elite routes to the CPU Blackboard every 50–100 ms.

### 5.3 Exact Dual Routing Engine: Asynchronous Branch-Cut-and-Price (`kortral-bcp`)
Inspired by **VRPSolver (Pessoa et al. 2020)** and **Pecin et al.**:
* Runs asynchronously alongside HGS on a dedicated CPU core/threadpool (sharing the same `M3` LP/PDHG master):
  * **Pricing Subproblem:** Bidirectional labeling with **ng-route** / **DSSR** relaxations, bucket graphs, completion bounds, and heuristic-first pricing (seeded directly from HGS’s route pool!).
  * **Strong Cuts:** Rounded Capacity Cuts (RCC), Strengthened Comb Inequalities, and limited-memory **Rank-1 Chvátal-Gomory (Subset-Row) Cuts**.
  * **Synergy:** HGS supplies near-optimal upper bounds immediately (allowing aggressive reduced-cost arc fixing in BCP!), while BCP supplies **mathematically proven dual bounds** and optimal route columns back into HGS’s population!

**Falsifiable Gate M5:**
* Achieve $< 0.10\%$ mean gap in 10 s on CVRPLIB X instances (matching HGS) and beat published Hexaly 15/16 time-to-target by $\ge 10\times$ on **Gehring-Homberger VRPTW (200–1,000 stops)**, **Li-Lim PDPTW**, and **XXL CVRP (3,000–30,000 stops)** — while outputting certified optimality gaps.

---

## M6 · Continuous, Nonlinear, Nonconvex Global & Black-Box Optimization

**Goal:** Give Kortral complete mastery over NLP, MINLP, and simulation/ML optimization (closing one of Hexaly’s largest capability leads).

### 6.1 Native Automatic Differentiation & Sparse Hessians (`kortral-ad`)
* Because `M1` owns the symbolic graph, generate exact **reverse-mode gradients** ($\nabla f, J_g$) and **graph-colored sparse exact Hessians** ($\nabla^2_{xx} \mathcal{L}$) with zero external dependencies, compiled into flat tape buffers (or GPU kernels for massive separable/structured NLPs).

### 6.2 Three-Tier Continuous / Global Engine
1. **Local Smooth NLP (`kortral-nlp`):**
   * **Filter Line-Search Primal-Dual Interior-Point Method** (Ipopt / MadNLP architecture) with inertia-free regularization and GPU-batched/condensed KKT solves for large-scale optimal control, blending, and energy-grid problems.
   * **L-BFGS-B & Trust-Region SQP** for fast polishing of continuous coordinates *inside* discrete local search moves (e.g., optimizing continuous cluster centers or facility coordinates instantaneously after a discrete assignment swap!).
2. **Global Nonconvex MINLP (`kortral-minlp`):**
   * **Factorable Convex Underestimators:** Automatic McCormick envelopes (bilinear/trilinear), $\alpha$BB / piecewise-linear secants for univariate nonconvex terms ($\sin, \cos, \exp, \log, x^p$), perspective reformulations for semi-continuous variables.
   * **Spatial Branch-and-Bound + OBBT + FBBT + Outer Approximation (OA/ECP):** Feeds tight linear outer-approximations straight into `M3` (MIP/PDHG), delivering **certified global optimality** on nonconvex MINLPs (e.g., pooling, refinery blending, circle packing, nonlinear network design).
3. **Black-Box, Simulation & Embedded ML (`kortral-bbo`):**
   * Support arbitrary user callbacks (Rust/C/Python) with optional user-supplied or finite-difference gradients.
   * **Derivative-Free & Surrogate Suite:** **TuRBO** (Trust-Region Bayesian Optimization with sparse/local Gaussian Processes), **CMA-ES** (for multimodal continuous black boxes), and **BOBYQA / NEWUOA** (quadratic trust-region models for smooth expensive simulations).
   * **White-Box ML Embedding:** Direct exact encoding of ONNX / PyTorch ReLU networks (tight big-M / OMLT bound-tightened formulations) and GBDT/XGBoost trees into `M3`/`M4` so users can optimize *through* trained ML predictors with global guarantees.

**Falsifiable Gate M6:** Solve MINLPLib benchmark suite with verified global gaps; match/beat Hexaly on smooth NLP/MINLP and continuous-discrete hybrid models (e.g., k-means, smallest circle, pooling/blending, battery storage scheduling) with certified dual bounds.

---

## M7 · Lock-Free Asynchronous CPU + GPU Blackboard ("Zero-Lock Swarm")

**Goal:** Turn Kortral’s independent engines (`M2`–`M6`) into a **super-linearly synergistic single solver** where every discovery made by one paradigm accelerates all others without contention.

### Blackboard Dataflow Invariants
All worker threads (CPU) and device streams (GPU) communicate solely via **wait-free atomics and epoch-reclaimed immutable snapshots** (never holding a lock inside a move, propagation, or SpMV loop):

| Shared Artifact | Producer(s) | Consumer(s) | Mathematical Impact |
|---|---|---|---|
| **Diverse Elite Primal Archive** | `M2`, `M4`, `M5`, `M6`, MIP heuristics | `M2` (Path Relinking), `M3` (RINS / Cutoff), `M4` (LNS / Phase target), `M5` (Crossover) | Cuts time-to-first-good-incumbent and tightens upper bound $U$ instantly across all workers |
| **Global Certified Dual Bound $L$** | `M3` (rPDHG/Simplex/MIP), `M4` (LCG/Relax), `M5` (BCP), `M6` (Spatial B&B) | All workers (early termination when $U \le L + \epsilon$) | Closes optimality proofs as soon as *any* primal engine meets *any* dual engine |
| **Reduced-Cost & Root Variable Fixings** | `M3` (LP/PDHG duals + $U$), `M4` (root propagation), `M6` (OBBT) | All workers (shrinks active search space dynamically!) | Can eliminate 50%–99% of variables mid-solve (just as Kortral already proved on 100k knapsacks!) |
| **Dual Multipliers / Shadow Prices ($\lambda$)** | `M3` (rPDHG / RMP / Lagrangian) | `M2` (constraint weights), `M5` (reduced-cost edge weights / pricing), `M4` (branching priorities) | Guides local search and routing workers away from globally congested resources |
| **Short Learned Clauses ($\text{LBD} \le 3$) & Cuts** | `M4` (LCG), `M3` (Cut separators) | `M3`, `M4` | Prevents redundant exploration across parallel exact trees |

### Hardware Mapping Policy
* **GPU Streams (when available — CUDA / Metal / Vulkan):**
  1. Continuous/LP/QP rPDHG & Low-Rank SDP (`M3`).
  2. Batched Parallel Feasibility Jump, GPU-HGS / String-Removal LNS, Parallel Tempering, and Wave Sweeps (`M2`, `M4`, `M5`) at scale ($N > 10^4$).
* **CPU Performance Cores:**
  1. Exact LCG / CP-SAT conflict search & propagators (`M4`).
  2. Dual Simplex crossover, Branch-and-Cut, and BCP pricing (`M3`, `M5`).
  3. Fine-grained Monoid CBLS, Ejection Chains, and NLP IPM polishing (`M2`, `M6`).
  4. Independent asynchronous Verifier (`M10`).
* **Deterministic Mode Invariant:** Provide an explicit `--deterministic` mode using fixed work-quantum barriers (deterministic reduction order, fixed RNG streams per worker, zero wall-clock-dependent exchange timing) for 100% bit-reproducible enterprise audits and scientific debugging—just as Kortral v0.2 maintains today.

---

## M8 · High-Leverage Adaptive & Neural Meta-Control (Zero-Hype ML Integration)

**Goal:** Capture the real 3×–20× gains proven in modern ML-for-CO literature **without** putting slow neural inference inside microsecond inner loops.

### Strict First-Principles Rule for ML in Kortral-Next
> **Never put a neural network where a 10-nanosecond Rust/SIMD rule works.** Restrict ML strictly to **high-leverage, low-frequency control decisions** (invoked every $10^3\text{–}10^5$ search steps, spending $<2\%$ of total wall time), keep the deterministic zero-ML engine world-class on its own, and require every learned component to win **blind out-of-distribution ablations at equal wall-clock time**.

### Four Proven High-Leverage Targets
1. **Online Contextual-Bandit Portfolio Allocation (Zero Offline Training Required):**
   * Treat worker-slot allocation across sub-solvers (`rPDHG`, `Simplex/MIP`, `LCG`, `Feasibility Jump`, `HGS`, `LNS`, `IPM`) as a **non-stationary multi-armed bandit** (discounted Thompson Sampling / EXP3) optimizing real-time reward = weighted primal slope $+\, \alpha \cdot$ dual-bound progress per CPU/GPU second.
   * Automatically shifts compute *during* a solve (e.g., heavy GPU rPDHG + Feasibility Jump in seconds 0–2, shifting to LNS + Exact LCG/BCP in seconds 2–60 once the incumbent stabilizes).
2. **Neural LNS Destroy-Neighborhood Selection (Sonnerat et al. DeepMind 2021; Huang et al. 2023–2025):**
   * Once every 100–500 ms, run a lightweight bipartite Variable-Constraint GNN (or quantized MLP on graph + reduced-cost + incumbent features, $<1\text{ ms}$ inference) to pick the optimal 5–15% subset of coupled variables to unfix and hand to exact `M3`/`M4` repair.
   * Because the exact repair step takes 100–500 ms, a 1 ms neural proposal adds $<1\%$ overhead while consistently cutting time-to-target by **5×–15×** on large MILPs and schedules.
3. **Distilled Cut-Selection & Root Branching Scoring:**
   * Compact distilled GBDT / tiny linear-interaction models trained offline on diverse MIP/CP features to rank candidate cutting planes (maximizing dual bound gain per LP basis slowdown) and initialize pseudocosts at the root.
4. **Cross-Run Warm-Start & Parameter Memory (Operational Recurring Solves):**
   * Real companies solve *nearly identical* problems every day (same factory/depot network, updated daily orders). Provide an opt-in local **Solve Memory** that caches basis warm-starts, dual prices $\lambda$, optimal operator weights, and learned structural decompositions keyed by graph isomorphism/signature—yielding instant **10×–50× speedups** in daily production without changing the math.

---

## M9 · Full Language Parity, Industry Formats, and Ecosystem

**Goal:** Eliminate every adoption barrier so Kortral-Next can be dropped directly into real production stacks alongside or in place of Hexaly, Gurobi, and OR-Tools.

* **100% Hexaly Modeler (`.hxm`) Language Parity:**
  * Complete dynamic value model: true associative maps (arbitrary keys, reference semantics, `nil` missing-key behavior fixing `flexible_jobshop.hxm`), classes/objects, module imports, full stdlib string/math/collection methods, closures/lambdas, custom `main()`, callbacks, multi-phase limits, warm-start APIs for arbitrary lists/sets/intervals, and `external` black-box functions.
  * Differential conformance fuzzing suite against documented `.hxm` semantics on 100+ public templates (all Hexaly code templates).
* **Universal Optimization Frontends:**
  * **MILP/LP/QP:** Native parallel zero-copy `.mps` and `.lp` parsers (immediately unlocking MIPLIB & Mittelmann LP).
  * **Constraint Programming:** Native **FlatZinc (`.fzn`)** frontend (unlocking the annual MiniZinc Challenge).
  * **Nonlinear:** `.nl` (AMPL) and OSiL readers (unlocking MINLPLib / QPLIB).
* **First-Class Bindings (Thin Wrappers over One Safe Rust Core + Stable C-ABI):**
  * **Python (`kortral-py` via `pyo3`):** Idiomatic Pythonic modeling API + **zero-copy NumPy / Arrow / Polars array ingestion** (eliminating Python loop bottlenecks that dominate modeling time on million-variable models!).
  * **Rust (`kortral` crate):** Strongly typed builder API + compile-time expression macros.
  * **Julia (`MathOptInterface.jl` / JuMP)**, **C++**, **C#**, **Java**, and **WebAssembly** (browser-native interactive optimization).
  * **Cloud / Distributed Mode (Optional):** gRPC/Arrow-Flight worker protocol for multi-node parallel branch-and-bound and distributed portfolio search.

---

## M10 · Ironclad Soundness, Proof Certificates, and Anti-Overfitting Benchmark Protocol

Kortral v0.2’s greatest cultural strength is its uncompromising intellectual honesty. Every architectural leap above must obey four non-negotiable verification invariants:

1. **Never Trust a Heuristic or GPU Directly.** Every primal incumbent produced by GPU sweeps, JIT monoids, HGS, or Neural LNS is independently re-evaluated on the exact reference model (`M1` exact semantics) before publication or cutoff propagation.
2. **Safe Dual Bounds Everywhere.** Every floating-point LP/rPDHG/IPM dual bound passes through **Neumaier–Shcherbina directed-rounding safe dual verification** before updating the Blackboard’s global lower bound $L$. An unverified floating-point bound can guide heuristics, *never* certify `Status::Optimal`.
3. **Externally Checkable Proof Certificates.** Emit opt-in machine-checkable proof traces:
   * **VeriPB** (pseudo-Boolean / CP / scheduling / symmetry / cutting-plane unified proof format — Gocht, Nordström et al.) for exact CP-SAT and combinatorial proofs.
   * **VIPR** (Cheung, Gleixner, Steffy 2017) for exact MILP branch-and-cut proofs.
4. **Strict Blind Holdout Benchmarking (Zero Test-Set Contamination):**
   * Partition every benchmark family into **Dev/Tuning** and **Frozen Blind Holdout** sets prior to engineering.
   * Run matched **head-to-head** evaluations on identical hardware, identical CPU/GPU envelopes, identical tolerances, and $\ge 10$ seeds against **Hexaly (latest stable), Gurobi/HiGHS, OR-Tools CP-SAT, OptalCP, and PyVRP/HGS** across **8 canonical suites**:
     1. **MIPLIB 2017 / 2024** (General MILP)
     2. **Mittelmann LP / Network / Large-Scale Supply Chain** (LP/QP)
     3. **CVRPLIB (X, XXL) + Gehring-Homberger VRPTW + Li-Lim PDPTW** (Rich Routing)
     4. **JSSP (332 + 1M) + FJSP (Brandimarte/Hurink) + PSPLIB RCPSP** (Scheduling)
     5. **MiniZinc Challenge** (General CP)
     6. **MINLPLib & QPLIB** (Nonlinear / Global MINLP)
     7. **QAPLIB, BPPLIB, Pisinger Hard Knapsacks** (Pure Combinatorial)
     8. **Kortral-Composite Industrial Suite (New Open Benchmark):** 50 synthetic-industrial multi-paradigm models combining *Facility Location + Heterogeneous VRPTW + Flexible Machine Scheduling + Nonlinear Energy/Fuel Curves* in a single model—specifically designed to expose any solver’s specialization cliff.

---

## 2 · Phased Execution Roadmap & Falsifiable Milestones

| Phase | Target Horizon | Core Deliverables | Hard Exit Criteria (Go / No-Go Gates) |
|---|---|---|---|
| **Phase 0: Kill the Cliff** | Months 1–4 | Lifted IR (`M1`), E-graph presolve, Static Bitset + $O(1)$ Monoid CBLS (`M2`), 100% `.hxm` parity, `.mps`/`.fzn` parsers, Python `pyo3` zero-copy API (`M9`) | Runs 100+ Hexaly templates including `flexible_jobshop.hxm` unchanged; $\ge 20\times$ faster generic move evaluation vs v0.2; 1M-op model compiles in $< 200\text{ ms}$ |
| **Phase 1: Combinatorial Dominance** | Months 5–10 | Unified LCG/CP-SAT with Optional/Alt/Cumulative/Circuit/Table (`M4`), Generalized Rich Routing HGS + String-Removal + Monoid TW/PDP (`M5`), Feasibility Jump + Local-MIP (`M2`), Lock-Free CPU Blackboard (`M7`) | Beats Hexaly on unseen FJSP, RCPSP, VRPTW, PDPTW, and 1M-op Flexible JSSP with zero specialization cliff; competitive with CP-SAT on MiniZinc Challenge |
| **Phase 2: GPU Math & Exact MIP/BCP** | Months 11–18 | GPU+CPU rPDHG (`M3`), Dual Simplex + Crossover, Industrial Presolve + Cuts + Branch-and-Cut (`M3`), Automatic Dantzig-Wolfe / Branch-Cut-and-Price (`M1`+`M5`), Benders Decomposition, Safe Duals + VeriPB/VIPR (`M10`) | **10×–100×** faster than CPU-bound LP/supply-chain relaxations via GPU rPDHG; $\ge 190/240$ MIPLIB solved; certified dual bounds on VRPTW/CVRP/FJSP; zero invalid certificates |
| **Phase 3: Global Nonlinear, Swarm & Adaptive Intelligence** | Months 19–26 | Sparse AD + CPU/GPU IPM NLP + Spatial B&B MINLP + TuRBO/CMA-ES BBO + White-box ML embedding (`M6`), GPU-Batched HGS/LNS/FJ (`M7`), Contextual-Bandit Portfolio + Neural LNS Destroy + Recurring Solve Memory (`M8`), JIT native move kernels (`M2`) | Outperforms Hexaly across all 8 suites (including the 50-case Composite Industrial Suite) in shifted geometric mean TTT, Anytime Primal–Dual Integral, and P90 reliability on matched hardware |

---

## 3 · Key Technical Risks & Architectural Mitigations

1. **Risk: Floating-Point Soundness Bugs in GPU rPDHG / IPM Duals.**
   * *Mitigation:* Never accept a primal or dual iterate at face value. Enforce Neumaier–Shcherbina safe dual bounding (exact directed rounding on residual norms and box bounds) before publishing $L$ to `M7`, and run continuous randomized differential fuzzing against exact rational arithmetic on small models.
2. **Risk: Monoid Synthesis Coverage Gaps on Exotic User Lambdas.**
   * *Mitigation:* Design a graceful degradation ladder—not a cliff: (1) Exact $O(1)$ compiled monoid if algebraic associativity is proven by the e-graph; (2) $O(\log L)$ prefix-suffix incremental rope if partially separable; (3) JIT-compiled SIMD delta loop with static topological bitsets. Even Tier 3 is 15×–30× faster than v0.2’s `BinaryHeap` interpreter.
3. **Risk: Portfolio Thrashing & Memory Bloat from Running Too Many Engines Simultaneously.**
   * *Mitigation:* Enforce a strict global memory budget (`--mem-limit`) owned by `M7`. Share immutable CSR matrices, graph topologies, and distance tables zero-copy across all CPU workers (`Arc` / mmap). Start small models on 1–2 lightweight workers and lazily spin up GPU rPDHG, BCP, or Spatial B&B only when model size/type and early bandit telemetry justify their setup cost.
4. **Risk: Complexity Collapse (Losing Kortral’s Clean, Inspectable Rust Craftsmanship).**
   * *Mitigation:* Organize Kortral-Next as a clean Cargo workspace of decoupled, independently testable crates (`kortral-ir`, `kortral-cbls`, `kortral-pdlp`, `kortral-mip`, `kortral-lcg`, `kortral-routing`, `kortral-nlp`, `kortral-swarm`, `kortral-hxm`, `kortral-verify`) with `#![forbid(unsafe_code)]` enforced everywhere except isolated, formally audited SIMD/GPU FFI leaf crates (`kortral-gpu-cuda`, `kortral-gpu-metal`, `kortral-jit`). Every crate maintains its own property-based differential oracle tests.

---

## 4 · Foundational Research Pillars Cited

* **Incremental Evaluation & CBLS:** Van Hentenryck & Michel (*Constraint-Based Local Search*); Knutar Lewander, Flener & Pearson (*JAIR 2025*, forward vs. demand-driven incremental propagation); Luteberget & Sartor (*Feasibility Jump*, 2023); Lin et al. (*Local-MIP*, *Artificial Intelligence* 2025).
* **Sequence Monoids & Rich Routing:** Vidal (*HGS-CVRP*, *Computers & OR* 2022; *Unified Solution Framework for Multi-Attribute VRP*, *EJOR* 2014); Christiaens & Vanden Berghe (*Slack Induction by String Removals*, *Transportation Science* 2020); Wouda et al. (*PyVRP*, *INFORMS JOC* 2024); Pessoa et al. (*VRPSolver / Generic Branch-Cut-and-Price*, *Mathematical Programming* 2020).
* **GPU First-Order LP/QP & Conic Solvers:** Applegate et al. (*Practical Large-Scale Linear Programming using Primal-Dual Hybrid Gradient / PDLP*, *NeurIPS* 2021 & *Math. Prog.* 2025); Lu & Yang (*cuPDLP / cuPDLP-C / cuPDLPx*, 2023–2025); Chen et al. (*HPR-LP*, 2024–2025); NVIDIA *cuOpt* (2025); Burer–Monteiro & *LoRADS* low-rank SDP relaxations.
* **Exact MIP, Presolve, Symmetry & Decomposition:** Achterberg et al. (*Presolve Reductions in Mixed Integer Programming*, *INFORMS JOC* 2020); Neumaier & Shcherbina (*Safe Bounds in Linear and Mixed-Integer Linear Programming*, *Math. Prog.* 2004); Darlay (*Automatic Model Decomposition in Hexaly*, 2024); Gamrath & Lübbecke (*GCG Automatic Dantzig-Wolfe*); Hooker (*Logic-Based Benders Decomposition*); Anders & Schweitzer (*dejavu* fast symmetry detection).
* **Scheduling, LCG, & Proof Logging:** Vilím (*$\Theta$-$\Lambda$ Edge-Finding Trees*); Ohrimenko, Stuckey & Codish (*Propagation via Lazy Clause Generation*); Nordström / Elffers (*RoundingSat* PB conflict analysis); Gocht et al. (*VeriPB* certified proof logging); Cheung, Gleixner & Steffy (*VIPR* MIP proof verification); Carlier (*One-Machine Scheduling*, *EJOR* 1982); Brucker & Jurisch (*Multi-Job Relaxations*).
* **Compilers, Global Nonlinear & ML-for-CO:** Willsey et al. (*egg: Fast and Extensible Equality Saturation*, *POPL* 2021); Wächter & Biegler (*Ipopt* filter line-search IPM); Shin et al. (*MadNLP* GPU condensed IPM); Eriksson et al. (*TuRBO* Trust-Region Bayesian Optimization); Sonnerat et al. (*Learning a Large Neighborhood Search Algorithm for Mixed Integer Programs*, DeepMind 2021); Paulus et al. (*Learning to Cut*, *ICML* 2022).
