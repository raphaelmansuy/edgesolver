# Kortral in the browser

[Documentation index](../../docs/README.md) · [See it in action](https://raphaelmansuy.github.io/kortral/) · [Try the Studio](https://raphaelmansuy.github.io/kortral/studio/)

Kortral compiles to WebAssembly, a format that every modern browser can run. The visitor downloads about 2.3 MB once (compressed). After that, everything is solved on their own device. You need no server, and no data leaves the page. It also runs in Node.js and Deno.

## 1. Build it

You need [Rust](https://rustup.rs) 1.88 or newer. Run this in the main folder of the repository:

```bash
rustup target add wasm32-unknown-unknown
cargo build --locked --release --manifest-path bindings/wasm/Cargo.toml --target wasm32-unknown-unknown
```

Copy two files to your website:

```bash
cp bindings/wasm/kortral.js my-site/
cp target/wasm32-unknown-unknown/release/kortral_wasm.wasm my-site/
```

The second file is about 7 MB. Let your web server compress it, or see [Make the download small](#make-the-download-small).

## 2. Solve something

```js
import { Kortral } from "./kortral.js";

const solver = await Kortral.load("./kortral_wasm.wasm");

const answer = solver.solveLp(`
Maximize
 profit: 40 tables + 30 chairs
Subject To
 work: 2 tables + chairs <= 100
 wood: tables + chairs <= 80
General
 tables chairs
End`, { timeLimitMs: 2000 });

console.log(answer.status);     // "Optimal"
console.log(answer.decisions);  // { tables: 20, chairs: 60 }
```

Always check `status` before you use the plan. `Optimal` is proven, `Feasible` is a good plan without proof, and anything else is not a plan.

## 3. Keep the page responsive

Solving blocks the page until it is done. For anything longer than a blink, run Kortral in a web worker, a second thread of the browser. Two are ready to copy:

- [`web/worker.js`](web/worker.js) is the shortest version.
- [`site/src/js/worker.js`](../../site/src/js/worker.js) and [`solver.js`](../../site/src/js/solver.js) also handle errors, a stop button and a compressed download.

The browser version uses one thread. Large models take longer than on the command line.

## All functions

| Function | Takes | Solves |
|---|---|---|
| `Kortral.load(source)` | An address, a response, bytes or a compiled module | Loads the solver. Call it once. |
| `solveLp(text, options)` | An LP file | Linear and whole-number models |
| `solveMps(text, options)` | An MPS file | The same, in the format most tools export |
| `solveModel(json, options)` | A table of numbers | The same, from your own program |
| `solveVrp(json, options)` | Places, loads and capacity | Delivery routes, without proof |
| `solveFzn(text, options)` | A FlatZinc file | Schedules and rosters |
| `solveHxm(text, options)` | An HXM model | Formulas and curves |
| `solveNl(text, options)` | An NL file | Curved models from AMPL or Pyomo |
| `computeIis(json, options)` | The same table as `solveModel` | Finds the rules that clash |
| `version()` | | Name, version and formats |

**Options:** `timeLimitMs` (default 2,000), `seed` (default 0), and for `solveHxm` also `inputData`. `solveFzn`, `solveVrp` and `computeIis` use only the time limit.

If a model cannot be read, the result has an `error` field with a message. The function does not throw.

The types for TypeScript are in [`kortral.d.ts`](kortral.d.ts).

### The JSON for `solveModel` and `computeIis`

This is the joiner's model again, as numbers. It is more compact than [the named JSON](../../skills/kortral/references/schemas.md) of the command line.

```js
solver.solveModel({
  maximize: true,
  names: ["tables", "chairs"],
  c: [40, 30],            // the goal
  lx: [0, 0],             // lowest values
  ux: [40, 80],           // highest values
  is_int: [true, true],   // whole numbers only
  lc: [-1e30, -1e30],     // lowest total of each rule (none)
  uc: [100, 80],          // highest total of each rule
  triplets: [             // [rule, variable, number], counted from 0
    [0, 0, 2], [0, 1, 1],
    [1, 0, 1], [1, 1, 1],
  ],
});
```

`solveModel` returns `status`, `objective`, `dual_bound`, `violation`, `x` (values in order) and `values` (values by name).

`computeIis` returns `rows`, `lower_bounds` and `upper_bounds`: the numbers of the rules and limits that clash, counted from 0. If nothing clashes, it returns `{ "status": "NoIisFound" }`.

### The JSON for `solveVrp`

```js
solver.solveVrp({
  capacity: 20,
  coords: [[50, 50], [45, 80], [55, 82]],  // the depot first, then the customers
  demands: [8, 9],                          // one for each customer
}, { timeLimitMs: 300 });
```

It returns `routes` (customer 1 is the first after the depot), `total_distance`, `num_routes` and `verified`. `verified` means that every customer is served and no vehicle is overloaded. It does not mean that no shorter routes exist.

## Make the download small

GitHub Pages and many other hosts may not compress `.wasm` files. You can do it yourself:

```bash
gzip -9 -k kortral_wasm.wasm
```

Then unpack it in the browser:

```js
const packed = await fetch("./kortral_wasm.wasm.gz");
const stream = packed.body.pipeThrough(new DecompressionStream("gzip"));
const solver = await Kortral.load(await new Response(stream).arrayBuffer());
```

## Test it

```bash
node bindings/wasm/test_wasm_node.mjs target/wasm32-unknown-unknown/release/kortral_wasm.wasm
```

This solves one model of each kind in Node.js and compares the answers. Three larger public models are included if you have downloaded them.

The folder [`web/`](web/) has a small test page. To open it, copy the `.wasm` file there, then run `python3 -m http.server 8080 --directory bindings/wasm` and visit <http://localhost:8080/web/>.
