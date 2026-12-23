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

// Reject malformed data before constructing a different model by silently
// truncating rows or dropping coefficients.
fn csr_triplets(
    n: usize,
    m: usize,
    ptr: &[u32],
    idx: &[u32],
    val: &[f64],
) -> Option<Vec<(usize, usize, f64)>> {
    if m == 0 {
        return val.is_empty().then(Vec::new);
    }
    if ptr.first() != Some(&0)
        || ptr[m] as usize != val.len()
        || ptr.windows(2).any(|p| p[0] > p[1])
        || idx.iter().any(|&j| j as usize >= n)
        || val.iter().any(|v| !v.is_finite())
    {
        return None;
    }
    let mut entries = Vec::with_capacity(val.len());
    for i in 0..m {
        for k in ptr[i] as usize..ptr[i + 1] as usize {
            entries.push((i, idx[k] as usize, val[k]));
        }
    }
    Some(entries)
}

/// Native CSR LP/MILP Solver (direct NumPy / Arrow C-pointer ingestion, ZERO text/MPS serialization!):
/// Returns status code: `0 = Optimal, 1 = Feasible, 2 = Infeasible, 3 = Unknown, 4 = Unbounded, -1 = Invalid Args`.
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
    if !c0.is_finite()
        || c.iter().any(|v| !v.is_finite())
        || lx
            .iter()
            .chain(&ux)
            .chain(&lc)
            .chain(&uc)
            .any(|v| v.is_nan())
    {
        return -1;
    }
    let Some(triplets) = csr_triplets(n, m, rptr, cidx, rval) else {
        return -1;
    };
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
        edgesolver::Status::Unbounded => 4,
    }
}

/// Zero-Copy Continuous LP Solver with Certified Dual Multiplier Output (`y_out[0..m]`):
/// Designed for both Python shadow-price analysis AND `lean-edgesolver` / `EdgeCert` Farkas witness replay!
/// Returns status code: `0 = Optimal, 1 = Feasible, 2 = Infeasible, 3 = Unknown, -1 = Invalid Args`.
///
/// # Safety
/// All non-null input and output pointers must reference valid contiguous buffers of lengths matching `(n, m, nnz)`.
#[unsafe(no_mangle)]
#[allow(clippy::too_many_arguments)]
pub unsafe extern "C" fn edgesolver_solve_lp_duals_csr_f64(
    n: usize,
    m: usize,
    nnz: usize,
    c0: f64,
    c_ptr: *const f64,
    lx_ptr: *const f64,
    ux_ptr: *const f64,
    lc_ptr: *const f64,
    uc_ptr: *const f64,
    row_ptr: *const u32,
    col_idx: *const u32,
    row_val: *const f64,
    time_limit_ms: i64,
    x_out: *mut f64,
    y_out: *mut f64,
    obj_out: *mut f64,
    dual_out: *mut f64,
    viol_out: *mut f64,
) -> i32 {
    if n == 0
        || c_ptr.is_null()
        || lx_ptr.is_null()
        || ux_ptr.is_null()
        || x_out.is_null()
        || (m > 0 && (lc_ptr.is_null() || uc_ptr.is_null() || row_ptr.is_null() || y_out.is_null()))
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
    if !c0.is_finite()
        || c.iter().any(|v| !v.is_finite())
        || lx
            .iter()
            .chain(&ux)
            .chain(&lc)
            .chain(&uc)
            .any(|v| v.is_nan())
    {
        return -1;
    }
    let Some(triplets) = csr_triplets(n, m, rptr, cidx, rval) else {
        return -1;
    };
    let lp = edgesolver::lp::LinearProgram::from_triplets(
        n,
        m,
        c0,
        c,
        lx,
        ux,
        lc,
        uc,
        vec![false; n],
        Vec::new(),
        triplets,
    );
    let dl = (time_limit_ms >= 0)
        .then(|| edgesolver::lp::make_deadline(Some(Duration::from_millis(time_limit_ms as u64))))
        .flatten();
    let sol = if m <= 128 {
        edgesolver::sparse_simplex::solve_sparse_dual_simplex(
            &lp, None, None, None, 20_000, false, dl,
        )
        .map(|sr| sr.sol)
        .unwrap_or_else(|| lp.solve_rpdhg(None, None, None, 1e-7, 25_000, dl))
    } else if m <= 2_500 {
        edgesolver::sparse_simplex::solve_sparse_dual_simplex(
            &lp, None, None, None, 30_000, false, dl,
        )
        .map(|sr| sr.sol)
        .or_else(|| edgesolver::ipm::solve_ipm(&lp, None, None, 1e-7, 60, dl))
        .unwrap_or_else(|| lp.solve_rpdhg(None, None, None, 1e-7, 25_000, dl))
    } else {
        edgesolver::ipm::solve_ipm(&lp, None, None, 1e-7, 60, dl)
            .unwrap_or_else(|| lp.solve_rpdhg(None, None, None, 1e-7, 25_000, dl))
    };
    let x_slice = unsafe { std::slice::from_raw_parts_mut(x_out, n) };
    let cx = sol.x.len().min(n);
    x_slice[..cx].copy_from_slice(&sol.x[..cx]);
    if m > 0 {
        let y_slice = unsafe { std::slice::from_raw_parts_mut(y_out, m) };
        let cy = sol.y.len().min(m);
        y_slice[..cy].copy_from_slice(&sol.y[..cy]);
    }
    if !obj_out.is_null() {
        unsafe { *obj_out = sol.primal_obj };
    }
    if !dual_out.is_null() {
        unsafe { *dual_out = sol.safe_dual_bound };
    }
    if !viol_out.is_null() {
        unsafe { *viol_out = sol.primal_res };
    }
    match sol.status {
        edgesolver::lp::LpStatus::Optimal => 0,
        edgesolver::lp::LpStatus::Infeasible => 2,
        _ => 3,
    }
}

/// Native IIS Conflict Refiner over raw CSR buffers (returns JSON string; free with `edgesolver_free_string`).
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
    if n == 0
        || lx_ptr.is_null()
        || ux_ptr.is_null()
        || (m > 0 && (lc_ptr.is_null() || uc_ptr.is_null() || row_ptr.is_null()))
        || (nnz > 0 && (col_idx.is_null() || row_val.is_null()))
    {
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
    if lx
        .iter()
        .chain(&ux)
        .chain(&lc)
        .chain(&uc)
        .any(|v| v.is_nan())
    {
        return into_c_string(r#"{"error":"invalid bounds"}"#.into());
    }
    let Some(triplets) = csr_triplets(n, m, rptr, cidx, rval) else {
        return into_c_string(r#"{"error":"invalid CSR"}"#.into());
    };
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
        None => into_c_string(r#"{"feasible":null,"status":"NoIisFound"}"#.into()),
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
