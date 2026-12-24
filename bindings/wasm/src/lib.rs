//! Zero-Dependency Pure WebAssembly (`wasm32-unknown-unknown`) Browser & Edge ABI for EdgeSolver.
//!
//! - Uses a single host-imported monotonic millisecond clock `env.edgesolver_now_ms() -> f64`
//!   (wired to JS `performance.now()`) so hard time limits (`time_limit_ms`) work to the millisecond
//!   inside Chrome, Safari, Firefox, Edge, Web Workers, Node.js, and Deno with zero panics.
//! - Root `edgesolver` crate remains 100% `#![forbid(unsafe_code)]`; all raw WASM pointer marshaling
//!   is isolated cleanly inside this thin boundary crate.

use std::{collections::BTreeMap, sync::Mutex, time::Duration};

use serde::Deserialize;

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
unsafe extern "C" {
    fn edgesolver_now_ms() -> f64;
}

#[cfg(target_arch = "wasm32")]
fn host_now_ms() -> f64 {
    unsafe { edgesolver_now_ms() }
}

fn ensure_clock() {
    #[cfg(target_arch = "wasm32")]
    edgesolver::time::install_clock(host_now_ms);
}

static RESULT_BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());

fn store_result(json: String) -> i32 {
    let mut g = RESULT_BUF.lock().unwrap();
    g.clear();
    g.extend_from_slice(json.as_bytes());
    0
}

fn store_error(msg: impl std::fmt::Display) -> i32 {
    let err_json = serde_json::json!({ "error": msg.to_string() }).to_string();
    let mut g = RESULT_BUF.lock().unwrap();
    g.clear();
    g.extend_from_slice(err_json.as_bytes());
    -1
}

fn opt_duration(time_limit_ms: f64) -> Option<Duration> {
    (time_limit_ms.is_finite() && time_limit_ms >= 0.0)
        .then(|| Duration::from_secs_f64((time_limit_ms * 1e-3).max(0.0)))
}

unsafe fn read_utf8<'a>(ptr: *const u8, len: usize) -> Result<&'a str, String> {
    if len == 0 {
        return Ok("");
    }
    if ptr.is_null() {
        return Err("null input pointer".into());
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
    std::str::from_utf8(slice).map_err(|e| format!("invalid utf8: {e}"))
}

/// Allocate `len` bytes in WASM linear memory for host JS to write UTF-8 inputs.
#[unsafe(no_mangle)]
pub extern "C" fn edgesolver_wasm_alloc(len: usize) -> *mut u8 {
    let mut buf = vec![0u8; len.max(1)];
    let ptr = buf.as_mut_ptr();
    std::mem::forget(buf);
    ptr
}

/// Free a buffer previously allocated by [`edgesolver_wasm_alloc`].
///
/// # Safety
/// `(ptr, len)` must exactly match a live allocation returned by `edgesolver_wasm_alloc(len)`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_wasm_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() {
        let cap = len.max(1);
        unsafe {
            let _ = Vec::from_raw_parts(ptr, cap, cap);
        }
    }
}

/// Pointer to the UTF-8 JSON buffer written by the most recent `edgesolver_wasm_*` call.
#[unsafe(no_mangle)]
pub extern "C" fn edgesolver_wasm_result_ptr() -> *const u8 {
    RESULT_BUF.lock().unwrap().as_ptr()
}

/// Byte length of the UTF-8 JSON buffer written by the most recent `edgesolver_wasm_*` call.
#[unsafe(no_mangle)]
pub extern "C" fn edgesolver_wasm_result_len() -> usize {
    RESULT_BUF.lock().unwrap().len()
}

/// Write EdgeSolver version metadata into the result buffer (`0` = ok).
#[unsafe(no_mangle)]
pub extern "C" fn edgesolver_wasm_version() -> i32 {
    ensure_clock();
    store_result(
        serde_json::json!({
            "name": "edgesolver",
            "version": "0.2.0",
            "target": "wasm32-unknown-unknown",
            "formats": ["hxm", "mps", "lp", "nl", "fzn", "json-model", "vrp-json", "iis-json"]
        })
        .to_string(),
    )
}

/// Compile and solve an HXM source string (LP, MILP, VRP, JSP, FJSP, QAP, NLP, Global MINLP) in WASM.
/// Pass `data_len == 0` when no external input data is attached; pass `time_limit_ms < 0.0` for unlimited.
///
/// # Safety
/// `src_ptr..src_ptr+src_len` and `data_ptr..data_ptr+data_len` must be valid readable WASM memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_wasm_solve_hxm(
    src_ptr: *const u8,
    src_len: usize,
    data_ptr: *const u8,
    data_len: usize,
    time_limit_ms: f64,
    seed: u64,
) -> i32 {
    ensure_clock();
    let src = match unsafe { read_utf8(src_ptr, src_len) } {
        Ok(s) => s,
        Err(e) => return store_error(e),
    };
    let data = if data_len == 0 || data_ptr.is_null() {
        None
    } else {
        match unsafe { read_utf8(data_ptr, data_len) } {
            Ok(s) => Some(s),
            Err(e) => return store_error(e),
        }
    };
    let run = || -> Result<String, String> {
        let t0 = edgesolver::Instant::now();
        let script = edgesolver::hxm::prepare(src, &BTreeMap::new(), &BTreeMap::new(), data)?;
        let mut opt = script.options.clone();
        if let Some(tl) = opt_duration(time_limit_ms) {
            opt.time_limit = Some(tl);
        }
        opt.threads = 1;
        opt.seed = seed;
        let exec = script.execute(&opt)?;
        let wall_ms = t0.elapsed().as_secs_f64() * 1e3;
        let mut val = serde_json::to_value(&exec.solution).map_err(|e| e.to_string())?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert("wall_ms".into(), serde_json::json!(wall_ms));
            if let Some(ref out) = exec.output {
                obj.insert("console".into(), serde_json::json!(out.console));
            }
        }
        serde_json::to_string(&val).map_err(|e| e.to_string())
    };
    match run() {
        Ok(json) => store_result(json),
        Err(e) => store_error(e),
    }
}

fn solve_parsed_mps(
    parsed: edgesolver::mps::ParsedMps,
    time_limit_ms: f64,
    seed: u64,
) -> Result<String, String> {
    let t0 = edgesolver::Instant::now();
    let sol = edgesolver::mps::solve(&parsed, seed, opt_duration(time_limit_ms));
    let wall_ms = t0.elapsed().as_secs_f64() * 1e3;
    let mut val = serde_json::to_value(&sol).map_err(|e| e.to_string())?;
    if let Some(obj) = val.as_object_mut() {
        obj.insert("wall_ms".into(), serde_json::json!(wall_ms));
    }
    serde_json::to_string(&val).map_err(|e| e.to_string())
}

/// Parse and solve a standard industrial MPS string (including `INDICATORS`) directly in WASM.
///
/// # Safety
/// `src_ptr..src_ptr+src_len` must be valid readable WASM memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_wasm_solve_mps(
    src_ptr: *const u8,
    src_len: usize,
    time_limit_ms: f64,
    seed: u64,
) -> i32 {
    ensure_clock();
    let src = match unsafe { read_utf8(src_ptr, src_len) } {
        Ok(s) => s,
        Err(e) => return store_error(e),
    };
    match edgesolver::mps::parse(src).and_then(|p| solve_parsed_mps(p, time_limit_ms, seed)) {
        Ok(json) => store_result(json),
        Err(e) => store_error(e),
    }
}

/// Parse and solve a CPLEX `.lp` format string directly in WASM.
///
/// # Safety
/// `src_ptr..src_ptr+src_len` must be valid readable WASM memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_wasm_solve_lp(
    src_ptr: *const u8,
    src_len: usize,
    time_limit_ms: f64,
    seed: u64,
) -> i32 {
    ensure_clock();
    let src = match unsafe { read_utf8(src_ptr, src_len) } {
        Ok(s) => s,
        Err(e) => return store_error(e),
    };
    match edgesolver::lp_fmt::parse(src).and_then(|p| solve_parsed_mps(p, time_limit_ms, seed)) {
        Ok(json) => store_result(json),
        Err(e) => store_error(e),
    }
}

/// Parse and solve an AMPL `.nl` format string directly in WASM.
///
/// # Safety
/// `src_ptr..src_ptr+src_len` must be valid readable WASM memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_wasm_solve_nl(
    src_ptr: *const u8,
    src_len: usize,
    time_limit_ms: f64,
    seed: u64,
) -> i32 {
    ensure_clock();
    let src = match unsafe { read_utf8(src_ptr, src_len) } {
        Ok(s) => s,
        Err(e) => return store_error(e),
    };
    match edgesolver::nl_fmt::parse(src).and_then(|p| solve_parsed_mps(p, time_limit_ms, seed)) {
        Ok(json) => store_result(json),
        Err(e) => store_error(e),
    }
}

/// Parse and solve a FlatZinc `.fzn` CP-SAT model directly in WASM.
///
/// # Safety
/// `src_ptr..src_ptr+src_len` must be valid readable WASM memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_wasm_solve_fzn(
    src_ptr: *const u8,
    src_len: usize,
    time_limit_ms: f64,
) -> i32 {
    ensure_clock();
    let src = match unsafe { read_utf8(src_ptr, src_len) } {
        Ok(s) => s,
        Err(e) => return store_error(e),
    };
    let t0 = edgesolver::Instant::now();
    let model = match edgesolver::fzn_fmt::parse(src) {
        Ok(m) => m,
        Err(e) => return store_error(e),
    };
    let sol = edgesolver::cdcl::solve_cp_model(&model, opt_duration(time_limit_ms), false);
    let wall_ms = t0.elapsed().as_secs_f64() * 1e3;
    let out = serde_json::json!({
        "status": format!("{:?}", sol.status),
        "objective": sol.objective,
        "values": sol.values,
        "conflicts": sol.conflicts,
        "wall_ms": wall_ms,
    });
    store_result(out.to_string())
}

#[derive(Deserialize)]
struct JsonLpModel {
    #[serde(default)]
    maximize: bool,
    #[serde(default)]
    c0: f64,
    c: Vec<f64>,
    lx: Vec<f64>,
    ux: Vec<f64>,
    #[serde(default)]
    lc: Vec<f64>,
    #[serde(default)]
    uc: Vec<f64>,
    #[serde(default)]
    is_int: Vec<bool>,
    #[serde(default)]
    names: Vec<String>,
    /// Sparse matrix entries `[row, col, val]`.
    #[serde(default)]
    triplets: Vec<(usize, usize, f64)>,
}

fn build_lp_from_json(
    raw: &str,
) -> Result<(edgesolver::lp::LinearProgram, bool, Vec<String>), String> {
    let m_in: JsonLpModel = serde_json::from_str(raw).map_err(|e| format!("json parse: {e}"))?;
    let n = m_in.c.len();
    let m = m_in.lc.len().max(m_in.uc.len());
    if n == 0 || m_in.lx.len() != n || m_in.ux.len() != n {
        return Err("invalid variable dimensions in json model".into());
    }
    let lc = if m_in.lc.len() == m {
        m_in.lc
    } else {
        vec![f64::NEG_INFINITY; m]
    };
    let uc = if m_in.uc.len() == m {
        m_in.uc
    } else {
        vec![f64::INFINITY; m]
    };
    let is_int = if m_in.is_int.len() == n {
        m_in.is_int
    } else {
        vec![false; n]
    };
    let sign = if m_in.maximize { -1.0 } else { 1.0 };
    let c: Vec<f64> = m_in.c.iter().map(|&v| sign * v).collect();
    let c0 = sign * m_in.c0;
    let names = if m_in.names.len() == n {
        m_in.names
    } else {
        (0..n).map(|j| format!("x{j}")).collect()
    };
    for &(r, col, v) in &m_in.triplets {
        if r >= m || col >= n || !v.is_finite() {
            return Err(format!("invalid triplet ({r}, {col}, {v})"));
        }
    }
    let lp = edgesolver::lp::LinearProgram::from_triplets(
        n,
        m,
        c0,
        c,
        m_in.lx,
        m_in.ux,
        lc,
        uc,
        is_int,
        names.clone(),
        m_in.triplets,
    );
    Ok((lp, m_in.maximize, names))
}

/// Solve a structured JSON LP/MILP model directly in WASM (no MPS/LP text formatting needed!).
///
/// # Safety
/// `json_ptr..json_ptr+json_len` must be valid readable WASM memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_wasm_solve_lp_json(
    json_ptr: *const u8,
    json_len: usize,
    time_limit_ms: f64,
    seed: u64,
) -> i32 {
    ensure_clock();
    let raw = match unsafe { read_utf8(json_ptr, json_len) } {
        Ok(s) => s,
        Err(e) => return store_error(e),
    };
    let t0 = edgesolver::Instant::now();
    let (lp, maximize, names) = match build_lp_from_json(raw) {
        Ok(v) => v,
        Err(e) => return store_error(e),
    };
    let dl = edgesolver::lp::make_deadline(opt_duration(time_limit_ms));
    let int_obj =
        lp.c.iter()
            .enumerate()
            .all(|(j, &cj)| cj == 0.0 || (lp.is_int[j] && (cj - cj.round()).abs() <= 1e-9))
            && (lp.c0 - lp.c0.round()).abs() <= 1e-9;
    let res = edgesolver::mip::solve_mip(&lp, int_obj, seed, dl, 200_000);
    let wall_ms = t0.elapsed().as_secs_f64() * 1e3;
    let sign = if maximize { -1.0 } else { 1.0 };
    let mut values = serde_json::Map::new();
    for (j, name) in names.into_iter().enumerate() {
        if let Some(&xj) = res.x.get(j) {
            values.insert(name, serde_json::json!(xj));
        }
    }
    let out = serde_json::json!({
        "status": format!("{:?}", res.status),
        "objective": if res.violation <= 1e-5 && res.primal_obj.is_finite() { Some(sign * res.primal_obj) } else { None },
        "dual_bound": if res.dual_bound.is_finite() { Some(sign * res.dual_bound) } else { None },
        "violation": res.violation,
        "nodes": res.nodes,
        "lp_iters": res.lp_iters,
        "wall_ms": wall_ms,
        "x": res.x,
        "values": values,
    });
    store_result(out.to_string())
}

/// Compute an Irreducible Inconsistent Subsystem (IIS) for an infeasible JSON LP/MILP in WASM.
///
/// # Safety
/// `json_ptr..json_ptr+json_len` must be valid readable WASM memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_wasm_compute_iis_json(
    json_ptr: *const u8,
    json_len: usize,
    time_limit_ms: f64,
) -> i32 {
    ensure_clock();
    let raw = match unsafe { read_utf8(json_ptr, json_len) } {
        Ok(s) => s,
        Err(e) => return store_error(e),
    };
    let (lp, _, _) = match build_lp_from_json(raw) {
        Ok(v) => v,
        Err(e) => return store_error(e),
    };
    match edgesolver::iis::compute_iis(&lp, opt_duration(time_limit_ms)) {
        Some(iis) => store_result(serde_json::to_string(&iis).unwrap_or_default()),
        None => store_result(r#"{"status":"NoIisFound"}"#.into()),
    }
}

#[derive(Deserialize)]
struct JsonVrpInput {
    /// `[ [x0, y0], [x1, y1], ... ]` where index 0 is the depot and `1..=N` are customers.
    coords: Vec<[f64; 2]>,
    /// Customer demands (length `N`, matching indices `1..=N`).
    demands: Vec<i32>,
    capacity: i32,
}

/// Solve a Capacitated Vehicle Routing Problem (CVRP) from JSON directly in WASM.
///
/// # Safety
/// `json_ptr..json_ptr+json_len` must be valid readable WASM memory.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_wasm_solve_vrp_json(
    json_ptr: *const u8,
    json_len: usize,
    time_limit_ms: f64,
) -> i32 {
    ensure_clock();
    let raw = match unsafe { read_utf8(json_ptr, json_len) } {
        Ok(s) => s,
        Err(e) => return store_error(e),
    };
    let inp: JsonVrpInput = match serde_json::from_str(raw) {
        Ok(v) => v,
        Err(e) => return store_error(format!("vrp json parse: {e}")),
    };
    let t0 = edgesolver::Instant::now();
    let coords: Vec<(f64, f64)> = inp.coords.iter().map(|&[x, y]| (x, y)).collect();
    let tl = opt_duration(time_limit_ms).unwrap_or(Duration::from_secs(2));
    let sol = edgesolver::vrp::solve_mega_cvrp_kd(&coords, &inp.demands, inp.capacity, tl);
    let wall_ms = t0.elapsed().as_secs_f64() * 1e3;
    let out = serde_json::json!({
        "verified": sol.verified,
        "total_distance": sol.total_distance,
        "initial_distance": sol.initial_distance,
        "num_routes": sol.num_routes,
        "moves_accepted": sol.moves_accepted,
        "routes": sol.routes,
        "wall_ms": wall_ms,
    });
    store_result(out.to_string())
}
