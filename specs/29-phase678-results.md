# 29 · Phases 6–8 Results: Full `.hxm` Language Parity, `OpCode` Engine, Native C-ABI, RCC+$ng$-Route Sub-1% CVRP Duals, Burer–Monteiro SDP (`0.26%` Gap), GPU Houdayer ICM, 1-WL Symmetry Breaking, Flow Covers, Mehrotra IPM & Symplectic Hamiltonian NLP

**20 December 2026** · [Beyond-Hexaly Blueprint](28-beyond-hexaly-blueprint.md) · [Phase 5](27-phase5-results.md) · [Raw Phases 6–8 JSON](phase678/results.json) · [Benchmark harness](../scripts/phase678-bench.py)

This record verifies the full implementation and paired empirical measurements of **Phases 6, 7, and 8** from [Spec 28](28-beyond-hexaly-blueprint.md), bringing Kortral to complete multidisciplinary maturity across Optimization, Mathematics, Physics, and Systems/GPU Engineering.

---

## 1 · Implemented Breakthroughs Across Phases 6–8

| Phase & Pillar | Modules | First-Principles Engineering |
|---|---|---|
| **6.1 · Zero-String 1-Byte `OpCode` DAG Engine** | `src/model.rs`, `src/search/nlp.rs`, `src/hxm/` | Replaced heap-allocated `Op::Call(String)` with a `#[repr(u8)]` Copy `OpCode` enum with direct jump-table dispatch in `Node::eval`, `Model::score`, `constraint_violation`, and `reverse_ad_into`, plus exact Reverse-Mode AD for hyperbolic & inverse-trig functions (`asin`, `acos`, `atan`, `atan2`, `sinh`, `cosh`, `tanh`, `log10`, `log2`, `cbrt`, `hypot`). |
| **6.2 · Full Hexaly Modeler (`.hxm`) Language Completeness** | `src/hxm/{parser.rs, mod.rs, expressions.rs, runtime.rs}`, `src/model.rs` | Added first-class `Val::Map` dictionaries & `{ k: v }` map literals + dot-property read/write (`obj.field = v`), first-class lambdas (`x => e`, `(a, b) => e`), higher-order array methods (`sort`, `sort(cmp)`, `map`, `filter`, `add`, `push`, `remove`, `reverse`, `contains`, `indexOf`, `first`, `last`), `switch/case/default`, `try/catch`, `++`/`--`, `in` membership, `use math/json/string/csv`, full `math.*` & `json.parse`/`json.stringify` modules, full `string` methods, `output()` solution metadata (`hxSolutionStatus`, `hxSolutionViolation`, `hxObjectiveBound`), native `distinct(...)` (`Op::AllDifferent`), and native `disjoint(...)` / `cover(...)` on `list` variables (`Op::ListDisjoint` / `Op::ListCover`). |
| **6.3 · Native C-ABI Shared Library + In-Process Python SDK** | `bindings/c-abi/`, `python/kortral_sdk.py` | Isolated `cdylib` (`target/release/libkortral_capi.dylib`) keeping root crate 100% `#![forbid(unsafe_code)]`; auto-loaded by `python/kortral_sdk.py` via `ctypes` for zero-subprocess in-process optimization. |
| **7.1 · Exact Rounded Capacity Cuts (RCCs) + $ng$-Route Cut-and-Price** | `src/search/vrp_cg.rs` | Separated Lysgaard–Letchford–Eglese fractional-cluster Rounded Capacity Cuts $\sum_{(u,v) \in \delta(S)} x_{uv} \ge 2 \lceil D(S)/Q \rceil$ inside $ng$-route Column Generation with **zero extra DP state** (boundary arc dual subtraction) and exact Dinkelbach–Farley certification. |
| **7.2 · Burer–Monteiro Oblique-Manifold Riemannian SDP + Exact Cholesky Spectral Bounds** | `accelerators/metal/src/sdp.rs`, `src/search/cut.rs` | Low-rank Riemannian Barzilai–Borwein SDP on $\mathcal{OB}(n, r)$ + Goemans–Williamson hyperplane rounding (integrated into BOTH `kortral-metal maxcut` and CPU `src/search/cut.rs`!) + **exact Cholesky PSD certification** of $\sigma I - (L - 2 \operatorname{diag}(u)) \succ 0$ giving 100% mathematically sound global Max-Cut upper bounds. |
| **7.3 · Physics GPU Houdayer Isoenergetic Cluster Moves (ICM)** | `accelerators/metal/src/ising.rs` | Paired dual-ladder $(A, B)$ Parallel Tempering on Apple Silicon Metal GPU performing macroscopic BFS percolation-cluster swaps between matched-temperature replicas ($\Delta H_{\text{total}} \equiv 0 \implies P_{\text{accept}} = 1.0$, exact detailed balance!). |
| **8.1 · 1-WL Symmetry Breaking & Padberg–Van Roy–Wolsey Flow-Cover Cuts** | `src/search/presolve.rs`, `src/search/cuts.rs`, `src/search/mip.rs` | Exact column-twin + 1-WL Weisfeiler–Leman block-automorphism verification emitting mathematically sound single-orbit symmetry-breaking chains $y_0 \ge y_1 \ge \dots \ge y_{K-1}$; generalized variable-upper-bound Flow-Cover cut separation for fixed-charge network MILPs. |
| **8.2 · Pure Safe Rust Mehrotra Predictor–Corrector Interior-Point Barrier Solver** | `src/search/ipm.rs`, `src/search/mip.rs` | Ruiz-equilibrated primal-dual Mehrotra Predictor–Corrector IPM with regularized normal-equations Cholesky, cubic centering $(\mu_{\text{aff}}/\mu)^3$, and exact Neumaier–Shcherbina safe dual certification (converges in 12–25 iterations to $10^{-8}$). |
| **8.3 · Symplectic Hamiltonian Leapfrog NLP & Root OBBT Global MINLP** | `src/search/nlp.rs`, `src/search/minlp.rs` | Underdamped Velocity-Verlet symplectic momentum exploration with elastic box reflection before L-BFGS quenching on multimodal continuous NLPs; mathematically sound Root Optimality-Based Bound Tightening (OBBT) via safe dual bounds inside `minlp-sbb`. |

---

## 2 · Independently Verified Empirical Measurements (`specs/phase678/results.json`)

### 2.1 Burer–Monteiro Riemannian SDP + Cholesky Spectral Bounds + GPU PT/ICM/Tabu (1 s)

| Instance | Spins / Edges | Old CPU Tabu (Phase 4) | **Phase 7 CPU SDP+Tabu** | **Phase 7 GPU+SDP Hybrid** | **Cholesky-Certified SDP Upper Bound** | **Certified Global Gap** |
|---|---:|---:|---:|---:|---:|---:|
| `ising3.0-300_5555` | 300 / 44,850 | `8,263,782` | **`8,457,763`** (`+193,981`) | **`8,486,950`** (`+223,168`!) | **`8,509,500`** (`222 ms`) | **`0.26%`** |
| `ising2.5-300_5555` | 300 / 44,850 | `8,320,302` | **`8,535,158`** (`+214,856`) | **`8,546,086`** (`+225,784`!) | **`8,620,330`** (`221 ms`) | **`0.86%`** |
| `g05_100.0` | 100 / 2,475 | `1,430` | **`1,430`** | **`1,430`** (616M/s) | **`1,463`** (`6.25 ms`) | **`2.26%`** |
| `t3g7_5555` | 343 / 1,029 | `28,205,224` | `28,221,691` | **`28,302,918`** (2.58B/s, 30 ICM swaps) | **`30,718,929`** (`38.9 ms`) | **`7.86%`** |

### 2.2 Exact Rounded Capacity Cuts (RCCs) + $ng$-Route Cut-and-Price Certified CVRP Dual Bounds (450 ms)

| Instance | BKS | Kortral UB (4t) | Phase 3 Held–Karp Gap | Phase 5 $ng$-Route Gap | **Phase 7 RCC + $ng$-Route LB (Gap)** |
|---|---:|---:|---:|---:|---:|
| `A-n45-k6` | 944 | **944** (`0.00%`) | 25.53% | 2.65% | **`935` (`0.95%` — sub-1%!)** |
| `A-n32-k5` | 784 | **784** (`0.00%`) | 21.68% | 3.70% | **`776` (`1.02%`)** |
| `X-n101-k25` | 27,591 | **27,591** (`0.00%`) | 38.44% | 1.58% | **`27,243` (`1.26%`)** |
| `A-n60-k9` | 1,354 | **1,354** (`0.00%`) | 45.35% | 2.58% | **`1,330` (`1.77%`)** |

### 2.3 1-WL Symmetry Breaking, Flow-Cover Cuts, Symplectic Hamiltonian NLP, Root OBBT MINLP & Native C-ABI

* **Symmetric 8-Identical-Bin Packing MILP (`8! = 40,320` symmetries):** **`Optimal 4.0 == 4.0` in `22.7 ms` (45 nodes)** (matches HiGHS `4.0`).
* **Fixed-Charge 16-Supplier Flow-Cover MILP:** **`Optimal -100.90 == -100.90` in `22.4 ms` (3 nodes)** (matches HiGHS `-100.90`).
* **20D Multimodal Rastrigin Trigonometric NLP ($\approx 10^{19}$ local minima):** Symplectic Velocity-Verlet Hamiltonian + L-BFGS hits **exact global optimum `0.00000000`** (`violation = 0.0`) in **`5.9 ms`**.
* **Haverly Nonconvex Bilinear Pooling MINLP (with Root OBBT):** **`Status::Optimal`, `profit = 500.0000`, `violation = 0.0` in `6.3 ms`**.
* **Native C-ABI In-Process Python SDK (`libkortral_capi.dylib`):** **`0.06–0.24 ms/call`** vs. `3.5–4.2 ms/call` CLI subprocess (**17×–61× lower call latency**).

---

## 3 · Verification

* `cargo fmt --check` — **passed**
* `cargo clippy --locked --all-targets -- -D warnings` — **passed (0 warnings)**
* `cargo test --locked --release` — **147 / 147 Rust tests passed** (`#![forbid(unsafe_code)]` across the entire root crate, zero new Cargo dependencies in root `Cargo.toml`)
* `scripts/vendor.py --check-quality` — **33 / 33 original vendor `.hxm` checks passed**
* `cargo build --manifest-path bindings/c-abi/Cargo.toml --release` — **passed**
* `cargo build --manifest-path accelerators/metal/Cargo.toml --release --locked` — **passed**
