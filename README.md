# Kortral

**Kortral is a multi-paradigm mathematical optimization engine written in pure safe Rust (`#![forbid(unsafe_code)]`)—running natively across multi-core CPUs, 100% locally in web browsers via WebAssembly (`wasm32-unknown-unknown`), and optionally on GPUs, backed by a zero-Mathlib Lean 4 formal soundness kernel (`KortralCert`).**

[![CI](https://github.com/raphaelmansuy/kortral/actions/workflows/ci.yml/badge.svg)](https://github.com/raphaelmansuy/kortral/actions/workflows/ci.yml)
[![Lean 4](https://github.com/raphaelmansuy/kortral/actions/workflows/lean4.yml/badge.svg)](https://github.com/raphaelmansuy/kortral/actions/workflows/lean4.yml)
[![Release](https://img.shields.io/github/v/release/raphaelmansuy/kortral)](https://github.com/raphaelmansuy/kortral/releases)
[![License: AGPL v3 / Commercial](https://img.shields.io/badge/License-AGPL%20v3%20%7C%20Commercial-blue.svg)](LICENSING.md)
[![Rust](https://img.shields.io/badge/Rust-1.88%2B%20(edition%202024)-orange.svg)](Cargo.toml)
[![Safe Rust](https://img.shields.io/badge/unsafe-forbid(unsafe__code)-brightgreen.svg)](src/lib.rs)
[![WebAssembly](https://img.shields.io/badge/WASM-wasm32--unknown--unknown%20(2.24%20MB%20gz)-654FF0.svg)](bindings/wasm/README.md)
[![MCP 2026-07-28](https://img.shields.io/badge/MCP-2026--07--28%20Built--In%20Server-10B981.svg)](skills/kortral/SKILL.md)
[![Lean 4 Proofs](https://img.shields.io/badge/Lean%204%20KortralCert-33%20theorems%20%C2%B7%200%20sorry-informational.svg)](formal/kortralcert/)

See the latest verified [**231-Model Frozen MIPLIB 2017 & 15 s Generalization Report (Wave 20 · Spec 110)**](specs/110-wave20-four-foundational-engines-231-and-15s-benchmark.md), the [**Full WebAssembly & V8 Verification Report (Wave 21 · Spec 111)**](specs/111-wave21-full-wasm32-web-solver-app.md), and earlier baseline assessments ([Spec 67](specs/67-edgesolver-assessment.md), [Spec 70](specs/70-integrity-and-bounds.md)) for full methodology, reproducible comparisons, and limitations.

![Kortral: One Safe Rust Binary, Seven Optimization Worlds](docs/images/seven-paradigms-architecture.jpg)

> **Featured Articles:**
> - [**Neuro-Symbolic AI Agents: Combining LLMs with Kortral for Zero-Hallucination Business Decisions**](docs/articles/neuro-symbolic-ai-agents-with-kortral.md) — MCP servers, self-healing `--iis` loops, browser WASM agents, shadow-price co-pilots, and 10 high-leverage business verticals.
> - [**Formally Verified Optimization: Pairing Kortral with Lean 4**](docs/articles/lean4-formally-verified-optimization-kortral.md) ([Execution Plan · Spec 57](specs/57-lean4-formal-verification-plan.md) · [`formal/kortralcert/`](formal/kortralcert/)) — Zero-Mathlib Lean 4 soundness proofs (33 machine-checked zero-`sorry` theorems), `ProofTape` emitters, VIPR/Farkas checkers, and verified AI-agent policy guardrails.

Kortral brings **seven optimization worlds** into a single cohesive, cross-fertilized solver—without Fortran toolchains, BLAS/LAPACK/HSL installations, or license servers:

1. **Linear Programming (LP)** — Dense & Hypersparse Gilbert–Peierls Forrest–Tomlin Dual/Primal Simplex with BFRT & 106-bit Dekker–Knuth double-double iterative refinement, Thinned Nested-Dissection Supernodal Sparse $LDL^T$ Mehrotra + Ye–Todd–Mizuno HSD Barrier + Crossover Dual Push, Concurrent Root LP Portfolio Racing (`Simplex || Barrier`), and Halpern-Restarted rPDHG.
2. **Mixed-Integer Linear Programming (MILP)** — Incremental PaPILO-style Event-Queue Presolve (`presolve/event_queue.rs` with 2-SAT Tarjan SCC, probing Big-M, shifted/subset row domination, multi-term eq aggregation, fill-canceling sparsification, monotone binary substitution), Asynchronous Work-Stealing Multi-Core Branch-and-Cut + Live ALNS/FP2/FJ worker (`mip/async_bc.rs`) + `ConcurrentMIP`, GMI / 2-Row Tableau GMI / Balas Lift-and-Project / 3–4-Row Aggregated c-MIR / Mixing-Set / GF(2) 0-1/2 / Implied-VUB / Flow-Cover / `(l, S)` Lot-Sizing / Automatic Benders / Günlük–Linderoth Perspective cuts, Global Dynamic Cut Pool, Mid-Tree Restarts, Saucy 1-WL Symmetry & Orbitopes, Minimal **IIS** Conflict Refiner (`--iis`), **VIPR** Branch-and-Bound Proof Certificates (`--proof`), and **ProofTape** + Lean 4 **`KortralCert`** verification.
3. **Vehicle Routing (CVRP & VRPTW)** — Bandit-SISR / HGS large-scale heuristic routing (up to 30,000 stops) **and** Exact Branch-Price-and-Cut (Bidirectional Half-Way `Q/2` Bucket-Graph Pareto Labeling, Sparse Vertex-Local `lm-R1C` cuts, Dynamic `ng`-Set Augmentation, RCAF + A\* Route Enumeration → Set-Partitioning MILP, and concurrent `HGS ↔ BPC` triad).
4. **Constraint Programming & Scheduling (CP / FlatZinc / JSSP)** — Lazy-domain CDCL / Lazy Clause Generation (LCG) with Hall-interval `AllDifferent`, Time-Table + Energetic `Cumulative`, `Disjunctive`, `Circuit`, `Diffn`, `Regular` (DFA), `LexLessEq`, `CountEq`, embedded 512-row `LinearLpTheory`, Galloping Core-Guided Lower-Bound Certifier, and `wave_n6` 1M-operation scheduling.
5. **Continuous Nonlinear Programming (NLP & AC-OPF)** — Reverse-mode & compiled SIMD `TemplateBlock` 1st/2nd-order HVP automatic differentiation, 8-column register-tiled supernodal parallel-subtree $LDL^T$ Newton-KKT barrier solver, and Active-Set SQP crossover (solves 100k-variable AC-OPF in ~6.6 s).
6. **Global Nonconvex MINLP** — Factorable McCormick, Meyer–Floudas trilinear `x·y·z`, odd-cube `x³`, even-quartic `x⁴/x⁶`, fractional `x/y`, trig `sin/cos`, Shor SDP spectral cuts, perspective cones, Ryoo–Sahinidis zero-cost Marginal Reduced-Cost Range Reduction, Batched GPU `SpMM` OBBT, and deterministic parallel spatial Branch-and-Cut.
7. **Zero-Backend WebAssembly (`wasm32-unknown-unknown`) & Optional GPU Acceleration** — Compiles cleanly to a `2.24 MB` gzipped browser WebAssembly module (`bindings/wasm/`) with `performance.now()` hard deadlines and a Web Worker Studio, alongside isolated binary IPC GPU accelerators (`kortral-cuda`, `kortral-wgpu`, `kortral-metal`) running fused HPR-LP 2.0 + Batched 64-LP `SpMM`.

---

## Why Kortral?

Use a single safe-Rust engine across server CPUs, edge devices, Python/C++, and client-side web browsers. The engines share model IR, lock-free bound exchange (`BoundBus`), clause learning, presolve, and LP relaxations—with strict hard-deadline compliance and outward-rounded dual-bound certification.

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

The LP bound evaluator encloses reduced costs and rounds sums downward using basis-BTRAN and projected dual-cone verification. For decisions requiring machine-checked optimality, combine `--proof` (VIPR 1.0 + `viprchk`) with `ProofTape` and the Lean 4 `KortralCert` kernel in `formal/kortralcert/`. GPU status codes alone never certify infeasibility.

---

## Quick Start

### Prerequisites
- **Rust 1.88+** (edition 2024) — no external C/C++/Fortran libraries required.
- Optional: **Rust `wasm32-unknown-unknown` target + Node.js 22+** for browser WebAssembly, **Python 3.10+ & NumPy** for native Python bindings, **Lean 4 (`elan`/`lake`)** for `formal/kortralcert/`, **NVIDIA CUDA (`nvcc`)** for `kortral-cuda`, or **Vulkan/Metal/DX12** for `kortral-wgpu`.

### Build & Run Natively in 30 Seconds

```bash
git clone https://github.com/raphaelmansuy/kortral.git
cd kortral

# Build the pure safe Rust release binary
cargo build --locked --release

# Run the full verification suite (459 unit, integration, and doc tests)
cargo test --locked --release

# Solve your first model (.hxm)
./target/release/kortral examples/packing.hxm inFileName=data/packing.txt
```

### Build & Run 100% In-Browser (WebAssembly)

```bash
rustup target add wasm32-unknown-unknown
cargo build --locked --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/kortral_wasm.wasm bindings/wasm/web/

# Verify all 10 formats (including real MIPLIB .mps) inside Node.js V8
node bindings/wasm/test_wasm_node.mjs target/wasm32-unknown-unknown/release/kortral_wasm.wasm

# Launch the zero-backend Browser Web Solve Studio at http://localhost:8080/web/
python3 -m http.server 8080 --directory bindings/wasm
```

### Supported Input Formats & CLI Modes

```bash
kortral MODEL.hxm [inFileName=FILE] [solFileName=FILE] [name=VALUE ...] [hxTimeLimit=S] [hxNbThreads=N] [hxSeed=N]
kortral MODEL.mps [hxTimeLimit=S] [hxSeed=N] [--proof OUT.vipr] [--iis]
kortral MODEL.lp  [hxTimeLimit=S] [hxSeed=N]
kortral MODEL.nl  [hxTimeLimit=S] [hxSeed=N]
kortral MODEL.fzn [hxTimeLimit=S]
kortral --solve-json  [FILE|-] [--iis] [--slacks] [--duals] [--lean4-cert] [--nonzero-only] [hxTimeLimit=S]
kortral --pareto-json [FILE|-] [hxTimeLimit=S] [hxSeed=N]
kortral --solve-vrp   [FILE|-] [hxTimeLimit=S]
kortral --check-hxm   [FILE|-]
kortral --mcp
kortral --mcp-http [--bind 127.0.0.1:8080] [--path /mcp] [--allow-origin ORIGIN] [--auth-token TOKEN]
kortral --capabilities
kortral pmedian GRAPH [--seed N] [--starts N]
kortral kmeans  CSV K [--seed N] [--starts N]
kortral --lsp
```

---

## Tutorials

### Tutorial 1: Modeling with `.hxm` (Expression DAG, Constraints & CLI)

Kortral natively compiles and solves `.hxm` models (a clean expression-based modeling language supporting `bool`, `int`, `float`, `list`, `partition`, `interval`, and `set` decisions).

Create `knapsack.hxm`:

```text
function input() {
    weights = {2, 3, 4, 5, 7};
    values  = {6, 8, 9, 12, 16};
}

function model() {
    for [i in 0...5] { take[i] <- bool(); }

    constraint sum[i in 0...5](weights[i] * take[i]) <= 10;
    maximize   sum[i in 0...5](values[i] * take[i]);
}
```

Run it from the CLI:

```bash
./target/release/kortral knapsack.hxm
```

You can also try the built-in examples right away:

```bash
./target/release/kortral examples/tour.hxm hxSeed=7
./target/release/kortral examples/balance.hxm
./target/release/kortral examples/dispatch.hxm solFileName=dispatch.sol
./target/release/kortral examples/cumulative.hxm inFileName=data/packing.txt
./target/release/kortral kmeans data/iris.csv 3 --seed 0 --starts 12
./target/release/kortral pmedian data/graph.txt
```

---

### Tutorial 2: Solving MILPs (`.mps` / `.lp`), Exporting VIPR Proofs & Finding Minimal IIS

Kortral parses standard **MPS** (including `INDICATORS`) and **CPLEX LP** files directly, outputs JSON with verified primal/dual bounds and feasibility residuals, and can emit independently verifiable **VIPR 1.0** Branch-and-Bound optimality certificates or compute **Minimal Irreducible Infeasible Subsets (IIS)** when a model is infeasible.

#### 1. Solve a `.lp` file

Create `production.lp`:

```lp
Maximize
 obj: 40 x1 + 30 x2
Subject To
 labor:   2 x1 +   x2 <= 100
 wood:      x1 +   x2 <= 80
 demand:    x1        <= 40
Bounds
 x1 >= 0
 x2 >= 0
Generals
 x1 x2
End
```

```bash
./target/release/kortral production.lp hxTimeLimit=5
```

#### 2. Export a Certified VIPR Proof (`.mps` / `.lp`)

```bash
./target/release/kortral my_problem.mps hxTimeLimit=10 --proof certificate.vipr
```

The default `vipr` feature uses pure Rust `num-bigint` and `num-rational` for exact rational reconstruction (build with `--no-default-features` to omit them). Verify the exported certificate independently against [viprchk](https://github.com/scipopt/vipr) and HiGHS using `scripts/check_vipr.py`:

```bash
./target/release/kortral input.lp --proof result.vipr > result.json
python3 scripts/check_vipr.py input.lp result.json result.vipr
```

#### 3. Diagnose an Infeasible Model with Minimal IIS (`--iis`)

```bash
./target/release/kortral infeasible_model.mps --iis
```

---

### Tutorial 3: Native Python NumPy CSR Binding, Modeling SDK & Pyomo

Kortral ships a native C-ABI library (`bindings/c-abi`) and Python package (`python/kortral`) that pass NumPy CSR pointers into Rust, alongside a high-level Pythonic modeling SDK (`python/kortral_sdk.py`) and Pyomo wrapper (`python/kortral_pyomo.py`).

#### Build the Native Shared Library

```bash
cargo build --locked --release --manifest-path bindings/c-abi/Cargo.toml
```

#### NumPy CSR LP / MILP & IIS in Python

```python
import numpy as np
import kortral  # PYTHONPATH=python or `pip install -e python/`

# Solve: min -3 x0 - 2 x1  s.t.  x0 + x1 <= 4,  0 <= x0 <= 2,  0 <= x1 <= 3,  x integer
res = kortral.solve_csr(
    c=np.array([-3.0, -2.0]),
    lx=np.array([0.0, 0.0]),
    ux=np.array([2.0, 3.0]),
    row_ptr=np.array([0, 2], dtype=np.uint32),
    col_idx=np.array([0, 1], dtype=np.uint32),
    row_val=np.array([1.0, 1.0]),
    lc=np.array([-np.inf]),
    uc=np.array([4.0]),
    is_int=np.array([1, 1], dtype=np.uint8),
    time_limit_s=5.0,
)
print(res)
# {'status': 'Optimal', 'x': array([2., 2.]), 'objective': -10.0, 'dual_bound': -10.0, 'violation': 0.0}

# Diagnose an infeasible CSR system via Minimal IIS:
iis = kortral.compute_iis_csr(
    lx=np.array([0.0, 0.0]),
    ux=np.array([1.0, 1.0]),
    row_ptr=np.array([0, 2, 4], dtype=np.uint32),
    col_idx=np.array([0, 1, 0, 1], dtype=np.uint32),
    row_val=np.array([1.0, 1.0, 1.0, 1.0]),
    lc=np.array([2.5, -np.inf]),
    uc=np.array([np.inf, 1.5]),
)
print("Conflicting rows & bounds:", iis)
```

#### High-Level Python Modeling SDK

```python
from python.kortral_sdk import KortralModel

m = KortralModel()
y = m.bool_var("open_plant")
x = m.float_var(0.0, 10.0, "production")
m.constraint(x <= 8.0 * y)
m.maximize(12.0 * x - x * x - 15.0 * y)

res = m.solve(time_limit=2)
print(res["status"], res["objectives"], res["decisions"])
# Optimal [21.0] {'open_plant': 1.0, 'production': 6.0}
```

---

### Tutorial 4: Exact & Heuristic Vehicle Routing (CVRP) in Rust

Kortral provides both **Bandit-SISR / HGS** routing heuristics and an **Exact Branch-Price-and-Cut** engine (`cvrp_bpc_exact_bound` / `cvrp_bpc_with_hgs_triad`) combining Bidirectional Half-Way `Q/2` Bucket-Graph Pareto Labeling, Sparse Vertex-Local `lm-R1C` cuts, Dynamic `ng`-Set Augmentation, and Route Enumeration → Set-Partitioning MILP.

```rust
use std::time::Duration;
use kortral::vrp_cg::cvrp_bpc_exact_bound;

fn main() {
    // 4 customers + depot (index n = 4), symmetric integer distance matrix (stride = n + 1)
    let n = 4;
    let pts = [(10.0_f64, 0.0), (10.0, 5.0), (-10.0, 0.0), (-10.0, 5.0), (0.0, 0.0)];
    let stride = n + 1;
    let mut cost = vec![0i32; stride * stride];
    for i in 0..stride {
        for j in 0..stride {
            cost[i * stride + j] = (pts[i].0 - pts[j].0).hypot(pts[i].1 - pts[j].1).round() as i32;
        }
    }
    let demands = [4, 4, 4, 4];
    let capacity = 8;

    let (lb, ub, nodes) = cvrp_bpc_exact_bound(
        n,
        &cost,
        &demands,
        capacity,
        1_000,
        &[],
        Duration::from_secs(2),
    )
    .expect("BPC certified");
    println!("Certified CVRP: LB = {lb}, UB = {ub}, BPC nodes = {nodes}");
}
```

---

### Tutorial 5: Constraint Programming & FlatZinc (`.fzn`)

Kortral solves FlatZinc models directly from the CLI—including `alldifferent`, `cumulative`, `disjunctive`, `circuit`, `diffn`, `regular` (DFA), `lex_lesseq`, `count_eq`, and reified linear constraints—powered by a multi-threaded CDCL/LCG + Galloping Core-Guided LB + CP-LNS portfolio.

Create `shifts.fzn`:

```fzn
var 1..2: d1; var 1..2: d2; var 1..2: d3; var 1..2: d4; var 1..2: d5;
var 5..10: total;

% DFA: state 1 = Day/start, state 2 = Night; forbid transition (state 2, symbol 2 -> 0)
constraint fzn_regular([d1, d2, d3, d4, d5], 2, 2, [1, 2, 1, 0], 1, {1, 2});
constraint int_lin_eq([1, 1, 1, 1, 1, -1], [d1, d2, d3, d4, d5, total], 0);

solve maximize total;
```

```bash
./target/release/kortral shifts.fzn hxTimeLimit=3
# Optimal total = 8  ([2, 1, 2, 1, 2])
```

Or construct a `CpModel` directly in Rust (`kortral::cdcl::solve_cp_portfolio`):

```rust
use std::time::Duration;
use kortral::{
    Status,
    cdcl::{CpConstraint, CpModel, CpObjective, solve_cp_portfolio},
};

let cp = CpModel {
    names: (0..4).map(|i| format!("x{i}")).collect(),
    lo: vec![1; 4],
    hi: vec![4; 4],
    constraints: vec![CpConstraint::AllDifferent(vec![0, 1, 2, 3])],
    objective: CpObjective::MinimizeLinear(vec![(0, 4), (1, 3), (2, 2), (3, 1)], 0),
};
let sol = solve_cp_portfolio(&cp, Some(Duration::from_secs(2)), 4);
assert_eq!(sol.status, Status::Optimal);
assert_eq!(sol.objective, Some(20)); // x = [1, 2, 3, 4]
```

---

### Tutorial 6: Global Nonconvex MINLP & Smooth Nonlinear Optimization (NLP)

Kortral lifts nonconvex algebraic models (bilinear `x·y`, trilinear `x·y·z`, powers `x², x³, x⁴, x⁶`, division `x/y`, `exp`, `log`, `sin`, `cos`) into convex relaxations with Ryoo–Sahinidis Marginal RC Tightening, Shor SDP spectral cuts, and deterministic parallel spatial Branch-and-Cut.

```rust
use std::{collections::BTreeMap, time::Duration};
use kortral::{Options, Status, hxm, solve};

fn main() -> kortral::Result<()> {
    // Nonconvex bilinear + binary MINLP: exact global minimum = 4 * sqrt(6) ≈ 9.79796
    let src = r#"
        function model() {
            y  <- bool();
            x1 <- float(0, 6);
            x2 <- float(0, 6);
            constraint x1 * x2 >= 4 - 2 * y;
            constraint x1 + x2 <= 8;
            minimize 2 * x1 + 3 * x2 + 4 * y;
        }
    "#;
    let (model, _) = hxm::compile(src, &BTreeMap::new(), None)?;
    let sol = solve(&model, &Options {
        time_limit: Some(Duration::from_secs(3)),
        threads: 4,
        ..Options::default()
    })?;
    assert_eq!(sol.status, Status::Optimal);
    println!("Global MINLP optimum = {:.6} (viol = {:.2e})", sol.objectives[0], sol.violation);
    Ok(())
}
```

For large smooth NLPs (e.g., AMPL `.nl` files or 100k-variable AC-OPF), pass `.nl` directly to the CLI:

```bash
./target/release/kortral my_nlp.nl hxTimeLimit=10
```

---

### Tutorial 7: Cross-Vendor GPU Acceleration (WebGPU / Metal / NVIDIA CUDA) + Vertex Crossover

Root `kortral` stays 100% `#![forbid(unsafe_code)]` with zero GPU dependencies. Optional hardware accelerators live under `accelerators/` and connect automatically over raw binary IPC (`< 2 ms` serialization):

```bash
# Cross-platform Vulkan / Metal / DX12 (macOS, Linux, Windows)
cargo build --locked --release --manifest-path accelerators/wgpu/Cargo.toml

# Native Apple Silicon Metal (macOS)
cargo build --locked --release --manifest-path accelerators/metal/Cargo.toml

# Native Linux NVIDIA CUDA FP64 (H100 / B200 / A100 / L40S)
make -C accelerators/cuda ARCH=sm_90

# Run HPR-LP 2.0 on GPU + independent CPU f64 certification (+ optional crossover)
KORTRAL_GPU=1 KORTRAL_GPU_CROSSOVER=1 \
KORTRAL_GPU_BIN=./accelerators/wgpu/target/release/kortral-wgpu \
  ./target/release/kortral large_lp.mps hxTimeLimit=15
```

Setting `KORTRAL_GPU=1` also activates **Batched GPU `SpMM` Strong Branching** (`mip.rs`) and **Batched GPU `SpMM` Root OBBT** (`minlp.rs`) automatically.

---

### Tutorial 8: Embedding in Rust, C/C++, and VS Code LSP

#### Rust Crate (`Cargo.toml`)

```toml
[dependencies]
kortral = { git = "https://github.com/raphaelmansuy/kortral.git" }
```

```rust
use kortral::{hxm, solve, Status};

fn main() -> kortral::Result<()> {
    let source = "function model() { x <- int(1, 8); maximize x; }";
    let (model, options) = hxm::compile(source, &Default::default(), None)?;
    let sol = solve(&model, &options)?;
    assert_eq!(sol.status, Status::Optimal);
    assert_eq!(sol.objectives, [8.0]);
    Ok(())
}
```

Kortral also supports **lazy-cut / user-cut callbacks** (`kortral::mip::solve_mip_with_callback`), **incremental LP bound/objective updates** (`with_updated_bounds`, `with_updated_objective`), and **template caching** (`hxm::Template::parse`) for batch solving.

#### Native C / C++ ABI (`bindings/c-abi`)

`libkortral_capi.{so,dylib,dll}` exports `kortral_version()`, `kortral_solve_csr_f64(...)`, `kortral_solve_lp_duals_csr_f64(...)`, `kortral_compute_iis_csr_json(...)`, `kortral_solve_hxm_json(...)`, `kortral_solve_mps_json(...)`, and `kortral_free_string(ptr)`.

#### VS Code / Neovim / Helix LSP (`editors/vscode-hxm`)

Kortral includes a built-in JSON-RPC 2.0 Language Server (`kortral --lsp`) providing live diagnostics, hover documentation, autocompletion, and document symbols for `.hxm` files. See [`editors/vscode-hxm/README.md`](editors/vscode-hxm/README.md).

---

### Tutorial 9: Zero-Backend In-Browser WebAssembly (`bindings/wasm/`)

Kortral compiles cleanly to pure `wasm32-unknown-unknown` (`6.67 MB` raw / **`2.24 MB` gzipped**) with a zero-dependency ES Module & TypeScript SDK ([`bindings/wasm/kortral.js`](bindings/wasm/kortral.js), [`kortral.d.ts`](bindings/wasm/kortral.d.ts)) and a ready-to-run Web Worker browser studio ([`bindings/wasm/web/index.html`](bindings/wasm/web/index.html)).

```js
import { Kortral } from "./bindings/wasm/kortral.js";

const solver = await Kortral.load("./kortral_wasm.wasm");

const res = solver.solveLp(`
Maximize
 obj: 40 x1 + 55 x2 + 65 x3 + 80 x4
Subject To
 cap1: 2 x1 + 3 x2 + 4 x3 + 5 x4 <= 11
 cap2: 1 x1 + 2 x2 + 1 x3 + 3 x4 <= 6
Bounds
 0 <= x1 <= 3
 0 <= x2 <= 3
General
 x1 x2
Binary
 x3 x4
End`, { timeLimitMs: 2000, seed: 0 });

console.log(res.status, res.objective, res.wall_ms); // Optimal 200 ~36 ms
```

See [`bindings/wasm/README.md`](bindings/wasm/README.md) for the complete API (`solveHxm`, `solveMps`, `solveLp`, `solveNl`, `solveFzn`, `solveModel`, `computeIis`, `solveVrp`) and Web Worker deployment guide.

---

### Tutorial 10: Lean 4 Formal Soundness Kernel (`formal/kortralcert/`)

Kortral's standalone, zero-Mathlib Lean 4 kernel (**`KortralCert`**, [`formal/kortralcert/`](formal/kortralcert/)) machine-checks **33 zero-`sorry` soundness theorems** covering Farkas LP dual lower bounds, presolve reductions (Big-M, SOS1 cliques, 2-SAT Tarjan SCC, row domination, multi-term substitution, sparsification, monotone binary substitution), cutting-plane validity (split disjunctions, Mixing-Set, GF(2) 0-1/2, Balas Lift-and-Project, Benders, Perspective cuts), `BoundBus` asynchronous work-stealing monotonicity, and `ProofTape` inductive composition.

```bash
cd formal/kortralcert
lake build
```

In Rust, [`kortral::cert::tape::ProofTape`](src/cert/tape.rs) records auditable derivation steps, independently replays primal and dual witnesses against the unpresolved `LinearProgram`, and emits standalone Lean 4 certificates via `tape.to_lean4_certificate("my_solve")`.

---

### Tutorial 11: AI Agents — Built-In MCP Server (`2026-07-28`), `SKILL.md` & JSON Stdin CLI

Kortral is built from first principles to be used directly by AI Agents (**OpenCode**, **Claude Code**, **Claude Desktop**, **Codex**, **Cursor**, **LangGraph**) with **zero external runtime dependencies**:

- **Native Built-In MCP Server (`kortral --mcp` & `kortral --mcp-http`):** Implements the **December 2026 MCP `2026-07-28` specification** over **both stdio and Streamable HTTP (`POST /mcp` + SSE `text/event-stream` + `GET /healthz`)** with DNS-rebinding `Origin` validation, multi-tenant Bearer auth, `Mcp-Method`/`Mcp-Name` (`=?base64?...?=`) header verification (`-32020`), **MCP Tasks (`io.modelcontextprotocol/tasks` — `tasks/get`, `tasks/update`, `tasks/cancel` for multi-minute MIPLIB solves up to 60 min)**, and legacy `initialize` (`2025-11-25`..`2024-11-05`) compatibility.
- **7 Read-Only Agent Tools:** `kortral_solve_model` (named JSON LP/MILP + optional shadow prices & Lean 4 `KortralCert`), `kortral_diagnose_iis` (named Minimal IIS), `kortral_pareto_sweep` (2-objective frontier), `kortral_solve_vrp` (CVRP routing), `kortral_solve_text` (`.hxm`/`.lp`/`.mps`/`.nl`/`.fzn`), `kortral_check_hxm` (syntax validator), and `kortral_capabilities`, plus 4 on-demand modeling resources and 3 workflow prompts.
- **Agent Skill & Discoverability Pack:** [`skills/kortral/SKILL.md`](skills/kortral/SKILL.md) (progressive-disclosure skill with decision tree & verification protocol), [`AGENTS.md`](AGENTS.md), and [`llms.txt`](llms.txt).

#### Register in OpenCode (`opencode.json`) or Claude / Cursor (`mcpServers`)

```json
{
  "mcpServers": {
    "kortral": {
      "command": "/path/to/kortral/target/release/kortral",
      "args": ["--mcp"]
    }
  }
}
```

#### Direct Agent CLI Pipe (Zero Temp Files)

```bash
./target/release/kortral --solve-json - --duals << 'EOF'
{
  "variables": [
    { "name": "tables", "type": "continuous", "lb": 0, "ub": 40 },
    { "name": "chairs", "type": "continuous", "lb": 0, "ub": 80 }
  ],
  "constraints": [
    { "name": "labor", "terms": { "tables": 2, "chairs": 1 }, "sense": "<=", "rhs": 100 },
    { "name": "wood",  "terms": { "tables": 1, "chairs": 1 }, "sense": "<=", "rhs": 80 }
  ],
  "objective": { "sense": "max", "terms": { "tables": 40, "chairs": 30 } }
}
EOF
```

---

## Benchmark Evidence · December 2026

### 1. Frozen 231-Model MIPLIB 2017 Benchmark vs. 4-Thread HiGHS 1.16.1 (Wave 20 · [Spec 110](specs/110-wave20-four-foundational-engines-231-and-15s-benchmark.md))

Measured on a SHA-256 frozen 231-model MIPLIB 2017 panel (`bb9a0d1a48764bde`, `scripts/frozen_sota_bench.py`) at a strict **2.0 s** wall-clock limit per model (4 threads), with independent primal feasibility and dual-bound soundness verification:

| Panel & Budget | Metric | **Kortral (Wave 20, 4t)** | **HiGHS 1.16.1 (4t)** |
|---|---|---:|---:|
| **All 231 real MIPLIB models @ 2 s** | Feasible incumbent found | **`176 / 231` (`76.2%`)** | `133 / 231` (`57.6%`) |
| | Proven optimal (`Opt`) | **`49` (`2.45×`)** | `20` |
| | Hard-deadline overruns (`> 2.5 s`) | **`0 / 231`** | `69 / 231` |
| | Unsound dual bounds | **`0 / 231`** | `0 / 231` |
| | Head-to-head Primal (`W / T / L`) | **`109 W / 81 T / 41 L`** | — |
| | Head-to-head Dual (`W / T / L`) | **`65 W / 57 T / 56 L` (`+9` net)** | — |
| **200 strictly non-dev MIPLIB @ 2 s** | Feasible / Proven Optimal | **`145 / 200` (`72.5%`) · `36 Opt`** | `107 / 200` (`53.5%`) · `18 Opt` |
| | Hard-deadline overruns | **`0 / 200`** | `62 / 200` |
| **12 Held-Out Hard Models @ 15 s** | `sp97ic` / `drayage-25-27` / overruns | **`451.7M` / `104,125` (`1.9%` gap) / `0/12`** | `458.1M` / `—` / overruns |

### 2. Real V8 WebAssembly Benchmark (`wasm32-unknown-unknown`, Wave 21 · [Spec 111](specs/111-wave21-full-wasm32-web-solver-app.md))

Executed directly on the compiled `kortral_wasm.wasm` (`2.24 MB` gzipped) inside Node.js V8 (`node bindings/wasm/test_wasm_node.mjs`):

| Workload (Executed in V8 WASM) | Status | Verified Result | WASM Wall Time |
|---|---|---|---:|
| HXM MILP Knapsack / HXM Nonlinear / FlatZinc CP-SAT | `Optimal` / `Feasible` / `Optimal` | `113.0` / `0.0000` / `5` | `6.3 ms` / `3.8 ms` / `4.2 ms` |
| CPLEX `.lp` MILP / Structured JSON MILP / Minimal IIS | `Optimal` / `Optimal` / `Verified` | `200.0` / `43.0` / `minimal` | `36.8 ms` / `0.9 ms` / `< 1 ms` |
| Real MIPLIB 2017 `opt1217.mps` | `Optimal` | `-16.0 / -16.0` | **`256.8 ms`** |
| Real MIPLIB 2017 `haprp.mps` | `Optimal` | `3,673,280.68 / 3,673,280.68` | **`176.8 ms`** |
| Real MIPLIB 2017 `drayage-25-27.mps` (11k vars) @ `1,000 ms` | `Feasible` (`0` overrun) | `115,534.88 / 96,339.13` | **`990.0 ms`** |

### 3. Scope, Limitations & Additional Suites

- **Short-horizon vs. long-horizon MILP:** The 231-model benchmark measures 2 s and 15 s real-time budgets where Kortral's fast root LP racing, incremental presolve, and hard-clock adherence shine. On multi-minute / multi-hour MIPLIB proofs, commercial leaders (Gurobi, COPT, Xpress) still maintain a wide advantage in long-tree node throughput and deep simplex/barrier linear algebra.
- **Additional verified suites:** Fixed-route job shops (up to 10M-operation cases), CVRP Set A/X (`scripts/vendor.py --check-quality`), and earlier integrity/comparison audits are archived with raw scripts and CSVs in [`specs/README.md`](specs/README.md), [`specs/55-measured-roadmap.md`](specs/55-measured-roadmap.md), and [`specs/70-integrity-and-bounds.md`](specs/70-integrity-and-bounds.md).

---

## Repository Layout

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

---

## Development & Quality Gate

Every change is verified against a strict zero-warning, zero-unsound, cross-target gate:

```bash
# Formatting & Clippy across native, C-ABI, WebAssembly, and WebGPU crates
cargo fmt --check
cargo fmt --check --manifest-path bindings/c-abi/Cargo.toml
cargo fmt --check --manifest-path bindings/wasm/Cargo.toml
cargo fmt --check --manifest-path accelerators/wgpu/Cargo.toml

cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --manifest-path bindings/c-abi/Cargo.toml --all-targets -- -D warnings
cargo clippy --locked --lib --target wasm32-unknown-unknown -- -D warnings
cargo clippy --locked --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown -- -D warnings
cargo clippy --locked --manifest-path accelerators/wgpu/Cargo.toml --all-targets -- -D warnings

# Full release test suite (459 tests) & reference quality gate
cargo test --locked --release
cargo build --locked --release
python3 scripts/vendor.py --check-quality

# Real V8 WebAssembly end-to-end suite (10 tests including MIPLIB)
cargo build --locked --release --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown
node bindings/wasm/test_wasm_node.mjs target/wasm32-unknown-unknown/release/kortral_wasm.wasm

# Lean 4 formal soundness kernel (33 zero-sorry theorems)
(cd formal/kortralcert && lake build)
```

---

## Community, Contributing & Citation

- **Questions & Modeling Discussions:** [GitHub Discussions](https://github.com/raphaelmansuy/kortral/discussions)
- **Bug Reports & Benchmark Gaps:** [GitHub Issues](https://github.com/raphaelmansuy/kortral/issues)
- **Contributing Guidelines:** [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) · [`SECURITY.md`](SECURITY.md)
- **Citing Kortral:** Click **"Cite this repository"** in the GitHub sidebar or use [`CITATION.cff`](CITATION.cff):

```bibtex
@software{mansuy2026kortral,
  author  = {Mansuy, Raphael},
  title   = {Kortral: A Multi-Paradigm CPU, WebAssembly, and GPU Mathematical Optimization Engine in Pure Safe Rust with Formal Lean 4 Soundness Proofs},
  version = {0.2.0},
  year    = {2026},
  url     = {https://github.com/raphaelmansuy/kortral},
  license = {AGPL-3.0-or-later}
}
```

---

## License

Kortral is **dual-licensed** under:

1. **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)** — see [`LICENSE`](LICENSE) for the complete verbatim text. You are free to use, study, modify, and redistribute Kortral for open-source projects, academic research, evaluation, and AGPL-compatible network services.
2. **Commercial License** — available for organizations embedding or hosting Kortral inside proprietary, closed-source products, web applications, or commercial cloud/SaaS platforms without AGPL-3.0 source-disclosure obligations.

See [`LICENSING.md`](LICENSING.md) for full open-source vs. commercial licensing details and contact information.
