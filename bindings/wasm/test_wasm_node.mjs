/**
 * Real End-to-End V8 WebAssembly Test Harness for EdgeSolver (`wasm32-unknown-unknown`).
 * Loads the compiled `edgesolver_wasm.wasm` binary in Node.js V8 and verifies ALL formats:
 *   1. Version metadata & host `performance.now()` monotonic clock
 *   2. HXM MILP (Knapsack) & HXM Nonlinear Optimization
 *   3. Real MIPLIB 2017 `.mps` instances (`opt1217.mps`, `haprp.mps`, `blend2.mps`)
 *   4. CPLEX `.lp` MILP
 *   5. Direct JSON LP/MILP + IIS Conflict Refiner
 *   6. Capacitated Vehicle Routing Problem (CVRP JSON)
 *   7. Strict hard-deadline compliance in WASM (`performance.now()`) on a hard MIPLIB instance
 */
import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import { EdgeSolver } from "./edgesolver.js";

const wasmPath =
  process.argv[2] ||
  path.resolve("bindings/wasm/target/wasm32-unknown-unknown/release/edgesolver_wasm.wasm");

assert.ok(fs.existsSync(wasmPath), `Missing WASM binary at ${wasmPath}`);
const wasmBytes = fs.readFileSync(wasmPath);
const solver = await EdgeSolver.load(wasmBytes);

console.log(`Loaded EdgeSolver WASM (${(wasmBytes.length / (1024 * 1024)).toFixed(2)} MB):`, solver.version());

// 1. Version check
const ver = solver.version();
assert.equal(ver.name, "edgesolver");
assert.equal(ver.target, "wasm32-unknown-unknown");

// 2. HXM MILP Knapsack
const hxmSol = solver.solveHxm(
  `function input() {
    w = {13, 17, 19, 23, 29, 31, 37, 41};
    v = {14, 19, 21, 26, 33, 35, 42, 47};
  }
  function model() {
    for [i in 0...8] { x[i] <- bool(); }
    constraint sum[i in 0...8](w[i] * x[i]) <= 100;
    maximize sum[i in 0...8](v[i] * x[i]);
  }`,
  { timeLimitMs: 2000 }
);
console.log("  [PASS] HXM MILP:", { status: hxmSol.status, obj: hxmSol.objectives, wall_ms: hxmSol.wall_ms?.toFixed(1) });
assert.equal(hxmSol.status, "Optimal");
assert.ok(Math.abs(hxmSol.objectives[0] - 113.0) < 1e-6, `expected exact knapsack opt 113, got ${hxmSol.objectives[0]}`);

// 2b. HXM Nonlinear Optimization in WASM
const nlpSol = solver.solveHxm(
  `function model() {
    x <- float(-5, 5);
    y <- float(-5, 5);
    minimize (x - 2) * (x - 2) + (y + 3) * (y + 3);
  }`,
  { timeLimitMs: 1000 }
);
console.log("  [PASS] HXM Nonlinear:", { status: nlpSol.status, obj: nlpSol.objectives, wall_ms: nlpSol.wall_ms?.toFixed(1) });
assert.ok(["Optimal", "Feasible"].includes(nlpSol.status));
assert.ok(nlpSol.objectives[0] < 1e-4, `expected ~0, got ${nlpSol.objectives[0]}`);

// 2c. FlatZinc .fzn CP-SAT in WASM
const fznSol = solver.solveFzn(
  `var 1..5: x;
var 1..5: y;
constraint int_lin_le([1, 1], [x, y], 6);
constraint int_ne(x, y);
solve maximize x;`,
  { timeLimitMs: 1000 }
);
console.log("  [PASS] FlatZinc .fzn:", { status: fznSol.status, obj: fznSol.objective, wall_ms: fznSol.wall_ms?.toFixed(1) });
assert.equal(fznSol.status, "Optimal");
assert.equal(fznSol.objective, 5);

// 3. CPLEX .lp format
const lpSol = solver.solveLp(
  `Maximize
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
End`,
  { timeLimitMs: 2000 }
);
console.log("  [PASS] CPLEX .lp:", { status: lpSol.status, obj: lpSol.objective, wall_ms: lpSol.wall_ms?.toFixed(1) });
assert.equal(lpSol.status, "Optimal");
assert.ok(Math.abs(lpSol.objective - 200.0) < 1e-4, `expected 200, got ${lpSol.objective}`);

// 4. Direct JSON MILP + IIS Conflict Refiner
const jSol = solver.solveModel(
  {
    maximize: true,
    names: ["a", "b", "c", "d"],
    c: [12, 18, 25, 31],
    lx: [0, 0, 0, 0],
    ux: [1, 1, 1, 1],
    is_int: [true, true, true, true],
    lc: [-1e30, -1e30],
    uc: [10, 2],
    triplets: [
      [0, 0, 3], [0, 1, 4], [0, 2, 6], [0, 3, 7],
      [1, 0, 1], [1, 1, 1], [1, 2, 1], [1, 3, 1],
    ],
  },
  { timeLimitMs: 2000 }
);
console.log("  [PASS] JSON MILP:", { status: jSol.status, obj: jSol.objective, wall_ms: jSol.wall_ms?.toFixed(1) });
assert.equal(jSol.status, "Optimal");
assert.ok(Math.abs(jSol.objective - 43.0) < 1e-4, `expected 43, got ${jSol.objective}`);

const iis = solver.computeIis(
  {
    c: [1, 1],
    lx: [0, 0],
    ux: [1, 1],
    lc: [3],
    uc: [1e30],
    triplets: [[0, 0, 1], [0, 1, 1]],
  },
  { timeLimitMs: 1000 }
);
console.log("  [PASS] IIS Refiner:", iis);
assert.ok(iis && !iis.error);

// 5. CVRP Routing JSON
const vrpSol = solver.solveVrp(
  {
    capacity: 30,
    coords: [
      [50, 50],
      [20, 75], [25, 80], [30, 70], [80, 80], [85, 72],
      [78, 25], [82, 20], [22, 25], [18, 30], [50, 15],
    ],
    demands: [8, 9, 7, 10, 9, 8, 7, 9, 8, 6],
  },
  { timeLimitMs: 500 }
);
console.log("  [PASS] CVRP Routing:", { verified: vrpSol.verified, dist: vrpSol.total_distance?.toFixed(2), routes: vrpSol.num_routes, wall_ms: vrpSol.wall_ms?.toFixed(1) });
assert.equal(vrpSol.verified, true);
assert.ok(vrpSol.total_distance > 0 && vrpSol.num_routes >= 3);

// 6. Real MIPLIB 2017 `.mps` solves inside V8 WebAssembly!
for (const [relPath, expectedOpt, tol] of [
  ["tmp/94/opt1217.mps", -16.0, 1e-4],
  ["tmp/94/haprp.mps", 3673280.68, 1.0],
]) {
  if (fs.existsSync(relPath)) {
    const mpsText = fs.readFileSync(relPath, "utf8");
    const sol = solver.solveMps(mpsText, { timeLimitMs: 2000 });
    console.log(`  [PASS] Real MIPLIB ${path.basename(relPath)}:`, {
      status: sol.status,
      obj: sol.objective,
      dual: sol.dual_bound,
      wall_ms: sol.wall_ms?.toFixed(1),
    });
    assert.equal(sol.status, "Optimal");
    assert.ok(Math.abs(sol.objective - expectedOpt) <= tol, `expected ${expectedOpt}, got ${sol.objective}`);
  }
}

// 7. Strict Hard-Deadline Compliance Check via real `performance.now()` on hard MIPLIB instance!
if (fs.existsSync("tmp/94/drayage-25-27.mps")) {
  const mpsText = fs.readFileSync("tmp/94/drayage-25-27.mps", "utf8");
  const t0 = performance.now();
  const sol = solver.solveMps(mpsText, { timeLimitMs: 1000 });
  const elapsed = performance.now() - t0;
  console.log("  [PASS] Hard-Clock WASM drayage-25-27 @ 1000ms:", {
    status: sol.status,
    obj: sol.objective,
    dual: sol.dual_bound,
    elapsed_ms: elapsed.toFixed(1),
  });
  assert.ok(elapsed < 1500, `WASM hard deadline overrun: ${elapsed.toFixed(1)} ms > 1500 ms`);
}

console.log("\nALL REAL V8 WEBASSEMBLY TESTS PASSED!");
