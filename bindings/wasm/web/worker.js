/**
 * EdgeSolver Browser Web Worker — runs heavy optimization solves 100% off the main UI thread!
 */
import { EdgeSolver } from "../edgesolver.js";

let solverPromise = null;

async function getSolver(wasmUrl) {
  if (!solverPromise) {
    solverPromise = EdgeSolver.load(wasmUrl);
  }
  return solverPromise;
}

self.onmessage = async (event) => {
  const { id, action, wasmUrl = "./edgesolver_wasm.wasm", payload = {}, options = {} } = event.data;
  try {
    const solver = await getSolver(wasmUrl);
    let result;
    switch (action) {
      case "version":
        result = solver.version();
        break;
      case "hxm":
        result = solver.solveHxm(payload.source || "", options);
        break;
      case "mps":
        result = solver.solveMps(payload.source || "", options);
        break;
      case "lp":
        result = solver.solveLp(payload.source || "", options);
        break;
      case "nl":
        result = solver.solveNl(payload.source || "", options);
        break;
      case "fzn":
        result = solver.solveFzn(payload.source || "", options);
        break;
      case "json-model":
        result = solver.solveModel(payload.source || "{}", options);
        break;
      case "iis":
        result = solver.computeIis(payload.source || "{}", options);
        break;
      case "vrp-json":
        result = solver.solveVrp(payload.source || "{}", options);
        break;
      default:
        throw new Error(`Unknown action: ${action}`);
    }
    self.postMessage({ id, ok: true, result });
  } catch (err) {
    self.postMessage({ id, ok: false, error: err instanceof Error ? err.message : String(err) });
  }
};
