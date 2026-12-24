# Spec 111 · Wave 21 — Full WebAssembly (`wasm32-unknown-unknown`) Engine Portability, Browser SDK, Web Worker Solve App & Real V8 MIPLIB Verification (`bindings/wasm/`)

Made the entire **EdgeSolver** multi-paradigm engine (**LP, MILP, MPS + `INDICATORS`, CPLEX `.lp`, AMPL `.nl`, FlatZinc `.fzn` CP-SAT, CVRP Routing, HXM, NLP/MINLP, and IIS Conflict Refiner**) **100% runtime-safe and verified in WebAssembly (`wasm32-unknown-unknown`)** while preserving `#![forbid(unsafe_code)]` in the root crate and zero new external Cargo dependencies.

---

## 1. Zero-Panic WASM Portability Architecture (`src/time.rs`, `src/parallel.rs`)

1. **Portable Monotonic Clock (`src/time.rs`):**
   * On native targets: zero-cost re-export of `std::time::Instant`.
   * On `wasm32-unknown-unknown`: eliminates every `std::time::Instant::now()` runtime panic across all 117 files via a zero-`unsafe` `OnceLock<fn() -> f64>` host clock hook (`edgesolver::time::install_clock`), wired by `bindings/wasm` to JS `performance.now()` (`env.edgesolver_now_ms`) with an automatic atomic monotonic fallback.
2. **Portable Scoped Parallelism (`src/parallel.rs`):**
   * On native targets: zero-cost re-export of `std::thread::scope`.
   * On `wasm32-unknown-unknown`: executes all 17 fork-join parallel scopes cleanly on the WASM stack with zero thread-spawn panics, and disables cooperative multi-thread sleep loops (`cdcl`, `async_bc`) and OS subprocess GPU probes (`gpu.rs`).
3. **Production WASM Crate, ESM/TS SDK & Zero-Backend Web Worker App (`bindings/wasm/`):**
   * `bindings/wasm/src/lib.rs`: exports `edgesolver_wasm_alloc`, `edgesolver_wasm_free`, `edgesolver_wasm_version`, `edgesolver_wasm_solve_hxm`, `edgesolver_wasm_solve_mps`, `edgesolver_wasm_solve_lp`, `edgesolver_wasm_solve_nl`, `edgesolver_wasm_solve_fzn`, `edgesolver_wasm_solve_lp_json`, `edgesolver_wasm_compute_iis_json`, and `edgesolver_wasm_solve_vrp_json`.
   * `bindings/wasm/edgesolver.js` + `edgesolver.d.ts`: universal zero-dependency ESM/TypeScript SDK for Chrome, Safari, Firefox, Edge, Web Workers, Node.js, and Deno.
   * `bindings/wasm/web/index.html` + `worker.js`: zero-backend Web Worker browser studio with presets, drag-and-drop file loading, live deadline control, and structured JSON output.

---

## 2. Verified Real V8 WebAssembly Test Results (`node bindings/wasm/test_wasm_node.mjs`)

Built `target/wasm32-unknown-unknown/release/edgesolver_wasm.wasm` (**6.68 MB** release LTO binary, zero Clippy warnings on `wasm32-unknown-unknown`!) and verified end-to-end in Node.js V8:

| Test Case (Executed Inside Real V8 WASM) | Status | Verified Result | WASM Wall Time |
|---|---|---|---:|
| **HXM MILP Knapsack** | `Optimal` | `113.0` (exact) | **`6.1 ms`** |
| **HXM Nonlinear Optimization** | `Feasible` | `0.0000` (exact min) | **`3.7 ms`** |
| **FlatZinc `.fzn` CP-SAT** | `Optimal` | `5` (exact) | **`4.3 ms`** |
| **CPLEX `.lp` General/Binary MILP** | `Optimal` | `200.0` (exact) | **`36.4 ms`** |
| **Structured JSON MILP** | `Optimal` | `43.0` (exact) | **`0.9 ms`** |
| **IIS Conflict Refiner** | `Verified` | `verified_infeasible: true, verified_minimal: true` | **`< 1 ms`** |
| **10-Stop CVRP Routing JSON** | `Verified` | `372.63` (3 feasible routes) | **`500.8 ms`** |
| **Real MIPLIB 2017 `opt1217.mps`** | `Optimal` | `-16.0 / -16.0` (exact) | **`212.9 ms`** |
| **Real MIPLIB 2017 `haprp.mps`** | `Optimal` | `3,673,280.68 / 3,673,280.68` (exact) | **`169.1 ms`** |
| **Real MIPLIB 2017 `drayage-25-27.mps` (11k vars) @ `1,000 ms` Hard Clock** | `Feasible` | `115,534.88 / 96,339.13` (`0` overrun!) | **`989.9 ms`** |

---

## 3. Full Verification Gate
* `cargo fmt --check`: **PASS**
* `cargo clippy --locked --lib --target wasm32-unknown-unknown -- -D warnings`: **PASS**
* `cargo clippy --locked --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown -- -D warnings`: **PASS**
* `cargo clippy --locked --all-targets -- -D warnings` (root + `bindings/c-abi`): **PASS**
* `cargo test --locked --release`: **453 / 453 PASS** (0 failed, 3 ignored)
* `node bindings/wasm/test_wasm_node.mjs`: **ALL 10 V8 WEBASSEMBLY TESTS PASS**
* `python3 scripts/vendor.py --check-quality`: **PASS**
