# Tutorials

[Documentation index](README.md) · [Business problems in plain English](business-problems.md) · [Play them in your browser](https://raphaelmansuy.github.io/kortral/)

Eleven short tutorials for developers. If you are new to optimisation, start with [Learn to model](https://raphaelmansuy.github.io/kortral/learn/), which takes one small example from story to answer.

Build Kortral first (`cargo build --locked --release`), then run the commands from the repository root.

## Command overview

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

## 1. Write a model in HXM

HXM is a small language for models. It suits problems with formulas, lists and repeated rules. This example packs a bag: choose the items with the most value, but carry at most 10 kilos.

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

Run it:

```bash
./target/release/kortral knapsack.hxm
```

The repository has more examples:

```bash
./target/release/kortral examples/tour.hxm hxSeed=7
./target/release/kortral examples/balance.hxm
./target/release/kortral examples/dispatch.hxm solFileName=dispatch.sol
./target/release/kortral examples/cumulative.hxm inFileName=data/packing.txt
./target/release/kortral kmeans data/iris.csv 3 --seed 0 --starts 12
./target/release/kortral pmedian data/graph.txt
```

---

## 2. Solve LP and MPS files, get a proof, find a conflict

LP and MPS are common file formats for linear and whole-number models. Most planning tools can export one of them.

### Solve an LP file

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

### Get a proof file

```bash
./target/release/kortral my_problem.mps hxTimeLimit=10 --proof certificate.vipr
```

The file uses the public VIPR format. Check it with [viprchk](https://github.com/scipopt/vipr), a program written by others. The script below also compares the proof with your original model. Kortral cannot always finish a proof in time, and it tells you when it cannot.

```bash
./target/release/kortral input.lp --proof result.vipr > result.json
python3 scripts/check_vipr.py input.lp result.json result.vipr
```

### Find out why a model is impossible

```bash
./target/release/kortral infeasible_model.mps --iis
```

---

## 3. Use Python

There are three ways. The **modelling SDK** reads like algebra and is the best place to start. The **NumPy interface** is for large tables of numbers. The **Pyomo wrapper** (`python/kortral_pyomo.py`) is for models you already have in Pyomo.

### Build the library

```bash
cargo build --locked --release --manifest-path bindings/c-abi/Cargo.toml
```

### NumPy interface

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

### Modelling SDK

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

## 4. Prove the best routes, in Rust

`kortral --solve-vrp` finds good routes fast but gives no proof. For small to medium maps, the Rust library has a second engine that proves how short the routes can be. It takes a table of distances in whole numbers. The depot is the last row and column.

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

## 5. Schedules and rosters with FlatZinc

FlatZinc has ready-made rules for order and time: all different, one at a time, limited capacity, allowed patterns. The [MiniZinc](https://www.minizinc.org) tools can produce it from a more readable language. This example plans five days and never puts two night shifts in a row (1 is day, 2 is night):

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

You can also build such a model directly in Rust:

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

## 6. Models with curves

When two decisions are multiplied, or one has a power, a root or a sine, the goal has hills and valleys. Kortral can search all of them and prove which is the best:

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

Large curved models often come as `.nl` files from AMPL or Pyomo. Kortral reads them directly:

```bash
./target/release/kortral my_nlp.nl hxTimeLimit=10
```

---

## 7. Use a graphics card

Graphics cards help only with very large linear models. The support lives in separate programs, so the main program stays small and safe. Build the one for your card:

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

With `KORTRAL_GPU=1`, Kortral also uses the card for some steps inside whole-number and curved models.

---

## 8. Use Kortral from Rust, C or your editor

### Rust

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

For advanced use there are callbacks that add rules during the search (`kortral::mip::solve_mip_with_callback`), quick changes to limits and goals (`with_updated_bounds`, `with_updated_objective`), and reuse of a parsed model (`hxm::Template::parse`).

### C and C++

The library `libkortral_capi` offers `kortral_version`, `kortral_solve_csr_f64`, `kortral_solve_lp_duals_csr_f64`, `kortral_compute_iis_csr_json`, `kortral_solve_hxm_json`, `kortral_solve_mps_json` and `kortral_free_string`.

### Editors

`kortral --lsp` shows mistakes, help and suggestions while you write `.hxm` files, in any editor that supports language servers. See the [editor guide](../editors/vscode-hxm/README.md).

---

## 9. Run in a web page

The browser version needs two files: [`kortral.js`](../bindings/wasm/kortral.js) and the compiled `.wasm` file, about 2.3 MB when compressed. There are [types for TypeScript](../bindings/wasm/kortral.d.ts).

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

The [WebAssembly guide](../bindings/wasm/README.md) lists all functions and shows how to keep the page responsive.

---

## 10. Check the mathematics with Lean 4

Kortral relies on many small theorems, for example that a simplification never removes the best plan. The most important ones are proven in Lean 4, a language in which a computer checks every step. With [Lean](https://lean-lang.org) installed:

```bash
cd formal/kortralcert
lake build
```

If this finishes without an error, all proofs are correct. They cover the mathematics, not the Rust code. [This article](articles/lean4-formally-verified-optimization-kortral.md) explains the difference, and how to get a checkable proof for one answer.

---

## 11. Connect an AI agent

`kortral --mcp` starts a server that AI assistants can use, and `kortral --solve-json` does the same job in any script. Save this as `joiner.json`:

```json
{
  "variables": [
    { "name": "tables", "lb": 0, "ub": 40 },
    { "name": "chairs", "lb": 0 }
  ],
  "constraints": [
    { "name": "work", "terms": { "tables": 2, "chairs": 1 }, "sense": "<=", "rhs": 100 },
    { "name": "wood", "terms": { "tables": 1, "chairs": 1 }, "sense": "<=", "rhs": 80 }
  ],
  "objective": { "sense": "max", "terms": { "tables": 40, "chairs": 30 } }
}
```

With `--duals`, Kortral also tells you what one more hour and one more plank would be worth:

```bash
./target/release/kortral --solve-json joiner.json --duals
# shadow_prices: work 10, wood 20
```

The [AI agent guide](ai-agents.md) has the settings for each assistant, safe instructions and a Python example.
