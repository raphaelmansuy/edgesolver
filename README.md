# EdgeSolver

**EdgeSolver is a mathematical optimization engine with a safe Rust core and optional GPU accelerators.**

See the [December 2026 assessment](specs/67-edgesolver-assessment.md) and [measured implementation plan](specs/68-measured-plan.md) for current limitations, reproducible comparisons and research priorities. The strongest measured use case is fixed-route job-shop scheduling.

[![CI](https://github.com/raphaelmansuy/edgesolver/actions/workflows/ci.yml/badge.svg)](https://github.com/raphaelmansuy/edgesolver/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/raphaelmansuy/edgesolver)](https://github.com/raphaelmansuy/edgesolver/releases)
[![License: AGPL v3 / Commercial](https://img.shields.io/badge/License-AGPL%20v3%20%7C%20Commercial-blue.svg)](LICENSING.md)
[![Rust](https://img.shields.io/badge/Rust-1.88%2B%20(edition%202024)-orange.svg)](Cargo.toml)
[![Safe Rust](https://img.shields.io/badge/unsafe-forbid(unsafe__code)-brightgreen.svg)](src/lib.rs)

![EdgeSolver: One Safe Rust Binary, Seven Optimization Worlds](docs/images/seven-paradigms-architecture.jpg)

> **Featured Articles:**
> - [**Neuro-Symbolic AI Agents: Combining LLMs with EdgeSolver for Zero-Hallucination Business Decisions**](docs/articles/neuro-symbolic-ai-agents-with-edgesolver.md) — MCP servers, self-healing `--iis` loops, shadow-price co-pilots, and 10 high-leverage business verticals.
> - [**Formally Verified Optimization: Pairing EdgeSolver with Lean 4**](docs/articles/lean4-formally-verified-optimization-edgesolver.md) ([Execution Plan · Spec 57](specs/57-lean4-formal-verification-plan.md)) — Zero-trust VIPR/Farkas Lean 4 checkers, machine-checked cut/envelope proofs, `lean-edgesolver` C-ABI oracle tactics, and verified AI-agent policy guardrails.

EdgeSolver brings **seven optimization worlds** into a single cohesive, cross-fertilized solver—without Fortran toolchains, BLAS/LAPACK/HSL installations, or license servers:

1. **Linear Programming (LP)** — Dense & Hypersparse Gilbert–Peierls Forrest–Tomlin Dual/Primal Simplex with BFRT, Supernodal Sparse $LDL^T$ Mehrotra IPM + Vertex Crossover, and Halpern-Restarted rPDHG.
2. **Mixed-Integer Linear Programming (MILP)** — Presolve 5.5, Deterministic Work-Epoch Parallel Branch-and-Cut, GMI / Aggregated c-MIR / Generalized Flow-Cover / Barany–Van Roy–Wolsey `(l, S)` Lot-Sizing / RLT-1 / Clique / Odd-Hole cuts, Saucy 1-WL Symmetry & Root Orbitopes, RENS / Crossover / CDCL-Feasibility heuristics, Minimal **IIS** Conflict Refiner (`--iis`), and **VIPR** Branch-and-Bound Proof Certificates (`--proof`).
3. **Vehicle Routing (CVRP & VRPTW)** — Bandit-SISR / HGS large-scale heuristic routing (up to 30,000 stops) **and** Exact Branch-Price-and-Cut (Bidirectional Half-Way `Q/2` Bucket-Graph Pareto Labeling, Sparse Vertex-Local `lm-R1C` cuts, Dynamic `ng`-Set Augmentation, RCAF + A\* Route Enumeration → Set-Partitioning MILP, and concurrent `HGS ↔ BPC` triad).
4. **Constraint Programming & Scheduling (CP / FlatZinc / JSSP)** — Lazy-domain CDCL / Lazy Clause Generation (LCG) with Hall-interval `AllDifferent`, Time-Table + Energetic `Cumulative`, `Disjunctive`, `Circuit`, `Diffn`, `Regular` (DFA), `LexLessEq`, `CountEq`, embedded 512-row `LinearLpTheory`, Galloping Core-Guided Lower-Bound Certifier, and `wave_n6` 1M-operation scheduling.
5. **Continuous Nonlinear Programming (NLP & AC-OPF)** — Reverse-mode & compiled SIMD `TemplateBlock` 1st/2nd-order HVP automatic differentiation, 8-column register-tiled supernodal parallel-subtree $LDL^T$ Newton-KKT barrier solver, and Active-Set SQP crossover (solves 100k-variable AC-OPF in ~6.6 s).
6. **Global Nonconvex MINLP** — Factorable McCormick, Meyer–Floudas trilinear `x·y·z`, odd-cube `x³`, even-quartic `x⁴/x⁶`, fractional `x/y`, trig `sin/cos`, Shor SDP spectral cuts, perspective cones, Ryoo–Sahinidis zero-cost Marginal Reduced-Cost Range Reduction, Batched GPU `SpMM` OBBT, and deterministic parallel spatial Branch-and-Cut.
7. **Cross-Vendor GPU Acceleration (Optional)** — Isolated binary IPC accelerators (`edgesolver-cuda`, `edgesolver-wgpu`, `edgesolver-metal`) running fused HPR-LP 2.0 + Batched 64-LP `SpMM` with CPU bound evaluation and optional simplex crossover.

---

## Why EdgeSolver?

Use a single model interface for scheduling, routing and numerical optimization. The engines share model data, search infrastructure and parts of the LP relaxation code. Each has its own conditions for accepting a result.

```
                      ┌──────────────────────────────────────────┐
                      │   Frontends & Bindings                   │
                      │   .hxm · .mps · .lp · .nl · .fzn         │
                      │   Rust API · Python NumPy CSR · C-ABI    │
                      │   VS Code Language Server (--lsp)        │
                      └────────────────────┬─────────────────────┘
                                           ▼
  ┌────────────────────────────────────────────────────────────────────────────────┐
  │                       Shared Pure-Safe-Rust Core Kernel                        │
  │  ┌──────────────┐ ┌────────────────┐ ┌─────────────────┐ ┌──────────────────┐  │
  │  │ BoundBus 3.0 │ │ WatchedClauseDb│ │  4-Tier Warm LP │ │  TemplateBlock   │  │
  │  │ lock-free    │ │ 1-UIP Farkas   │ │  Dense / Sparse │ │  SIMD Jacobian & │  │
  │  │ primal/dual/ │ │ conflict DB    │ │  IPM / rPDHG    │ │  2nd-order HVP   │  │
  │  │ clause hub   │ │ (MILP & MINLP) │ │  + BasisState   │ │  (NLP & MINLP)   │  │
  │  └──────────────┘ └────────────────┘ └─────────────────┘ └──────────────────┘  │
  └───────┬────────────────────┬────────────────────┬────────────────────┬─────────┘
          ▼                    ▼                    ▼                    ▼
   ┌─────────────┐     ┌──────────────┐     ┌──────────────┐     ┌──────────────┐
   │  MILP B&C   │     │  Exact BPC & │     │  CDCL / LCG  │     │  Spatial     │
   │  Presolve   │◄───►│  HGS / SISR  │◄───►│  CP-SAT &    │◄───►│  MINLP &     │
   │  Cuts / IIS │     │  CVRP/VRPTW  │     │  Scheduling  │     │  IPOPT / SQP │
   │  VIPR Proof │     │  Bucket-Graph│     │  FlatZinc    │     │  AC-OPF      │
   └──────┬──────┘     └──────────────┘     └──────────────┘     └──────┬───────┘
          │                                                             │
          └──────────────────────► Optional GPU IPC ◄───────────────────┘
              edgesolver-cuda (NVIDIA FP64) · edgesolver-wgpu · edgesolver-metal
              (HPR-LP 2.0 + Batched SpMM OBBT / Strong Branching + CPU f64 Cert)
```

The LP bound evaluator encloses reduced costs and rounds sums downward. A numerical status still depends on parsing, presolve, relaxations and search. Use an independently checked proof for decisions requiring exact optimality. GPU status codes alone cannot certify infeasibility.

The [LP integrity and twelve-model MILP report](specs/70-integrity-and-bounds.md) includes the corrected source-to-proof checks, independent solution replay, per-instance comparisons with HiGHS and SCIP, and remaining bound regressions.


---

## Quick Start

### Prerequisites
- **Rust 1.88+** (edition 2024) — no external C/C++/Fortran libraries required.
- Optional: **Python 3.10+ & NumPy** for Python bindings, **NVIDIA CUDA Toolkit (`nvcc`)** for `edgesolver-cuda`, or **Vulkan/Metal/DX12** GPU for `edgesolver-wgpu`.

### Build & Run in 30 Seconds

```bash
git clone https://github.com/raphaelmansuy/edgesolver.git
cd edgesolver

# Build the pure safe Rust release binary
cargo build --locked --release

# Run the full verification suite (235+ unit, integration, and doc tests)
cargo test --locked --release

# Solve your first model (.hxm)
./target/release/edgesolver examples/packing.hxm inFileName=data/packing.txt
```

### Supported Input Formats & CLI Modes

```bash
edgesolver MODEL.hxm [inFileName=FILE] [solFileName=FILE] [name=VALUE ...] [hxTimeLimit=S] [hxNbThreads=N] [hxSeed=N]
edgesolver MODEL.mps [hxTimeLimit=S] [hxSeed=N] [--proof OUT.vipr] [--iis]
edgesolver MODEL.lp  [hxTimeLimit=S] [hxSeed=N]
edgesolver MODEL.nl  [hxTimeLimit=S] [hxSeed=N]
edgesolver MODEL.fzn [hxTimeLimit=S]
edgesolver pmedian GRAPH [--seed N] [--starts N]
edgesolver kmeans  CSV K [--seed N] [--starts N]
edgesolver --lsp
```

---

## Tutorials

### Tutorial 1: Modeling with `.hxm` (Expression DAG, Constraints & CLI)

EdgeSolver natively compiles and solves `.hxm` models (a clean expression-based modeling language supporting `bool`, `int`, `float`, `list`, `partition`, `interval`, and `set` decisions).

Create `knapsack.hxm`:

```text
function model() {
    weights = {2, 3, 4, 5, 7};
    values  = {6, 8, 9, 12, 16};

    take[i in 0..5] <- bool();

    constraint sum[i in 0..5](weights[i] * take[i]) <= 10;
    maximize   sum[i in 0..5](values[i] * take[i]);
}
```

Run it from the CLI:

```bash
./target/release/edgesolver knapsack.hxm
```

You can also try the built-in examples right away:

```bash
./target/release/edgesolver examples/tour.hxm hxSeed=7
./target/release/edgesolver examples/balance.hxm
./target/release/edgesolver examples/dispatch.hxm solFileName=dispatch.sol
./target/release/edgesolver examples/cumulative.hxm inFileName=data/packing.txt
./target/release/edgesolver kmeans data/iris.csv 3 --seed 0 --starts 12
./target/release/edgesolver pmedian data/graph.txt
```

---

### Tutorial 2: Solving MILPs (`.mps` / `.lp`), Exporting VIPR Proofs & Finding Minimal IIS

EdgeSolver parses standard **MPS** and **CPLEX LP** files directly, outputs JSON with numerical primal/dual bounds and feasibility residuals, and can emit independently verifiable **VIPR** Branch-and-Bound optimality certificates or compute **Minimal Irreducible Infeasible Subsets (IIS)** when a model is infeasible.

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
./target/release/edgesolver production.lp hxTimeLimit=5
```

#### 2. Export a Certified VIPR Proof (`.mps`)

```bash
./target/release/edgesolver my_problem.mps hxTimeLimit=10 --proof certificate.vipr
```

The default `vipr` feature uses pure Rust `num-bigint` and `num-rational` for export. Build with `--no-default-features` to omit these dependencies. The Rust method is now `cert.to_vipr_string(&lp) -> Result<String, String>`. Use `export_vipr(&lp, true)` when the parser negated a maximization objective.

`--proof` requires a new output path. It solves once and attempts a bounded branch replay with the remaining solve budget. Rational reconstruction and writing add time. The exporter checks a primal witness, every linear combination and the complementary splits. It returns an error for incomplete proofs, nonzero objective offsets or failed rational reconstruction. The proof describes the **parsed model** with each finite coefficient interpreted as its shortest round-trip decimal. Compare that model to the source independently. Check the file with [viprchk](https://github.com/scipopt/vipr).

An `Unbounded` result on the supported continuous LP path includes a feasible base point and an improving coordinate ray. General recession directions may remain unresolved. `Unknown` gives no feasible-solution guarantee. The C ABI uses status 4 for `Unbounded`.

The linear LP reader accepts an objective, linear rows, one bound per line, general and binary variables and a final `End`. Inline section bodies and separated signs are supported. Unsupported syntax, conflicting bounds and unfinished expressions are errors. For proof export, supply one term per variable per expression, no nonzero expression constants and decimal coefficients that survive shortest-decimal conversion. The proof JSON includes `vipr_columns` in certificate order.

For independent source verification, install highspy and viprchk. The following check compares the original model as read by HiGHS with all original VIPR sides, domains and objective, checks the solution and invokes viprchk. It prints SHA-256 digests of the three artifacts on success. Use it before accepting a proof. It requires both readers to agree under shortest-decimal semantics and rejects reader warnings. It cannot establish equivalence to unsupported file dialects or unrounded MPS numbers.

```sh
target/release/edgesolver input.lp --proof result.vipr > result.json
python3 scripts/check_vipr.py input.lp result.json result.vipr
```

#### 3. Diagnose an Infeasible Model with Minimal IIS (`--iis`)

When a customer model unexpectedly returns `Infeasible`, run `--iis` to look for conflicting rows and bounds. Check the returned conflict before relying on its minimality.

```bash
./target/release/edgesolver infeasible_model.mps --iis
```

---

### Tutorial 3: Native Python NumPy CSR Binding & Modeling SDK

EdgeSolver ships a native C-ABI library (`bindings/c-abi`) and Python package (`python/edgesolver`) that pass NumPy CSR pointers into Rust, which copies them into owned sparse model storage, alongside a high-level Pythonic modeling SDK (`python/edgesolver_sdk.py`) and Pyomo wrapper (`python/edgesolver_pyomo.py`).

#### Build the Native Shared Library

```bash
cargo build --locked --release --manifest-path bindings/c-abi/Cargo.toml
```

#### Zero-Copy NumPy CSR LP / MILP & IIS in Python

```python
import numpy as np
import edgesolver  # PYTHONPATH=python or `pip install -e python/`

# Solve: min -3 x0 - 2 x1  s.t.  x0 + x1 <= 4,  0 <= x0 <= 2,  0 <= x1 <= 3,  x integer
res = edgesolver.solve_csr(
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
iis = edgesolver.compute_iis_csr(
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
from python.edgesolver_sdk import EdgeModel

m = EdgeModel()
y = m.bool_var("open_plant")
x = m.float_var(0.0, 10.0, "production")
m.constraint(x <= 8.0 * y)
m.maximize(12.0 * x - x * x - 15.0 * y)

res = m.solve(time_limit=2)
print(res["status"], res["objective"], res["decisions"])
```

---

### Tutorial 4: Exact & Heuristic Vehicle Routing (CVRP) in Rust

EdgeSolver provides both ultra-fast **Bandit-SISR / HGS** routing heuristics and an **Exact Branch-Price-and-Cut** engine (`cvrp_bpc_exact_bound` / `cvrp_bpc_with_hgs_triad`) combining Bidirectional Half-Way `Q/2` Bucket-Graph Pareto Labeling, Sparse Vertex-Local `lm-R1C` cuts, Dynamic `ng`-Set Augmentation, and Route Enumeration → Set-Partitioning MILP.

```rust
use std::time::Duration;
use edgesolver::vrp_cg::cvrp_bpc_exact_bound;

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

EdgeSolver solves FlatZinc models directly from the CLI—including `alldifferent`, `cumulative`, `disjunctive`, `circuit`, `diffn`, `regular` (DFA), `lex_lesseq`, `count_eq`, and reified linear constraints—powered by a multi-threaded CDCL/LCG + Galloping Core-Guided LB + CP-LNS portfolio.

Create `shifts.fzn` (5-day shift schedule maximizing Night=2 shifts while forbidding consecutive Nights using a `fzn_regular` DFA automaton):

```fzn
var 1..2: d1; var 1..2: d2; var 1..2: d3; var 1..2: d4; var 1..2: d5;
var 5..10: total;

% DFA: state 1 = Day/start, state 2 = Night; forbid transition (state 2, symbol 2 -> 0)
constraint fzn_regular([d1, d2, d3, d4, d5], 2, 2, [1, 2, 1, 0], 1, {1, 2});
constraint int_lin_eq([1, 1, 1, 1, 1, -1], [d1, d2, d3, d4, d5, total], 0);

solve maximize total;
```

```bash
./target/release/edgesolver shifts.fzn hxTimeLimit=3
# Optimal total = 8  ([2, 1, 2, 1, 2])
```

Or construct a `CpModel` directly in Rust (`edgesolver::cdcl::solve_cp_portfolio`):

```rust
use std::time::Duration;
use edgesolver::{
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

EdgeSolver automatically lifts nonconvex algebraic models (bilinear `x·y`, trilinear `x·y·z`, powers `x², x³, x⁴, x⁶`, division `x/y`, `exp`, `log`, `sin`, `cos`) into convex relaxations with Ryoo–Sahinidis Marginal RC Tightening, Shor SDP spectral cuts, and deterministic parallel spatial Branch-and-Cut.

```rust
use std::{collections::BTreeMap, time::Duration};
use edgesolver::{Options, Status, hxm, solve};

fn main() -> edgesolver::Result<()> {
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
./target/release/edgesolver my_nlp.nl hxTimeLimit=10
```

---

### Tutorial 7: Cross-Vendor GPU Acceleration (WebGPU / Metal / NVIDIA CUDA) + Vertex Crossover

Root `edgesolver` stays 100% `#![forbid(unsafe_code)]` with zero GPU dependencies. Optional hardware accelerators live under `accelerators/` and connect automatically over raw binary IPC (`< 2 ms` serialization):

#### 1. Build an Accelerator for Your Hardware

```bash
# Cross-platform Vulkan / Metal / DX12 (macOS, Linux, Windows)
cargo build --locked --release --manifest-path accelerators/wgpu/Cargo.toml

# Native Apple Silicon Metal (macOS)
cargo build --locked --release --manifest-path accelerators/metal/Cargo.toml

# Native Linux NVIDIA CUDA FP64 (H100 / B200 / A100 / L40S)
make -C accelerators/cuda ARCH=sm_90
```

#### 2. Solve Large LPs on GPU (with Optional Exact `1e-12` Simplex Vertex Crossover)

```bash
# Run HPR-LP 2.0 on GPU + independent CPU f64 Neumaier-Shcherbina certification
EDGESOLVER_GPU=1 \
EDGESOLVER_GPU_BIN=./accelerators/wgpu/target/release/edgesolver-wgpu \
  ./target/release/edgesolver large_lp.mps hxTimeLimit=15

# Add EDGESOLVER_GPU_CROSSOVER=1 to request a simplex crossover attempt.
EDGESOLVER_GPU=1 EDGESOLVER_GPU_CROSSOVER=1 \
EDGESOLVER_GPU_BIN=./accelerators/wgpu/target/release/edgesolver-wgpu \
  ./target/release/edgesolver large_lp.mps hxTimeLimit=15
```

Setting `EDGESOLVER_GPU=1` also activates **Batched GPU `SpMM` Strong Branching** (`mip.rs`) and **Batched GPU `SpMM` Root OBBT** (`minlp.rs`) automatically.

---

### Tutorial 8: Embedding in Rust, C/C++, and VS Code LSP

#### Rust Crate (`Cargo.toml`)

```toml
[dependencies]
edgesolver = { git = "https://github.com/raphaelmansuy/edgesolver.git" }
```

```rust
use edgesolver::{hxm, solve, Status};

fn main() -> edgesolver::Result<()> {
    let source = "function model() { x <- int(1, 8); maximize x; }";
    let (model, options) = hxm::compile(source, &Default::default(), None)?;
    let sol = solve(&model, &options)?;
    assert_eq!(sol.status, Status::Optimal);
    assert_eq!(sol.objectives, [8.0]);
    Ok(())
}
```

EdgeSolver also supports **lazy-cut / user-cut callbacks** (`edgesolver::mip::solve_mip_with_callback`), **incremental LP bound/objective updates** (`with_updated_bounds`, `with_updated_objective`), and **template caching** (`hxm::Template::parse`) for batch solving.

#### Native C / C++ ABI (`bindings/c-abi`)

`libedgesolver_capi.{so,dylib,dll}` exports:
- `edgesolver_version()`
- `edgesolver_solve_csr_f64(...)` — native CSR LP/MILP solver
- `edgesolver_compute_iis_csr_json(...)` — native IIS conflict refiner
- `edgesolver_solve_hxm_json(...)` / `edgesolver_solve_mps_json(...)`
- `edgesolver_free_string(ptr)`

#### VS Code Language Server (`editors/vscode-hxm`)

EdgeSolver includes a built-in JSON-RPC 2.0 Language Server (`edgesolver --lsp`) providing live diagnostics, hover documentation, autocompletion, and document symbols for `.hxm` files. See [`editors/vscode-hxm/README.md`](editors/vscode-hxm/README.md) to install the companion VS Code extension.

---

## Benchmark evidence · December 2026

The [roadmap measurements](specs/55-measured-roadmap.md) compare native MILP, routing, scheduling and numerical changes with HiGHS, SCIP, CP-SAT, PyVRP and SLSQP. The [paired data and replay guide](specs/roadmap/) include regressions and verification limits.

The [baseline report](specs/53-first-principles-assessment.md) records the revision, CPU, time budgets, external references and six failures found during replay. The [follow-up](specs/54-result-integrity-and-frontier.md) separates corrected results from the original measurements. [Raw data and commands](specs/assessment/) support recalculation.

| Workload | Evidence and limits |
|---|---|
| Fixed-route job shops | Independent feasibility and makespan replay on 15 small and medium cases and 10 million-operation cases. Published large-instance comparisons use different hardware. |
| Routing | Seven Set X instances at three seeds. The comparison uses distance alone. Fleet-first models require a separate evaluation. |
| LP and MILP | 31 cached MIPLIB inputs plus their continuous relaxations. Two seconds per solve measures early progress. |
| CP, NLP, global MINLP and GPU | Regression cases exercise selected mechanisms. Broad competitive rankings remain unestablished. |

For HXM models with intervals and lists and no routes, an explicit time budget without an iteration cap now permits up to five million probes per second of budget, with a minimum of 100,000. Set `hxIterationLimit` to retain a specific work cap.

---

## Repository Layout

```text
edgesolver/
├── src/                      # Pure safe Rust (#![forbid(unsafe_code)]) core library & CLI
│   ├── ir.rs                 # Compact 1-byte OpCode DAG + TemplateBlock SIMD Jacobian & HVP
│   ├── hxm/                  # .hxm lexer, parser, compiler, template cache
│   ├── mps.rs, lp_fmt.rs, nl_fmt.rs, fzn_fmt.rs  # Standard file-format parsers
│   ├── lsp.rs                # JSON-RPC 2.0 Language Server (`edgesolver --lsp`)
│   └── search/               # Modular optimization engines:
│       ├── mip.rs            # Parallel Deterministic B&C, Symmetry, VIPR, Callbacks
│       ├── presolve.rs       # Presolve 5.5 (Probing, LinearSubst, Row Dominance, Cliques)
│       ├── cuts.rs           # GMI, c-MIR, Generalized Flow-Cover, (l,S) Lot-Sizing, RLT-1
│       ├── heuristics.rs     # RENS, Rothberg Crossover, CDCL↔MILP Feasibility
│       ├── sparse_simplex.rs # Hypersparse Forrest–Tomlin Dual/Primal Simplex + BFRT
│       ├── ipm.rs, crossover.rs, sparse_ldl.rs  # Supernodal LDL^T IPM + Vertex Crossover
│       ├── iis.rs            # Minimal IIS Conflict Refiner
│       ├── vrp.rs, vrp_cg.rs # Bandit-SISR / HGS + Exact Bucket-Graph BPC + lm-R1C + DNG
│       ├── cdcl.rs           # Lazy-Domain CDCL/LCG, LinearLpTheory, Galloping Core LB
│       ├── ipopt_nlp.rs, nlp.rs, minlp.rs  # Supernodal KKT NLP, SQP, Global Spatial MINLP
│       ├── clauses.rs, bound_bus.rs, gpu.rs # Shared WatchedClauseDb, BoundBus 3.0, GPU IPC
├── bindings/c-abi/           # Native C-ABI shared library (`edgesolver-capi`)
├── python/                   # Zero-copy NumPy CSR package (`edgesolver`) + Modeling/Pyomo SDK
├── accelerators/
│   ├── wgpu/                 # Cross-platform Vulkan/Metal/DX12 WebGPU HPR-LP + Batched SpMM
│   ├── metal/                # Native Apple Silicon Metal shaders & runner
│   └── cuda/                 # Native Linux NVIDIA CUDA FP64 HPR-LP 2.0 + Batched SpMM
├── editors/vscode-hxm/       # VS Code syntax highlighting & LSP client extension
├── examples/                 # Runnable .hxm and Rust examples
├── tests/                    # 235+ unit, integration, soundness, and regression tests
├── scripts/                  # Benchmark harnesses, vendor quality gate, Modal H100 runner
└── specs/                    # Full architecture blueprints & verified phase-by-phase results
```

---

## Development & Quality Gate

Every change is verified against a strict zero-warning, zero-unsound gate:

```bash
# Formatting & Clippy across all Rust crates
cargo fmt --check
cargo fmt --check --manifest-path bindings/c-abi/Cargo.toml
cargo fmt --check --manifest-path accelerators/wgpu/Cargo.toml

cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --manifest-path bindings/c-abi/Cargo.toml --all-targets -- -D warnings
cargo clippy --locked --manifest-path accelerators/wgpu/Cargo.toml --all-targets -- -D warnings

# Full release test suite (235+ tests) & 33-case reference quality gate
cargo test --locked --release
cargo build --locked --release
python3 scripts/vendor.py --check-quality
```

---

## Community, Contributing & Citation

- **Questions & Modeling Discussions:** [GitHub Discussions](https://github.com/raphaelmansuy/edgesolver/discussions)
- **Bug Reports & Benchmark Gaps:** [GitHub Issues](https://github.com/raphaelmansuy/edgesolver/issues)
- **Contributing Guidelines:** [`CONTRIBUTING.md`](CONTRIBUTING.md) · [`CODE_OF_CONDUCT.md`](CODE_OF_CONDUCT.md) · [`SECURITY.md`](SECURITY.md)
- **Citing EdgeSolver:** Click **"Cite this repository"** in the GitHub sidebar or use [`CITATION.cff`](CITATION.cff):

```bibtex
@software{mansuy2026edgesolver,
  author  = {Mansuy, Raphael},
  title   = {EdgeSolver: A Multi-Paradigm CPU+GPU Mathematical Optimization Engine in Pure Safe Rust},
  version = {0.2.0},
  year    = {2026},
  url     = {https://github.com/raphaelmansuy/edgesolver},
  license = {AGPL-3.0-or-later}
}
```

---

## License

EdgeSolver is **dual-licensed** under:

1. **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)** — see [`LICENSE`](LICENSE) for the complete verbatim text. You are free to use, study, modify, and redistribute EdgeSolver for open-source projects, academic research, evaluation, and AGPL-compatible network services.
2. **Commercial License** — available for organizations embedding or hosting EdgeSolver inside proprietary, closed-source products or commercial cloud/SaaS platforms without AGPL-3.0 source-disclosure obligations.

See [`LICENSING.md`](LICENSING.md) for full open-source vs. commercial licensing details and contact information.
