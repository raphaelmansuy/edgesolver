"""
Zero-Copy Native Python Binding for EdgeSolver (`edgesolver`):
Passes NumPy CSR buffers directly to `libedgesolver_capi` via C pointers with ZERO text/MPS serialization!
Supports LP/MILP solving (`solve_csr`), Minimal IIS Conflict Refinement (`compute_iis_csr`),
and HXM/MPS solving.
"""
from __future__ import annotations

import ctypes
import json
import os
import platform
from pathlib import Path
from typing import Any, Dict, Optional, Tuple

import numpy as np

_STATUS_MAP = {0: "Optimal", 1: "Feasible", 2: "Infeasible", 3: "Unknown"}


def _find_library() -> Path:
    env_p = os.environ.get("EDGESOLVER_CAPI_LIB")
    if env_p and Path(env_p).is_file():
        return Path(env_p)
    ext = {"Darwin": "dylib", "Windows": "dll"}.get(platform.system(), "so")
    prefix = "" if ext == "dll" else "lib"
    repo_root = Path(__file__).resolve().parents[2]
    candidates = [
        repo_root / "bindings" / "c-abi" / "target" / "release" / f"{prefix}edgesolver_capi.{ext}",
        repo_root / "target" / "release" / f"{prefix}edgesolver_capi.{ext}",
    ]
    for p in candidates:
        if p.is_file():
            return p
    raise FileNotFoundError(
        f"Could not find {prefix}edgesolver_capi.{ext}. Build it via: "
        "cargo build --release --manifest-path bindings/c-abi/Cargo.toml"
    )


class _Lib:
    _inst: Optional[ctypes.CDLL] = None

    @classmethod
    def get(cls) -> ctypes.CDLL:
        if cls._inst is not None:
            return cls._inst
        lib = ctypes.CDLL(str(_find_library()))
        lib.edgesolver_free_string.argtypes = [ctypes.c_void_p]
        lib.edgesolver_free_string.restype = None

        c_f64_p = ctypes.POINTER(ctypes.c_double)
        c_u32_p = ctypes.POINTER(ctypes.c_uint32)
        c_u8_p = ctypes.POINTER(ctypes.c_uint8)
        lib.edgesolver_solve_csr_f64.argtypes = [
            ctypes.c_size_t, ctypes.c_size_t, ctypes.c_size_t, ctypes.c_double,
            c_f64_p, c_f64_p, c_f64_p, c_f64_p, c_f64_p, c_u8_p,
            c_u32_p, c_u32_p, c_f64_p,
            ctypes.c_int64, ctypes.c_uint64,
            c_f64_p, c_f64_p, c_f64_p, c_f64_p,
        ]
        lib.edgesolver_solve_csr_f64.restype = ctypes.c_int32

        lib.edgesolver_compute_iis_csr_json.argtypes = [
            ctypes.c_size_t, ctypes.c_size_t, ctypes.c_size_t,
            c_f64_p, c_f64_p, c_f64_p, c_f64_p, c_u8_p,
            c_u32_p, c_u32_p, c_f64_p, ctypes.c_int64,
        ]
        lib.edgesolver_compute_iis_csr_json.restype = ctypes.c_void_p
        cls._inst = lib
        return lib


def solve_csr(
    c: np.ndarray,
    lx: np.ndarray,
    ux: np.ndarray,
    row_ptr: np.ndarray,
    col_idx: np.ndarray,
    row_val: np.ndarray,
    lc: np.ndarray,
    uc: np.ndarray,
    is_int: Optional[np.ndarray] = None,
    c0: float = 0.0,
    time_limit_s: Optional[float] = None,
    seed: int = 0,
) -> Dict[str, Any]:
    """Solve an LP or MILP directly from contiguous NumPy CSR arrays (ZERO serialization!)."""
    lib = _Lib.get()
    c_a = np.ascontiguousarray(c, dtype=np.float64)
    lx_a = np.ascontiguousarray(lx, dtype=np.float64)
    ux_a = np.ascontiguousarray(ux, dtype=np.float64)
    lc_a = np.ascontiguousarray(lc, dtype=np.float64)
    uc_a = np.ascontiguousarray(uc, dtype=np.float64)
    rp_a = np.ascontiguousarray(row_ptr, dtype=np.uint32)
    ci_a = np.ascontiguousarray(col_idx, dtype=np.uint32)
    rv_a = np.ascontiguousarray(row_val, dtype=np.float64)
    int_a = (
        np.ascontiguousarray(is_int, dtype=np.uint8)
        if is_int is not None
        else np.zeros(len(c_a), dtype=np.uint8)
    )
    n, m, nnz = len(c_a), len(lc_a), len(rv_a)
    x_out = np.zeros(n, dtype=np.float64)
    obj_out = ctypes.c_double(0.0)
    dual_out = ctypes.c_double(0.0)
    viol_out = ctypes.c_double(0.0)
    t_ms = -1 if time_limit_s is None else int(max(0.0, time_limit_s) * 1000.0)

    c_f64_p = ctypes.POINTER(ctypes.c_double)
    c_u32_p = ctypes.POINTER(ctypes.c_uint32)
    c_u8_p = ctypes.POINTER(ctypes.c_uint8)
    code = lib.edgesolver_solve_csr_f64(
        n, m, nnz, float(c0),
        c_a.ctypes.data_as(c_f64_p),
        lx_a.ctypes.data_as(c_f64_p),
        ux_a.ctypes.data_as(c_f64_p),
        lc_a.ctypes.data_as(c_f64_p),
        uc_a.ctypes.data_as(c_f64_p),
        int_a.ctypes.data_as(c_u8_p),
        rp_a.ctypes.data_as(c_u32_p),
        ci_a.ctypes.data_as(c_u32_p),
        rv_a.ctypes.data_as(c_f64_p),
        t_ms, int(seed),
        x_out.ctypes.data_as(c_f64_p),
        ctypes.byref(obj_out),
        ctypes.byref(dual_out),
        ctypes.byref(viol_out),
    )
    if code < 0:
        raise ValueError(f"edgesolver_solve_csr_f64 returned error code {code}")
    return {
        "status": _STATUS_MAP.get(code, "Unknown"),
        "x": x_out,
        "objective": obj_out.value,
        "dual_bound": dual_out.value,
        "violation": viol_out.value,
    }


def compute_iis_csr(
    lx: np.ndarray,
    ux: np.ndarray,
    row_ptr: np.ndarray,
    col_idx: np.ndarray,
    row_val: np.ndarray,
    lc: np.ndarray,
    uc: np.ndarray,
    is_int: Optional[np.ndarray] = None,
    time_limit_s: Optional[float] = 5.0,
) -> Dict[str, Any]:
    """Compute a verified Minimal Irreducible Inconsistent Subsystem (IIS) from NumPy CSR arrays."""
    lib = _Lib.get()
    lx_a = np.ascontiguousarray(lx, dtype=np.float64)
    ux_a = np.ascontiguousarray(ux, dtype=np.float64)
    lc_a = np.ascontiguousarray(lc, dtype=np.float64)
    uc_a = np.ascontiguousarray(uc, dtype=np.float64)
    rp_a = np.ascontiguousarray(row_ptr, dtype=np.uint32)
    ci_a = np.ascontiguousarray(col_idx, dtype=np.uint32)
    rv_a = np.ascontiguousarray(row_val, dtype=np.float64)
    int_a = (
        np.ascontiguousarray(is_int, dtype=np.uint8)
        if is_int is not None
        else np.zeros(len(lx_a), dtype=np.uint8)
    )
    n, m, nnz = len(lx_a), len(lc_a), len(rv_a)
    t_ms = -1 if time_limit_s is None else int(max(0.0, time_limit_s) * 1000.0)
    c_f64_p = ctypes.POINTER(ctypes.c_double)
    c_u32_p = ctypes.POINTER(ctypes.c_uint32)
    c_u8_p = ctypes.POINTER(ctypes.c_uint8)
    ptr = lib.edgesolver_compute_iis_csr_json(
        n, m, nnz,
        lx_a.ctypes.data_as(c_f64_p),
        ux_a.ctypes.data_as(c_f64_p),
        lc_a.ctypes.data_as(c_f64_p),
        uc_a.ctypes.data_as(c_f64_p),
        int_a.ctypes.data_as(c_u8_p),
        rp_a.ctypes.data_as(c_u32_p),
        ci_a.ctypes.data_as(c_u32_p),
        rv_a.ctypes.data_as(c_f64_p),
        t_ms,
    )
    try:
        raw = ctypes.cast(ptr, ctypes.c_char_p).value.decode("utf-8")
    finally:
        lib.edgesolver_free_string(ptr)
    return json.loads(raw)


__all__ = ["solve_csr", "compute_iis_csr"]
