// Runs Kortral (WebAssembly) off the main thread so the page never freezes.
import { Kortral } from "./kortral.js";
import { ask } from "./engine.js";

/** The binary ships gzipped (2.3 MB instead of 7 MB). Unpack it here unless the host already did. */
async function load() {
  const response = await fetch(new URL("../kortral_wasm.wasm.gz", import.meta.url));
  if (!response.ok) throw new Error(`Could not download the solver (${response.status}).`);
  let bytes = new Uint8Array(await response.arrayBuffer());
  if (bytes[0] === 0x1f && bytes[1] === 0x8b)
    bytes = new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(new DecompressionStream("gzip"))).arrayBuffer());
  return Kortral.load(bytes);
}
const solver = load();
solver.then((k) => postMessage({ ready: k.version() }), (e) => postMessage({ failed: e.message }));

onmessage = async ({ data: { id, request } }) => {
  try {
    postMessage({ id, result: ask(await solver, request) });
  } catch (e) {
    postMessage({ id, error: e.message ?? String(e) });
  }
};
