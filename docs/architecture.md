# Architecture

[Documentation index](README.md) · [Tutorials](tutorials.md) · [Benchmarks](benchmarks.md)

How Kortral works inside. Each part starts in plain words. Open “For specialists” for the names of the methods.

## The engines

![Seven kinds of problem and the engine Kortral uses for each](images/engines.png)

### 1. Linear programming

For amounts and straight-line rules. Two methods race: one walks from corner to corner of the possible plans (*simplex*), the other cuts through the middle (*interior point*). For very large models there is a third that needs little memory. The result is refined with extra digits.

<details><summary>For specialists</summary>

Dense & Hypersparse Gilbert–Peierls Forrest–Tomlin Dual/Primal Simplex with BFRT & 106-bit Dekker–Knuth double-double iterative refinement, Thinned Nested-Dissection Supernodal Sparse $LDL^T$ Mehrotra + Ye–Todd–Mizuno HSD Barrier + Crossover Dual Push, Concurrent Root LP Portfolio Racing (`Simplex || Barrier`), and Halpern-Restarted rPDHG.

</details>

### 2. Whole numbers and yes-or-no choices

First the model is simplified. Then Kortral solves an easier version that allows fractions, which gives a limit nobody can beat. It adds extra rules that cut off fractional answers, splits the problem into cases, and drops every case that cannot win. Meanwhile other workers look for good plans.

<details><summary>For specialists</summary>

Incremental PaPILO-style Event-Queue Presolve (`presolve/event_queue.rs` with 2-SAT Tarjan SCC, probing Big-M, shifted/subset row domination, multi-term eq aggregation, fill-canceling sparsification, monotone binary substitution), Asynchronous Work-Stealing Multi-Core Branch-and-Cut + Live ALNS/FP2/FJ worker (`mip/async_bc.rs`) + `ConcurrentMIP`, GMI / 2-Row Tableau GMI / Balas Lift-and-Project / 3–4-Row Aggregated c-MIR / Mixing-Set / GF(2) 0-1/2 / Implied-VUB / Flow-Cover / `(l, S)` Lot-Sizing / Automatic Benders / Günlük–Linderoth Perspective cuts, Global Dynamic Cut Pool, Mid-Tree Restarts, Saucy 1-WL Symmetry & Orbitopes, Minimal **IIS** Conflict Refiner (`--iis`), **VIPR** Branch-and-Bound Proof Certificates (`--proof`), and **ProofTape** + Lean 4 **`KortralCert`** verification.

</details>

### 3. Vehicle routing

Two engines. A fast one builds routes, removes some stops and puts them back better, over and over. It handles very large maps and gives no proof. An exact one builds the best combination from promising trips and can prove it, for small to medium maps. The exact engine is available from Rust.

<details><summary>For specialists</summary>

Bandit-SISR / HGS large-scale heuristic routing (up to 30,000 stops) **and** Exact Branch-Price-and-Cut (Bidirectional Half-Way `Q/2` Bucket-Graph Pareto Labeling, Sparse Vertex-Local `lm-R1C` cuts, Dynamic `ng`-Set Augmentation, RCAF + A\* Route Enumeration → Set-Partitioning MILP, and concurrent `HGS ↔ BPC` triad).

</details>

### 4. Scheduling and logic

For start times, orders and rules such as “all different” or “one at a time”. Kortral makes a choice, follows the consequences, and when it meets a contradiction it remembers the reason and never repeats it.

<details><summary>For specialists</summary>

Lazy-domain CDCL / Lazy Clause Generation (LCG) with Hall-interval `AllDifferent`, Time-Table + Energetic `Cumulative`, `Disjunctive`, `Circuit`, `Diffn`, `Regular` (DFA), `LexLessEq`, `CountEq`, embedded 512-row `LinearLpTheory`, Galloping Core-Guided Lower-Bound Certifier, and `wave_n6` 1M-operation scheduling.

</details>

### 5. Smooth curves

For power grids and other models with formulas. It follows the slope and the bend of the curves. It finds a good answer, but when there are several valleys it cannot promise that it found the deepest one.

<details><summary>For specialists</summary>

Reverse-mode & compiled SIMD `TemplateBlock` 1st/2nd-order HVP automatic differentiation, 8-column register-tiled supernodal parallel-subtree $LDL^T$ Newton-KKT barrier solver, and Active-Set SQP crossover (solves 100k-variable AC-OPF in ~6.6 s).

</details>

### 6. Curves with hills and valleys

For problems where the method above can get stuck. Kortral puts simple shapes under the curves to get a limit, splits the space, and narrows down until the limit and the plan meet.

<details><summary>For specialists</summary>

Factorable McCormick, Meyer–Floudas trilinear `x·y·z`, odd-cube `x³`, even-quartic `x⁴/x⁶`, fractional `x/y`, trig `sin/cos`, Shor SDP spectral cuts, perspective cones, Ryoo–Sahinidis zero-cost Marginal Reduced-Cost Range Reduction, Batched GPU `SpMM` OBBT, and deterministic parallel spatial Branch-and-Cut.

</details>

### 7. Browser and graphics cards

The same engines compile to WebAssembly and run in a web page with one thread. Optional separate programs use graphics cards from NVIDIA, Apple and others for very large linear models. The main program checks their results.

<details><summary>For specialists</summary>

Compiles cleanly to a `2.24 MB` gzipped browser WebAssembly module (`bindings/wasm/`) with `performance.now()` hard deadlines and a Web Worker Studio, alongside isolated binary IPC GPU accelerators (`kortral-cuda`, `kortral-wgpu`, `kortral-metal`) running fused HPR-LP 2.0 + Batched 64-LP `SpMM`.

</details>

## How the engines work together

The engines are not seven separate programs. They share these parts:

- **One way to store a model**, whatever format it came in.
- **A noticeboard for limits and plans.** When one worker finds a better plan or a tighter limit, the others can use it. In the code it is called `BoundBus`.
- **A memory of dead ends**, so that no worker repeats another's mistake.
- **One linear engine** that the others call again and again.
- **One clock.** The engines check the time limit and return the best plan so far.

<details><summary>Diagram for specialists</summary>

```text
                ┌────────────────────────────────────────────────────┐
                │   Frontends, Bindings & Runtimes                   │
                │   .hxm · .mps (+INDICATORS) · .lp · .nl · .fzn     │
                │   Rust Crate · C-ABI · Python NumPy CSR · Pyomo    │
                │   Browser WebAssembly (wasm32 + Web Worker) · LSP  │
                └─────────────────────────┬──────────────────────────┘
                                          ▼
  ┌────────────────────────────────────────────────────────────────────────────────┐
  │                 Shared Pure-Safe-Rust Core (#![forbid(unsafe_code)])           │
  │  ┌──────────────┐ ┌────────────────┐ ┌─────────────────┐ ┌──────────────────┐  │
  │  │ BoundBus 3.0 │ │ WatchedClauseDb│ │  4-Tier Warm LP │ │  TemplateBlock   │  │
  │  │ lock-free    │ │ 1-UIP Farkas   │ │  Simplex / HSD  │ │  SIMD Jacobian & │  │
  │  │ primal/dual/ │ │ conflict DB    │ │  106-bit DD LDL │ │  2nd-order HVP   │  │
  │  │ clause hub   │ │ + ProofTape    │ │  + Crossover    │ │  (NLP & MINLP)   │  │
  │  └──────────────┘ └────────────────┘ └─────────────────┘ └──────────────────┘  │
  └───────┬────────────────────┬────────────────────┬────────────────────┬─────────┘
          ▼                    ▼                    ▼                    ▼
   ┌─────────────┐     ┌──────────────┐     ┌──────────────┐     ┌──────────────┐
   │  MILP B&C   │     │  Exact BPC & │     │  CDCL / LCG  │     │  Spatial     │
   │  Event-Q    │◄───►│  HGS / SISR  │◄───►│  CP-SAT &    │◄───►│  MINLP &     │
   │  Cuts / IIS │     │  CVRP/VRPTW  │     │  Scheduling  │     │  IPOPT / SQP │
   │  VIPR Proof │     │  Bucket-Graph│     │  FlatZinc    │     │  AC-OPF      │
   └──────┬──────┘     └──────────────┘     └──────────────┘     └──────┬───────┘
          │                                                             │
          ├────────────────► Lean 4 KortralCert (33 zero-sorry proofs) ─┤
          └────────────────► Optional GPU IPC (CUDA · WebGPU · Metal)  ◄┘
```

</details>

## How Kortral avoids wrong answers

1. **Every plan is recalculated** against the rules, and the largest miss is reported as `violation`.
2. **Limits are rounded to the safe side.** If a digit is uncertain, the limit becomes a little weaker rather than wrong.
3. **Graphics cards are never believed blindly.** The main program checks their results.
4. **You can ask for a proof file** with `--proof`, for smaller whole-number models. Another program can check it.
5. **The ideas behind important shortcuts are proven** in [Lean 4](../formal/kortralcert/). This covers the mathematics, not the code. [More about proofs](articles/lean4-formally-verified-optimization-kortral.md).

## Where to find things

```text
kortral/
├── src/                         # Pure safe Rust (#![forbid(unsafe_code)]) core library & CLI
│   ├── time.rs, parallel.rs     # Portable clock (std / WASM performance.now) & scoped parallelism
│   ├── ir.rs                    # Compact 1-byte OpCode DAG + TemplateBlock SIMD Jacobian & HVP
│   ├── hxm/                     # .hxm lexer, parser, compiler, template cache
│   ├── mps.rs, lp_fmt.rs, nl_fmt.rs, fzn_fmt.rs  # Standard file-format parsers
│   ├── lsp.rs                   # JSON-RPC 2.0 Language Server (`kortral --lsp`)
│   ├── agent.rs, mcp.rs         # AI-Agent JSON core & built-in MCP 2026-07-28 server (`kortral --mcp`)
│   ├── mcp_http.rs, mcp_tasks.rs # Streamable HTTP transport (`--mcp-http`) & MCP Tasks (`tasks/get`)
│   ├── cert/tape.rs             # Auditable ProofTape & Lean 4 KortralCert certificate emitter
│   └── search/                  # Modular optimization engines:
│       ├── mip.rs, mip/async_bc.rs     # Async work-stealing B&C, live ALNS, Symmetry, VIPR, Callbacks
│       ├── presolve/, presolve/event_queue.rs # Incremental event-queue presolve, Tarjan SCC, probing
│       ├── cuts.rs, benders.rs         # GMI, 2-row GMI, Balas LaP, c-MIR, Mixing, GF(2), Benders, Perspective
│       ├── heuristics.rs               # ALNS, DINS, Local Branching, FP 2.0, RENS, Crossover, FJ
│       ├── sparse_simplex.rs           # Hypersparse Forrest–Tomlin Simplex + 106-bit DD refinement
│       ├── ipm.rs, hsd.rs, crossover.rs, sparse_ldl.rs # Thinned-ND LDL^T, HSD barrier, Dual Push
│       ├── iis.rs                      # Minimal IIS Conflict Refiner
│       ├── vrp.rs, vrp_cg.rs           # Bandit-SISR / HGS + Exact Bucket-Graph BPC + lm-R1C + DNG
│       ├── cdcl.rs                     # Lazy-Domain CDCL/LCG, LinearLpTheory, Galloping Core LB
│       ├── ipopt_nlp.rs, nlp.rs, minlp.rs # Supernodal KKT NLP, SQP, Global Spatial MINLP
│       └── clauses.rs, bound_bus.rs, gpu.rs # Shared WatchedClauseDb, BoundBus 3.0, GPU IPC
├── bindings/
│   ├── wasm/                    # Pure WebAssembly (`kortral-wasm`), ESM/TS SDK & Web Worker Studio
│   └── c-abi/                   # Native C-ABI shared library (`kortral-capi`)
├── formal/kortralcert/          # Zero-Mathlib Lean 4 soundness kernel (33 zero-sorry theorems)
├── python/                      # Zero-copy NumPy CSR package (`kortral`) + KortralModel / Pyomo SDK
├── accelerators/
│   ├── wgpu/                    # Cross-platform Vulkan/Metal/DX12 WebGPU HPR-LP + Batched SpMM
│   ├── metal/                   # Native Apple Silicon Metal shaders & runner
│   └── cuda/                    # Native Linux NVIDIA CUDA FP64 HPR-LP 2.0 + Batched SpMM
├── skills/kortral/              # Open Agent Skill (`SKILL.md` + progressive-disclosure references)
├── AGENTS.md, llms.txt          # AI-agent repository guide & LLM documentation index
├── editors/vscode-hxm/          # VS Code syntax highlighting & LSP client extension
├── docs/articles/               # Deep-dive technical articles (Neuro-Symbolic AI & Lean 4 Verification)
├── examples/                    # Runnable .hxm and Rust examples
├── tests/                       # 459 unit, integration, soundness, MCP, and regression tests
├── scripts/                     # Frozen 231-model benchmark harness, vendor quality gate, VIPR checker
└── specs/                       # Full architecture blueprints & verified wave-by-wave results
```

## Checks before a change is accepted

See [CONTRIBUTING.md](../CONTRIBUTING.md) for the commands. In short: formatting, warnings treated as errors, all tests, the browser tests, and for the website a check of every game.
