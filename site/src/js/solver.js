// Page-side handle on the solver worker.
let worker = null;
let serial = 0;
let failure = null;
const pending = new Map();
const listeners = new Set();

function start() {
  failure = null;
  worker = new Worker(new URL("./worker.js", import.meta.url), { type: "module" });
  worker.onmessage = ({ data }) => {
    if (data.ready) return listeners.forEach((f) => f("ready", data.ready));
    if (data.failed) { failure = data.failed; return listeners.forEach((f) => f("failed", failure)); }
    const job = pending.get(data.id);
    pending.delete(data.id);
    if (data.error) job?.reject(new Error(data.error));
    else job?.resolve(data.result);
  };
  worker.onerror = () => { failure = "This browser could not start the solver."; stop(failure); listeners.forEach((f) => f("failed", failure)); };
}
/** Start downloading the solver. Calls back with ("ready" | "failed", detail). */
export function warm(listener) { if (listener) listeners.add(listener); if (!worker) start(); }
/** Ask Kortral one question. */
export function run(request) {
  if (!worker) start();
  return new Promise((resolve, reject) => {
    if (failure) return reject(new Error(failure));
    const id = ++serial;
    pending.set(id, { resolve, reject });
    worker.postMessage({ id, request });
  });
}
/** Abandon everything in progress. The next question starts a fresh solver. */
export function stop(reason = "Stopped.") {
  worker?.terminate();
  worker = null;
  pending.forEach((job) => job.reject(new Error(reason)));
  pending.clear();
}
