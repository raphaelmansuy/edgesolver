//! Native C-ABI shared library for zero-serialization in-process embedding of EdgeSolver
//! from Python (`ctypes`), C, C++, C#, Java (Panama/JNI), and Go.
//!
//! Root `edgesolver` crate remains 100% `#![forbid(unsafe_code)]`.
use std::{
    collections::BTreeMap,
    ffi::{CStr, CString, c_char},
    time::Duration,
};

fn into_c_string(s: String) -> *mut c_char {
    CString::new(s)
        .unwrap_or_else(|_| CString::new("{\"error\":\"interior nul\"}").unwrap())
        .into_raw()
}

/// Free a string previously returned by `edgesolver_solve_hxm_json` or `edgesolver_solve_mps_json`.
///
/// # Safety
/// `ptr` must be null or a pointer returned by one of this library's `edgesolver_solve_*` functions.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_free_string(ptr: *mut c_char) {
    if !ptr.is_null() {
        unsafe {
            let _ = CString::from_raw(ptr);
        }
    }
}

/// Return EdgeSolver version string (static, do not free).
#[unsafe(no_mangle)]
pub extern "C" fn edgesolver_version() -> *const c_char {
    c"0.2.0".as_ptr()
}

/// Zero-Copy Native CSR LP/MILP Solver (direct NumPy / Arrow C-pointer ingestion, ZERO text/MPS serialization!):
/// Returns status code: `0 = Optimal, 1 = Feasible, 2 = Infeasible, 3 = Unknown, -1 = Invalid Args`.
/// Writes primal solution directly into `x_out[0..n]`, objective into `*obj_out`, dual bound into `*dual_out`,
/// and max violation into `*viol_out`.
///
/// # Safety
/// All non-null input pointers must reference valid contiguous buffers of lengths matching `(n, m, nnz)`.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn edgesolver_solve_csr_f64(
    n: usize,
    m: usize,
    nnz: usize,
    c0: f64,
    c_ptr: *const f64,
    lx_ptr: *const f64,
    ux_ptr: *const f64,
    lc_ptr: *const f64,
    uc_ptr: *const f64,
    is_int_ptr: *const u8,
    row_ptr: *const u32,
    col_idx: *const u32,
    row_val: *const f64,
    time_limit_ms: i64,
    seed: u64,
    x_out: *mut f64,
    obj_out: *mut f64,
    dual_out: *mut f64,
    viol_out: *mut f64,
) -> i32 {
    if n == 0
        || c_ptr.is_null()
        || lx_ptr.is_null()
        || ux_ptr.is_null()
        || x_out.is_null()
        || (m > 0 && (lc_ptr.is_null() || uc_ptr.is_null() || row_ptr.is_null()))
        || (nnz > 0 && (col_idx.is_null() || row_val.is_null()))
    {
        return -1;
    }
    let c = unsafe { std::slice::from_raw_parts(c_ptr, n) }.to_vec();
    let lx = unsafe { std::slice::from_raw_parts(lx_ptr, n) }.to_vec();
    let ux = unsafe { std::slice::from_raw_parts(ux_ptr, n) }.to_vec();
    let lc = if m > 0 {
        unsafe { std::slice::from_raw_parts(lc_ptr, m) }.to_vec()
    } else {
        Vec::new()
    };
    let uc = if m > 0 {
        unsafe { std::slice::from_raw_parts(uc_ptr, m) }.to_vec()
    } else {
        Vec::new()
    };
    let is_int: Vec<bool> = if is_int_ptr.is_null() {
        vec![false; n]
    } else {
        unsafe { std::slice::from_raw_parts(is_int_ptr, n) }
            .iter()
            .map(|&b| b != 0)
            .collect()
    };
    let rptr = if m > 0 {
        unsafe { std::slice::from_raw_parts(row_ptr, m + 1) }
    } else {
        &[]
    };
    let cidx = if nnz > 0 {
        unsafe { std::slice::from_raw_parts(col_idx, nnz) }
    } else {
        &[]
    };
    let rval = if nnz > 0 {
        unsafe { std::slice::from_raw_parts(row_val, nnz) }
    } else {
        &[]
    };
    let mut triplets = Vec::with_capacity(nnz);
    for i in 0..m {
        let s = (rptr[i] as usize).min(nnz);
        let e = (rptr[i + 1] as usize).min(nnz);
        for k in s..e {
            let j = cidx[k] as usize;
            if j < n {
                triplets.push((i, j, rval[k]));
            }
        }
    }
    let lp = edgesolver::lp::LinearProgram::from_triplets(
        n,
        m,
        c0,
        c,
        lx,
        ux,
        lc,
        uc,
        is_int,
        Vec::new(),
        triplets,
    );
    let dl = (time_limit_ms >= 0)
        .then(|| std::time::Instant::now() + Duration::from_millis(time_limit_ms as u64));
    let res = edgesolver::mip::solve_mip(&lp, false, seed, dl, 200_000);
    let out_slice = unsafe { std::slice::from_raw_parts_mut(x_out, n) };
    let copy_n = res.x.len().min(n);
    out_slice[..copy_n].copy_from_slice(&res.x[..copy_n]);
    if !obj_out.is_null() {
        unsafe { *obj_out = res.primal_obj };
    }
    if !dual_out.is_null() {
        unsafe { *dual_out = res.dual_bound };
    }
    if !viol_out.is_null() {
        unsafe { *viol_out = res.violation };
    }
    match res.status {
        edgesolver::Status::Optimal => 0,
        edgesolver::Status::Feasible => 1,
        edgesolver::Status::Infeasible => 2,
        edgesolver::Status::Unknown => 3,
    }
}

/// Zero-Copy Minimal IIS Conflict Refiner over raw CSR buffers (returns JSON string; free with `edgesolver_free_string`).
///
/// # Safety
/// All non-null input pointers must reference valid contiguous buffers matching `(n, m, nnz)`.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn edgesolver_compute_iis_csr_json(
    n: usize,
    m: usize,
    nnz: usize,
    lx_ptr: *const f64,
    ux_ptr: *const f64,
    lc_ptr: *const f64,
    uc_ptr: *const f64,
    is_int_ptr: *const u8,
    row_ptr: *const u32,
    col_idx: *const u32,
    row_val: *const f64,
    time_limit_ms: i64,
) -> *mut c_char {
    if n == 0 || lx_ptr.is_null() || ux_ptr.is_null() {
        return into_c_string("{\"error\":\"invalid args\"}".into());
    }
    let lx = unsafe { std::slice::from_raw_parts(lx_ptr, n) }.to_vec();
    let ux = unsafe { std::slice::from_raw_parts(ux_ptr, n) }.to_vec();
    let lc = if m > 0 && !lc_ptr.is_null() {
        unsafe { std::slice::from_raw_parts(lc_ptr, m) }.to_vec()
    } else {
        Vec::new()
    };
    let uc = if m > 0 && !uc_ptr.is_null() {
        unsafe { std::slice::from_raw_parts(uc_ptr, m) }.to_vec()
    } else {
        Vec::new()
    };
    let is_int: Vec<bool> = if is_int_ptr.is_null() {
        vec![false; n]
    } else {
        unsafe { std::slice::from_raw_parts(is_int_ptr, n) }
            .iter()
            .map(|&b| b != 0)
            .collect()
    };
    let mut triplets = Vec::with_capacity(nnz);
    if m > 0 && nnz > 0 && !row_ptr.is_null() && !col_idx.is_null() && !row_val.is_null() {
        let rptr = unsafe { std::slice::from_raw_parts(row_ptr, m + 1) };
        let cidx = unsafe { std::slice::from_raw_parts(col_idx, nnz) };
        let rval = unsafe { std::slice::from_raw_parts(row_val, nnz) };
        for i in 0..m {
            let s = (rptr[i] as usize).min(nnz);
            let e = (rptr[i + 1] as usize).min(nnz);
            for k in s..e {
                let j = cidx[k] as usize;
                if j < n {
                    triplets.push((i, j, rval[k]));
                }
            }
        }
    }
    let lp = edgesolver::lp::LinearProgram::from_triplets(
        n,
        m,
        0.0,
        vec![0.0; n],
        lx,
        ux,
        lc,
        uc,
        is_int,
        Vec::new(),
        triplets,
    );
    let limit = (time_limit_ms >= 0).then(|| Duration::from_millis(time_limit_ms as u64));
    match edgesolver::iis::compute_iis(&lp, limit) {
        Some(iis) => into_c_string(serde_json::to_string(&iis).unwrap_or_default()),
        None => into_c_string("{\"feasible\":true}".into()),
    }
}

/// Solve an HXM model string in-process and return a JSON string (free with `edgesolver_free_string`).
///
/// # Safety
/// `src` must be a valid NUL-terminated UTF-8 string; `input_data` may be NULL or valid UTF-8.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_solve_hxm_json(
    src: *const c_char,
    input_data: *const c_char,
    time_limit_ms: i64,
    threads: i32,
    seed: u64,
) -> *mut c_char {
    if src.is_null() {
        return into_c_string("{\"error\":\"null source\"}".into());
    }
    let src_str = match unsafe { CStr::from_ptr(src) }.to_str() {
        Ok(s) => s,
        Err(e) => return into_c_string(format!("{{\"error\":\"utf8: {e}\"}}")),
    };
    let data_opt = if input_data.is_null() {
        None
    } else {
        match unsafe { CStr::from_ptr(input_data) }.to_str() {
            Ok(s) => Some(s),
            Err(e) => return into_c_string(format!("{{\"error\":\"input utf8: {e}\"}}")),
        }
    };

    let run = || -> Result<String, String> {
        let script =
            edgesolver::hxm::prepare(src_str, &BTreeMap::new(), &BTreeMap::new(), data_opt)?;
        let mut opt = script.options.clone();
        if time_limit_ms >= 0 {
            opt.time_limit = Some(Duration::from_millis(time_limit_ms as u64));
        }
        if threads > 0 {
            opt.threads = threads as usize;
        }
        opt.seed = seed;
        let exec = script.execute(&opt)?;
        serde_json::to_string(&exec.solution).map_err(|e| e.to_string())
    };

    match run() {
        Ok(json) => into_c_string(json),
        Err(e) => into_c_string(serde_json::json!({ "error": e }).to_string()),
    }
}

/// Solve an MPS LP/MILP string in-process and return a JSON string (free with `edgesolver_free_string`).
///
/// # Safety
/// `mps_src` must be a valid NUL-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn edgesolver_solve_mps_json(
    mps_src: *const c_char,
    time_limit_ms: i64,
    seed: u64,
) -> *mut c_char {
    if mps_src.is_null() {
        return into_c_string("{\"error\":\"null mps\"}".into());
    }
    let mps_str = match unsafe { CStr::from_ptr(mps_src) }.to_str() {
        Ok(s) => s,
        Err(e) => return into_c_string(format!("{{\"error\":\"utf8: {e}\"}}")),
    };
    let run = || -> Result<String, String> {
        let parsed = edgesolver::mps::parse(mps_str)?;
        let limit = (time_limit_ms >= 0).then(|| Duration::from_millis(time_limit_ms as u64));
        let sol = edgesolver::mps::solve(&parsed, seed, limit);
        serde_json::to_string(&sol).map_err(|e| e.to_string())
    };

    match run() {
        Ok(json) => into_c_string(json),
        Err(e) => into_c_string(serde_json::json!({ "error": e }).to_string()),
    }
}
