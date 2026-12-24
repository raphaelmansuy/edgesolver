# EdgeSolver WebAssembly (`wasm32-unknown-unknown`) & Browser Web App

Run the full **EdgeSolver** multi-paradigm optimization engine (**LP, MILP, MPS + `INDICATORS`, CPLEX `.lp`, AMPL `.nl`, FlatZinc `.fzn`, CVRP Routing, HXM, NLP/MINLP, and IIS Conflict Refiner**) **100% locally inside any web browser** with zero backend server and exact millisecond hard deadlines (`performance.now()`).

## Build `edgesolver_wasm.wasm`

```bash
rustup target add wasm32-unknown-unknown
cargo build --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown --release
cp target/wasm32-unknown-unknown/release/edgesolver_wasm.wasm bindings/wasm/web/
```

## Run Automated Node.js V8 WebAssembly Test Suite

```bash
node bindings/wasm/test_wasm_node.mjs target/wasm32-unknown-unknown/release/edgesolver_wasm.wasm
```

## Launch the Zero-Backend Browser Web Solve App

```bash
python3 -m http.server 8080 --directory bindings/wasm
# Open http://localhost:8080/web/ in Chrome, Safari, Firefox, or Edge
```

## Browser / Node.js ES Module Usage

```js
import { EdgeSolver } from "./edgesolver.js";

const solver = await EdgeSolver.load("./edgesolver_wasm.wasm");
const res = solver.solveLp(`
Maximize
 obj: 40 x1 + 55 x2
Subject To
 c1: 2 x1 + 3 x2 <= 11
General
 x1 x2
End`, { timeLimitMs: 2000 });
console.log(res);
```
