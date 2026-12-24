/**
 * EdgeSolver WebAssembly SDK (ES Module — Chrome, Safari, Firefox, Edge, Web Workers, Node.js, Deno).
 * Zero external JS dependencies; runs 100% locally in-browser with exact `performance.now()` deadlines.
 */

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8");

function nowMs() {
  if (typeof performance !== "undefined" && typeof performance.now === "function") {
    return performance.now();
  }
  return Date.now();
}

export class EdgeSolver {
  /** @param {WebAssembly.Instance} instance */
  constructor(instance) {
    this.instance = instance;
    this.exports = instance.exports;
  }

  /**
   * Load EdgeSolver WASM from a URL, `Response`, `ArrayBuffer`, `Uint8Array`, or `WebAssembly.Module`.
   * @param {string | URL | Response | BufferSource | WebAssembly.Module} source
   */
  static async load(source) {
    const imports = {
      env: {
        edgesolver_now_ms: () => nowMs(),
      },
    };
    let instantiated;
    if (source instanceof WebAssembly.Module) {
      const instance = await WebAssembly.instantiate(source, imports);
      return new EdgeSolver(instance);
    }
    if (source instanceof ArrayBuffer || ArrayBuffer.isView(source)) {
      instantiated = await WebAssembly.instantiate(source, imports);
      return new EdgeSolver(instantiated.instance);
    }
    if (typeof Response !== "undefined" && source instanceof Response) {
      if (typeof WebAssembly.instantiateStreaming === "function") {
        try {
          instantiated = await WebAssembly.instantiateStreaming(source, imports);
          return new EdgeSolver(instantiated.instance);
        } catch {
          const bytes = await source.arrayBuffer();
          instantiated = await WebAssembly.instantiate(bytes, imports);
          return new EdgeSolver(instantiated.instance);
        }
      }
      const bytes = await source.arrayBuffer();
      instantiated = await WebAssembly.instantiate(bytes, imports);
      return new EdgeSolver(instantiated.instance);
    }
    if (typeof source === "string" || source instanceof URL) {
      const resp = await fetch(source);
      if (!resp.ok) {
        throw new Error(`Failed to fetch EdgeSolver WASM (${resp.status}): ${source}`);
      }
      return EdgeSolver.load(resp);
    }
    throw new TypeError("Unsupported WASM source passed to EdgeSolver.load()");
  }

  _writeUtf8(text) {
    const bytes = encoder.encode(text);
    const ptr = this.exports.edgesolver_wasm_alloc(bytes.length);
    new Uint8Array(this.exports.memory.buffer, ptr, bytes.length).set(bytes);
    return { ptr, len: bytes.length };
  }

  _free(buf) {
    if (buf && buf.ptr) {
      this.exports.edgesolver_wasm_free(buf.ptr, buf.len);
    }
  }

  _readResultJson() {
    const ptr = this.exports.edgesolver_wasm_result_ptr();
    const len = this.exports.edgesolver_wasm_result_len();
    const bytes = new Uint8Array(this.exports.memory.buffer, ptr, len);
    return JSON.parse(decoder.decode(bytes));
  }

  version() {
    this.exports.edgesolver_wasm_version();
    return this._readResultJson();
  }

  solveHxm(source, { inputData = "", timeLimitMs = 2000, seed = 0 } = {}) {
    const srcBuf = this._writeUtf8(source);
    const dataBuf = inputData ? this._writeUtf8(inputData) : { ptr: 0, len: 0 };
    try {
      this.exports.edgesolver_wasm_solve_hxm(
        srcBuf.ptr,
        srcBuf.len,
        dataBuf.ptr,
        dataBuf.len,
        Number(timeLimitMs),
        BigInt(seed)
      );
      return this._readResultJson();
    } finally {
      this._free(srcBuf);
      this._free(dataBuf);
    }
  }

  solveMps(mpsText, { timeLimitMs = 2000, seed = 0 } = {}) {
    const buf = this._writeUtf8(mpsText);
    try {
      this.exports.edgesolver_wasm_solve_mps(buf.ptr, buf.len, Number(timeLimitMs), BigInt(seed));
      return this._readResultJson();
    } finally {
      this._free(buf);
    }
  }

  solveLp(lpText, { timeLimitMs = 2000, seed = 0 } = {}) {
    const buf = this._writeUtf8(lpText);
    try {
      this.exports.edgesolver_wasm_solve_lp(buf.ptr, buf.len, Number(timeLimitMs), BigInt(seed));
      return this._readResultJson();
    } finally {
      this._free(buf);
    }
  }

  solveNl(nlText, { timeLimitMs = 2000, seed = 0 } = {}) {
    const buf = this._writeUtf8(nlText);
    try {
      this.exports.edgesolver_wasm_solve_nl(buf.ptr, buf.len, Number(timeLimitMs), BigInt(seed));
      return this._readResultJson();
    } finally {
      this._free(buf);
    }
  }

  solveFzn(fznText, { timeLimitMs = 2000 } = {}) {
    const buf = this._writeUtf8(fznText);
    try {
      this.exports.edgesolver_wasm_solve_fzn(buf.ptr, buf.len, Number(timeLimitMs));
      return this._readResultJson();
    } finally {
      this._free(buf);
    }
  }

  solveModel(model, { timeLimitMs = 2000, seed = 0 } = {}) {
    const buf = this._writeUtf8(typeof model === "string" ? model : JSON.stringify(model));
    try {
      this.exports.edgesolver_wasm_solve_lp_json(buf.ptr, buf.len, Number(timeLimitMs), BigInt(seed));
      return this._readResultJson();
    } finally {
      this._free(buf);
    }
  }

  computeIis(model, { timeLimitMs = 2000 } = {}) {
    const buf = this._writeUtf8(typeof model === "string" ? model : JSON.stringify(model));
    try {
      this.exports.edgesolver_wasm_compute_iis_json(buf.ptr, buf.len, Number(timeLimitMs));
      return this._readResultJson();
    } finally {
      this._free(buf);
    }
  }

  solveVrp(vrpInput, { timeLimitMs = 2000 } = {}) {
    const buf = this._writeUtf8(typeof vrpInput === "string" ? vrpInput : JSON.stringify(vrpInput));
    try {
      this.exports.edgesolver_wasm_solve_vrp_json(buf.ptr, buf.len, Number(timeLimitMs));
      return this._readResultJson();
    } finally {
      this._free(buf);
    }
  }
}

export default EdgeSolver;
