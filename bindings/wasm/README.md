# Kortral WebAssembly (`wasm32-unknown-unknown`) & Browser Web Studio

Run the full **Kortral** multi-paradigm optimization engine (**LP, MILP, MPS + `INDICATORS`, CPLEX `.lp`, AMPL `.nl`, FlatZinc `.fzn` CP-SAT, CVRP Routing, HXM, NLP/MINLP, and Minimal IIS Conflict Refiner**) **100% locally inside any web browser** with zero backend server, zero external JS dependencies, and exact millisecond hard deadlines wired to `performance.now()`.

- **Binary size:** `6.67 MB` release LTO (`~2.24 MB` gzipped)
- **Root safety:** `kortral` core remains 100% `#![forbid(unsafe_code)]`; `src/time.rs` & `src/parallel.rs` eliminate all `std::time::Instant` and `std::thread::scope` WASM panics.
- **Browser threading:** Ships with a ready-to-use Web Worker (`web/worker.js`) so heavy solves never block the UI thread.

---

## 1. Build `kortral_wasm.wasm`

```bash
rustup target add wasm32-unknown-unknown
cargo build --locked --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/kortral_wasm.wasm bindings/wasm/web/
```

## 2. Run Automated Node.js V8 WebAssembly Test Suite

```bash
node bindings/wasm/test_wasm_node.mjs target/wasm32-unknown-unknown/release/kortral_wasm.wasm
```

Verified end-to-end inside Node.js V8:
- HXM MILP Knapsack (`Optimal`, `6.3 ms`), HXM Nonlinear (`3.8 ms`), FlatZinc `.fzn` CP-SAT (`Optimal`, `4.2 ms`)
- CPLEX `.lp` General/Binary MILP (`Optimal`, `36.8 ms`), Structured JSON MILP (`Optimal`, `0.9 ms`), Minimal IIS (`verified_minimal: true`)
- 10-Stop CVRP Routing (`verified: true`, `500.8 ms`)
- Real MIPLIB 2017 `opt1217.mps` (`Optimal -16/-16`, `256.8 ms`), `haprp.mps` (`Optimal 3,673,280.68`, `176.8 ms`)
- Real MIPLIB 2017 `drayage-25-27.mps` (11k vars) @ `1,000 ms` hard `performance.now()` clock (`990.0 ms`, `0` overrun)

## 3. Launch the Zero-Backend Browser Web Solve Studio

```bash
python3 -m http.server 8080 --directory bindings/wasm
# Open http://localhost:8080/web/ in Chrome, Safari, Firefox, or Edge
```

Features drag-and-drop `.mps`, `.lp`, `.hxm`, `.fzn`, and `.json` file loading (all data stays strictly in your browser), built-in presets, live millisecond time-limit control, and structured JSON inspection.

---

## 4. ES Module / TypeScript API (`kortral.js` + `kortral.d.ts`)

```js
import { Kortral } from "./kortral.js";

const solver = await Kortral.load("./kortral_wasm.wasm");

// 1. Solve CPLEX .lp
const lpRes = solver.solveLp(`
Maximize
 obj: 40 x1 + 55 x2
Subject To
 c1: 2 x1 + 3 x2 <= 11
General
 x1 x2
End`, { timeLimitMs: 2000, seed: 0 });

// 2. Solve Structured JSON MILP (no text formatting required)
const jsonRes = solver.solveModel({
  maximize: true,
  names: ["a", "b"],
  c: [12, 18],
  lx: [0, 0],
  ux: [1, 1],
  is_int: [true, true],
  lc: [-1e30],
  uc: [7],
  triplets: [[0, 0, 3], [0, 1, 4]],
}, { timeLimitMs: 2000 });

// 3. Solve CVRP Routing JSON
const vrpRes = solver.solveVrp({
  capacity: 30,
  coords: [[50, 50], [20, 75], [80, 80], [22, 25]],
  demands: [8, 10, 9],
}, { timeLimitMs: 500 });
```

### Complete Method Surface
| Method | Description |
|---|---|
| `Kortral.load(source)` | Load from URL, `Response` (streaming), `ArrayBuffer`, `Uint8Array`, or `WebAssembly.Module` |
| `version()` | Returns `{ name: "kortral", version, target, formats }` |
| `solveHxm(source, opts)` | Compile and solve `.hxm` (MILP, VRP, JSP, NLP, Global MINLP) |
| `solveMps(mpsText, opts)` | Solve standard industrial `.mps` including `INDICATORS` |
| `solveLp(lpText, opts)` | Solve CPLEX `.lp` format |
| `solveNl(nlText, opts)` | Solve AMPL `.nl` format |
| `solveFzn(fznText, opts)` | Solve FlatZinc `.fzn` CP-SAT models |
| `solveModel(json, opts)` | Solve structured JSON LP/MILP directly |
| `computeIis(json, opts)` | Compute Minimal Irreducible Inconsistent Subsystem (IIS) |
| `solveVrp(json, opts)` | Solve Capacitated Vehicle Routing Problem (CVRP) |
