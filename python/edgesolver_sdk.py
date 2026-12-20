"""Zero-dependency Enterprise Python Modeling SDK for EdgeSolver (CPU + Apple Silicon Metal GPU).

Provides:
  1. `EdgeModel` & `Expr`: Full Hexaly-equivalent Pythonic expression-DAG modeling API
     supporting bool/int/float/list/interval variables, nonlinear math, routing partitions,
     scheduling, composite models, MINLP, and automatic HXM compilation.
  2. `Model`: Fast native MPS builder for large LP / MILP models (CPU Dual/Sparse Simplex,
     4-thread Strong-Branching B&C, or Apple Silicon Metal GPU rPDHG).
  3. `solve_hxm`, `solve_mps`, `solve_maxcut_gpu`: Direct high-performance backends.
  4. `explain_infeasibility`: Automated deletion-filter IIS (Irreducible Infeasible Subset)
     conflict diagnostic for infeasible HXM models.
  5. `export_report_html`: Zero-dependency standalone interactive HTML/SVG Optimization
     Studio report (KPI cards, SVG route maps for VRP/PDPTW, SVG Gantt charts for scheduling).

Example:
    from python.edgesolver_sdk import EdgeModel
    m = EdgeModel()
    y = m.bool_var("y")
    x = m.float_var(0.0, 10.0, "x")
    m.constraint(x <= 8.0 * y)
    m.maximize(12.0 * x - x * x - 15.0 * y)
    res = m.solve(time_limit=2)
    assert res["status"] == "Optimal"
"""

from __future__ import annotations

import ctypes
import html
import json
import pathlib
import re
import subprocess
import sys
import tempfile
from typing import Any, Iterable

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEFAULT_BIN = ROOT / "target" / "release" / "edgesolver"
DEFAULT_METAL_BIN = ROOT / "target" / "release" / "edgesolver-metal"
_LIB_EXT = ".dylib" if sys.platform == "darwin" else (".dll" if sys.platform == "win32" else ".so")
DEFAULT_CAPI_LIB = ROOT / "target" / "release" / f"libedgesolver_capi{_LIB_EXT}"
_CAPI: ctypes.CDLL | None = None
_CAPI_CHECKED = False


def _load_capi() -> ctypes.CDLL | None:
    global _CAPI, _CAPI_CHECKED
    if _CAPI_CHECKED:
        return _CAPI
    _CAPI_CHECKED = True
    if not DEFAULT_CAPI_LIB.exists():
        return None
    try:
        lib = ctypes.CDLL(str(DEFAULT_CAPI_LIB))
        lib.edgesolver_version.restype = ctypes.c_char_p
        lib.edgesolver_free_string.argtypes = [ctypes.c_void_p]
        lib.edgesolver_solve_hxm_json.argtypes = [
            ctypes.c_char_p,
            ctypes.c_char_p,
            ctypes.c_int64,
            ctypes.c_int32,
            ctypes.c_uint64,
        ]
        lib.edgesolver_solve_hxm_json.restype = ctypes.c_void_p
        lib.edgesolver_solve_mps_json.argtypes = [ctypes.c_char_p, ctypes.c_int64, ctypes.c_uint64]
        lib.edgesolver_solve_mps_json.restype = ctypes.c_void_p
        _CAPI = lib
    except OSError:
        _CAPI = None
    return _CAPI


def _consume_c_json(lib: ctypes.CDLL, ptr: int) -> dict[str, Any]:
    try:
        raw = ctypes.cast(ptr, ctypes.c_char_p).value.decode("utf-8")
    finally:
        lib.edgesolver_free_string(ptr)
    parsed = json.loads(raw)
    if "error" in parsed:
        raise RuntimeError(f"edgesolver C-ABI error: {parsed['error']}")
    return parsed


def solve_hxm(
    source_or_path: str | pathlib.Path,
    *,
    input_file: str | pathlib.Path | None = None,
    params: dict[str, Any] | None = None,
    time_limit: float | None = None,
    threads: int | None = None,
    seed: int | None = None,
    in_process: bool = True,
    binary: pathlib.Path = DEFAULT_BIN,
) -> dict[str, Any]:
    """Run EdgeSolver on an HXM source string or file path (in-process C-ABI when available, else CLI)."""
    p = pathlib.Path(source_or_path)
    is_file = len(str(source_or_path)) < 512 and p.exists() and p.is_file()
    if in_process and not params and binary == DEFAULT_BIN:
        lib = _load_capi()
        if lib is not None:
            src_text = p.read_text() if is_file else str(source_or_path)
            in_bytes = pathlib.Path(input_file).read_bytes() if input_file is not None else None
            tl_ms = int(time_limit * 1000) if time_limit is not None else -1
            ptr = lib.edgesolver_solve_hxm_json(
                src_text.encode("utf-8"),
                in_bytes,
                tl_ms,
                int(threads or 0),
                int(seed or 0),
            )
            return _consume_c_json(lib, ptr)
    with tempfile.TemporaryDirectory() as td:
        model_path = p if is_file else pathlib.Path(td) / "model.hxm"
        if not is_file:
            model_path.write_text(str(source_or_path))
        cmd = [str(binary), str(model_path)]
        if input_file is not None:
            cmd.append(f"inFileName={input_file}")
        if time_limit is not None:
            cmd.append(f"hxTimeLimit={int(time_limit)}")
        if threads is not None:
            cmd.append(f"hxNbThreads={int(threads)}")
        if seed is not None:
            cmd.append(f"hxSeed={int(seed)}")
        if params:
            for k, v in params.items():
                cmd.append(f"{k}={v}")
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            raise RuntimeError(f"edgesolver failed: {proc.stderr.strip()}")
        return json.loads(proc.stdout)


def solve_mps(
    mps_path: str | pathlib.Path,
    *,
    time_limit: float | None = None,
    seed: int | None = None,
    gpu: bool = False,
    tol: float = 1e-4,
    in_process: bool = True,
    binary: pathlib.Path = DEFAULT_BIN,
    metal_binary: pathlib.Path = DEFAULT_METAL_BIN,
) -> dict[str, Any]:
    """Solve a standard .mps LP or MILP in-process via C-ABI, via CLI, or on Apple Silicon Metal GPU."""
    if not gpu and in_process and binary == DEFAULT_BIN:
        lib = _load_capi()
        if lib is not None:
            tl_ms = int(time_limit * 1000) if time_limit is not None else -1
            ptr = lib.edgesolver_solve_mps_json(
                pathlib.Path(mps_path).read_bytes(),
                tl_ms,
                int(seed or 0),
            )
            return _consume_c_json(lib, ptr)
    if gpu:
        cmd = [str(metal_binary), "lp", str(mps_path), str(tol), str(time_limit or 30.0)]
    else:
        cmd = [str(binary), str(mps_path)]
        if time_limit is not None:
            cmd.append(f"hxTimeLimit={time_limit}")
        if seed is not None:
            cmd.append(f"hxSeed={int(seed)}")
    proc = subprocess.run(cmd, capture_output=True, text=True)
    if proc.returncode != 0:
        raise RuntimeError(f"edgesolver failed: {proc.stderr.strip()}")
    return json.loads(proc.stdout)


def solve_maxcut_gpu(
    graph_or_edges: str | pathlib.Path | tuple[int, list[tuple[int, int, int]]],
    *,
    time_limit: float = 1.0,
    replicas: int = 512,
    metal_binary: pathlib.Path = DEFAULT_METAL_BIN,
) -> dict[str, Any]:
    """Solve weighted Max-Cut / Ising Spin Glass on Apple Silicon Metal GPU (Hybrid PT + Steepest Tabu)."""
    with tempfile.TemporaryDirectory() as td:
        if isinstance(graph_or_edges, tuple):
            n, edges = graph_or_edges
            gp = pathlib.Path(td) / "graph.txt"
            lines = [f"{n} {len(edges)}"] + [f"{u} {v} {w}" for u, v, w in edges]
            gp.write_text("\n".join(lines) + "\n")
        else:
            gp = pathlib.Path(graph_or_edges)
        cmd = [str(metal_binary), "maxcut", str(gp), str(time_limit), str(replicas)]
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode != 0:
            raise RuntimeError(f"edgesolver-metal maxcut failed: {proc.stderr.strip()}")
        return json.loads(proc.stdout)


# ---------------------------------------------------------------------------
# Full Hexaly-Equivalent Pythonic Expression-DAG Modeling API (EdgeModel / Expr)
# ---------------------------------------------------------------------------


def _fmt_num(x: int | float | bool) -> str:
    if isinstance(x, bool):
        return "1" if x else "0"
    if isinstance(x, int):
        return str(x)
    return repr(float(x))


class Expr:
    """Symbolic expression node compiling cleanly to Hexaly Modeler (.hxm)."""

    __slots__ = ("code",)

    def __init__(self, code: str) -> None:
        self.code = code

    def __str__(self) -> str:
        return self.code

    def __repr__(self) -> str:
        return f"Expr({self.code!r})"

    @staticmethod
    def wrap(x: Expr | int | float | bool) -> Expr:
        return x if isinstance(x, Expr) else Expr(_fmt_num(x))

    def __add__(self, other: Any) -> Expr:
        return Expr(f"({self.code} + {Expr.wrap(other).code})")

    def __radd__(self, other: Any) -> Expr:
        return Expr(f"({Expr.wrap(other).code} + {self.code})")

    def __sub__(self, other: Any) -> Expr:
        return Expr(f"({self.code} - {Expr.wrap(other).code})")

    def __rsub__(self, other: Any) -> Expr:
        return Expr(f"({Expr.wrap(other).code} - {self.code})")

    def __mul__(self, other: Any) -> Expr:
        return Expr(f"({self.code} * {Expr.wrap(other).code})")

    def __rmul__(self, other: Any) -> Expr:
        return Expr(f"({Expr.wrap(other).code} * {self.code})")

    def __truediv__(self, other: Any) -> Expr:
        return Expr(f"({self.code} / {Expr.wrap(other).code})")

    def __rtruediv__(self, other: Any) -> Expr:
        return Expr(f"({Expr.wrap(other).code} / {self.code})")

    def __pow__(self, other: Any) -> Expr:
        return Expr(f"pow({self.code}, {Expr.wrap(other).code})")

    def __neg__(self) -> Expr:
        return Expr(f"(-({self.code}))")

    def __abs__(self) -> Expr:
        return Expr(f"abs({self.code})")

    def __le__(self, other: Any) -> Expr:
        return Expr(f"({self.code} <= {Expr.wrap(other).code})")

    def __ge__(self, other: Any) -> Expr:
        return Expr(f"({self.code} >= {Expr.wrap(other).code})")

    def __lt__(self, other: Any) -> Expr:
        return Expr(f"({self.code} < {Expr.wrap(other).code})")

    def __gt__(self, other: Any) -> Expr:
        return Expr(f"({self.code} > {Expr.wrap(other).code})")

    def eq(self, other: Any) -> Expr:
        return Expr(f"({self.code} == {Expr.wrap(other).code})")

    def ne(self, other: Any) -> Expr:
        return Expr(f"({self.code} != {Expr.wrap(other).code})")


class EdgeModel:
    """Universal Pythonic optimization model builder (LP, MILP, NLP, MINLP, Routing, Scheduling, Composite)."""

    def __init__(self, name: str = "ZZMODEL") -> None:
        self.name = name
        self._input_lines: list[str] = []
        self._model_lines: list[str] = []
        self._objectives: list[tuple[str, str]] = []
        self._counter = 0

    def _fresh(self, prefix: str) -> str:
        self._counter += 1
        return f"{prefix}_{self._counter}"

    def add_data_1d(self, name: str, values: Iterable[int | float]) -> str:
        for i, v in enumerate(values):
            self._input_lines.append(f"    {name}[{i}] = {_fmt_num(v)};")
        return name

    def add_data_2d(self, name: str, matrix: Iterable[Iterable[int | float]]) -> str:
        for i, row in enumerate(matrix):
            for j, v in enumerate(row):
                self._input_lines.append(f"    {name}[{i}][{j}] = {_fmt_num(v)};")
        return name

    def bool_var(self, name: str | None = None) -> Expr:
        v = name or self._fresh("b")
        self._model_lines.append(f"    {v} <- bool();")
        return Expr(v)

    def int_var(self, lo: int, hi: int, name: str | None = None) -> Expr:
        v = name or self._fresh("i")
        self._model_lines.append(f"    {v} <- int({int(lo)}, {int(hi)});")
        return Expr(v)

    def float_var(self, lo: float, hi: float, name: str | None = None) -> Expr:
        v = name or self._fresh("x")
        self._model_lines.append(f"    {v} <- float({_fmt_num(lo)}, {_fmt_num(hi)});")
        return Expr(v)

    def list_var(self, n: int, name: str | None = None) -> Expr:
        v = name or self._fresh("lst")
        self._model_lines.append(f"    {v} <- list({int(n)});")
        return Expr(v)

    def interval_var(self, lo: int, hi: int, name: str | None = None) -> Expr:
        v = name or self._fresh("iv")
        self._model_lines.append(f"    {v} <- interval({int(lo)}, {int(hi)});")
        return Expr(v)

    # Functional expression helpers
    @staticmethod
    def sum(exprs: Iterable[Expr | int | float]) -> Expr:
        items = [Expr.wrap(e).code for e in exprs]
        if not items:
            return Expr("0")
        return Expr(f"sum({', '.join(items)})")

    @staticmethod
    def min(*exprs: Expr | int | float) -> Expr:
        return Expr(f"min({', '.join(Expr.wrap(e).code for e in exprs)})")

    @staticmethod
    def max(*exprs: Expr | int | float) -> Expr:
        return Expr(f"max({', '.join(Expr.wrap(e).code for e in exprs)})")

    @staticmethod
    def sqrt(x: Expr | float) -> Expr:
        return Expr(f"sqrt({Expr.wrap(x).code})")

    @staticmethod
    def exp(x: Expr | float) -> Expr:
        return Expr(f"exp({Expr.wrap(x).code})")

    @staticmethod
    def log(x: Expr | float) -> Expr:
        return Expr(f"log({Expr.wrap(x).code})")

    @staticmethod
    def sin(x: Expr | float) -> Expr:
        return Expr(f"sin({Expr.wrap(x).code})")

    @staticmethod
    def cos(x: Expr | float) -> Expr:
        return Expr(f"cos({Expr.wrap(x).code})")

    @staticmethod
    def iif(cond: Expr, yes: Expr | float, no: Expr | float) -> Expr:
        return Expr(f"({cond.code} ? {Expr.wrap(yes).code} : {Expr.wrap(no).code})")

    @staticmethod
    def count(lst: Expr) -> Expr:
        return Expr(f"count({lst.code})")

    @staticmethod
    def start(iv: Expr) -> Expr:
        return Expr(f"start({iv.code})")

    @staticmethod
    def end(iv: Expr) -> Expr:
        return Expr(f"end({iv.code})")

    def partition(self, lists: list[Expr]) -> None:
        self._model_lines.append(
            f"    constraint partition({', '.join(l.code for l in lists)});"
        )

    def constraint(self, expr: Expr) -> None:
        self._model_lines.append(f"    constraint {expr.code};")

    def minimize(self, expr: Expr | float) -> None:
        self._objectives.append(("minimize", Expr.wrap(expr).code))

    def maximize(self, expr: Expr | float) -> None:
        self._objectives.append(("maximize", Expr.wrap(expr).code))

    def to_hxm(self) -> str:
        parts: list[str] = []
        if self._input_lines:
            parts.append("function input() {\n" + "\n".join(self._input_lines) + "\n}\n")
        body = list(self._model_lines)
        for sense, code in self._objectives:
            body.append(f"    {sense} {code};")
        parts.append("function model() {\n" + "\n".join(body) + "\n}\n")
        return "\n".join(parts)

    def solve(
        self,
        *,
        time_limit: int = 5,
        threads: int = 4,
        seed: int = 1,
        binary: pathlib.Path = DEFAULT_BIN,
    ) -> dict[str, Any]:
        return solve_hxm(
            self.to_hxm(),
            time_limit=time_limit,
            threads=threads,
            seed=seed,
            binary=binary,
        )


# ---------------------------------------------------------------------------
# Diagnostics: Automated Deletion-Filter IIS (Irreducible Infeasible Subset)
# ---------------------------------------------------------------------------


def explain_infeasibility(
    hxm_source: str,
    *,
    time_limit_per_check: int = 1,
    binary: pathlib.Path = DEFAULT_BIN,
) -> dict[str, Any]:
    """Compute an Irreducible Infeasible Subset (IIS) of `constraint ...;` lines in an HXM model.

    Uses the classic Chinneck deletion filter: drops each constraint tentatively; if the model
    remains Infeasible, keeps it dropped; otherwise marks it as essential to the conflict.
    """
    lines = hxm_source.splitlines()
    con_indices = [
        idx for idx, line in enumerate(lines) if re.match(r"^\s*constraint\b", line)
    ]
    base = solve_hxm(hxm_source, time_limit=time_limit_per_check, binary=binary)
    if base["status"] != "Infeasible":
        return {"infeasible": False, "status": base["status"], "iis_lines": [], "iis_constraints": []}

    active = set(con_indices)
    for idx in con_indices:
        active.remove(idx)
        cand_src = "\n".join(
            l if (i not in con_indices or i in active) else f"// [IIS-dropped] {l}"
            for i, l in enumerate(lines)
        )
        res = solve_hxm(cand_src, time_limit=time_limit_per_check, binary=binary)
        if res["status"] != "Infeasible":
            active.add(idx)  # Essential to infeasibility!

    iis_sorted = sorted(active)
    return {
        "infeasible": True,
        "total_constraints": len(con_indices),
        "iis_size": len(iis_sorted),
        "iis_lines": [i + 1 for i in iis_sorted],
        "iis_constraints": [lines[i].strip() for i in iis_sorted],
    }


# ---------------------------------------------------------------------------
# Interactive Zero-Dependency HTML/SVG Optimization Studio Report Exporter
# ---------------------------------------------------------------------------


def export_report_html(
    solution: dict[str, Any],
    out_path: str | pathlib.Path,
    *,
    title: str = "EdgeSolver Optimization Report",
    routes: list[list[int]] | None = None,
    coords: dict[int, tuple[float, float]] | None = None,
    depot_coord: tuple[float, float] = (0.0, 0.0),
    tasks: list[tuple[str, int, float, float]] | None = None,
) -> pathlib.Path:
    """Generate a standalone interactive HTML/SVG report (KPIs + Route Map / Gantt Chart)."""
    status = html.escape(str(solution.get("status", "Unknown")))
    method = html.escape(str(solution.get("method", "edgesolver")))
    objs = solution.get("objectives", [solution.get("objective")])
    lb = solution.get("lower_bound", solution.get("dual_bound"))
    viol = solution.get("violation", 0.0)
    gap_str = "N/A"
    if lb is not None and objs and isinstance(objs[0], (int, float)) and abs(objs[0]) > 1e-9:
        gap_str = f"{abs(objs[0] - lb) / abs(objs[0]) * 100.0:.2f}%"

    svg_blocks: list[str] = []
    palette = [
        "#2563eb", "#dc2626", "#16a34a", "#d97706", "#7c3aed",
        "#0891b2", "#db2777", "#65a30d", "#ea580c", "#4f46e5",
    ]

    if routes and coords:
        all_pts = [depot_coord] + list(coords.values())
        xs = [p[0] for p in all_pts]
        ys = [p[1] for p in all_pts]
        min_x, max_x = min(xs), max(xs)
        min_y, max_y = min(ys), max(ys)
        span_x = max(max_x - min_x, 1.0)
        span_y = max(max_y - min_y, 1.0)
        w, h, pad = 760, 440, 36

        def tx(px: float) -> float:
            return pad + (px - min_x) / span_x * (w - 2 * pad)

        def ty(py: float) -> float:
            return h - pad - (py - min_y) / span_y * (h - 2 * pad)

        elems: list[str] = []
        for r_i, seq in enumerate(routes):
            if not seq:
                continue
            col = palette[r_i % len(palette)]
            pts = [depot_coord] + [coords[c] for c in seq if c in coords] + [depot_coord]
            poly = " ".join(f"{tx(x):.1f},{ty(y):.1f}" for x, y in pts)
            elems.append(
                f'<polyline points="{poly}" fill="none" stroke="{col}" stroke-width="2" opacity="0.85"/>'
            )
            for c in seq:
                if c in coords:
                    cx, cy = tx(coords[c][0]), ty(coords[c][1])
                    elems.append(
                        f'<circle cx="{cx:.1f}" cy="{cy:.1f}" r="4.2" fill="{col}" stroke="#fff" stroke-width="1">'
                        f"<title>Stop {c} (Route {r_i + 1})</title></circle>"
                    )
        dx, dy = tx(depot_coord[0]), ty(depot_coord[1])
        elems.append(
            f'<rect x="{dx - 6:.1f}" y="{dy - 6:.1f}" width="12" height="12" fill="#0f172a" stroke="#fbbf24" stroke-width="2">'
            f"<title>Depot</title></rect>"
        )
        svg_blocks.append(
            f'<h2>Vehicle Route Map ({sum(1 for r in routes if r)} Active Routes)</h2>'
            f'<svg viewBox="0 0 {w} {h}" class="viz">{"".join(elems)}</svg>'
        )

    if tasks:
        machines = sorted({t[1] for t in tasks})
        m_map = {m_id: idx for idx, m_id in enumerate(machines)}
        max_end = max((t[3] for t in tasks), default=1.0)
        w, row_h, pad_l, pad_t = 760, 28, 70, 24
        h = pad_t + len(machines) * row_h + 24
        elems = []
        for idx, m_id in enumerate(machines):
            y = pad_t + idx * row_h
            elems.append(
                f'<text x="8" y="{y + 18}" font-size="12" fill="#475569">M{m_id}</text>'
                f'<line x1="{pad_l}" y1="{y + row_h}" x2="{w - 16}" y2="{y + row_h}" stroke="#e2e8f0"/>'
            )
        scale = (w - pad_l - 20) / max(max_end, 1e-6)
        for idx, (label, m_id, s, e) in enumerate(tasks):
            y = pad_t + m_map[m_id] * row_h + 4
            x0 = pad_l + s * scale
            bw = max((e - s) * scale, 2.0)
            col = palette[idx % len(palette)]
            elems.append(
                f'<rect x="{x0:.1f}" y="{y}" width="{bw:.1f}" height="{row_h - 8}" rx="3" fill="{col}" opacity="0.88">'
                f"<title>{html.escape(label)}: [{s:.1f}, {e:.1f}] on M{m_id}</title></rect>"
            )
        svg_blocks.append(
            f'<h2>Schedule Gantt Chart (Makespan = {max_end:.2f})</h2>'
            f'<svg viewBox="0 0 {w} {h}" class="viz">{"".join(elems)}</svg>'
        )

    doc = f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>{html.escape(title)}</title>
<style>
body{{font-family:system-ui,-apple-system,sans-serif;max-width:860px;margin:28px auto;padding:0 18px;color:#0f172a;background:#f8fafc}}
h1{{margin:0 0 16px;font-size:22px}} h2{{font-size:16px;margin:24px 0 8px;color:#334155}}
.kpis{{display:grid;grid-template-columns:repeat(auto-fit,minmax(145px,1fr));gap:10px}}
.card{{background:#fff;border:1px solid #e2e8f0;border-radius:10px;padding:12px 14px}}
.k{{font-size:11px;text-transform:uppercase;letter-spacing:.05em;color:#64748b}}
.v{{font-size:19px;font-weight:700;margin-top:4px}}
.viz{{width:100%;background:#fff;border:1px solid #e2e8f0;border-radius:10px}}
</style></head><body>
<h1>{html.escape(title)}</h1>
<div class="kpis">
  <div class="card"><div class="k">Status</div><div class="v">{status}</div></div>
  <div class="card"><div class="k">Objective(s)</div><div class="v">{html.escape(str(objs))}</div></div>
  <div class="card"><div class="k">Certified Bound</div><div class="v">{html.escape(str(lb))}</div></div>
  <div class="card"><div class="k">Optimality Gap</div><div class="v">{gap_str}</div></div>
  <div class="card"><div class="k">Violation</div><div class="v">{viol}</div></div>
  <div class="card"><div class="k">Method</div><div class="v">{method}</div></div>
</div>
{"".join(svg_blocks)}
</body></html>
"""
    p = pathlib.Path(out_path)
    p.write_text(doc)
    return p


# ---------------------------------------------------------------------------
# Fast Native MPS Builder for Large LP / MILP (CPU or Metal GPU)
# ---------------------------------------------------------------------------


class Model:
    """Ergonomic Pythonic builder for LP / MILP models solved via EdgeSolver's MPS backend."""

    def __init__(self, name: str = "PYMODEL") -> None:
        self.name = name
        self.maximize = False
        self._vars: list[tuple[str, float, float, bool]] = []
        self._obj: dict[str, float] = {}
        self._cons: list[tuple[str, str, dict[str, float], float]] = []

    def add_var(
        self,
        name: str,
        lb: float = 0.0,
        ub: float = float("inf"),
        *,
        integer: bool = False,
        binary: bool = False,
    ) -> str:
        if binary:
            lb, ub, integer = 0.0, 1.0, True
        self._vars.append((name, lb, ub, integer))
        return name

    def set_objective(self, terms: dict[str, float], *, maximize: bool = False) -> None:
        self.maximize = maximize
        self._obj = dict(terms)

    def add_constraint(
        self, terms: dict[str, float], sense: str, rhs: float, name: str | None = None
    ) -> None:
        assert sense in ("<=", ">=", "=="), f"invalid sense {sense}"
        cname = name or f"C{len(self._cons)}"
        self._cons.append((cname, sense, dict(terms), rhs))

    def to_mps(self) -> str:
        sense_map = {"<=": "L", ">=": "G", "==": "E"}
        lines = [
            f"NAME          {self.name}",
            "OBJSENSE",
            " MAX" if self.maximize else " MIN",
            "ROWS",
            " N  OBJ",
        ]
        for cname, sense, _, _ in self._cons:
            lines.append(f" {sense_map[sense]}  {cname}")
        lines.append("COLUMNS")
        by_var: dict[str, list[tuple[str, float]]] = {v[0]: [] for v in self._vars}
        for vname, coef in self._obj.items():
            if coef != 0.0:
                by_var[vname].append(("OBJ", coef))
        for cname, _, terms, _ in self._cons:
            for vname, coef in terms.items():
                if coef != 0.0:
                    by_var[vname].append((cname, coef))
        in_int = False
        for vname, _, _, is_int in self._vars:
            if is_int and not in_int:
                lines.append("    MARK0000  'MARKER'                 'INTORG'")
                in_int = True
            elif not is_int and in_int:
                lines.append("    MARK0001  'MARKER'                 'INTEND'")
                in_int = False
            entries = by_var[vname] or [("OBJ", 0.0)]
            for rname, val in entries:
                lines.append(f"    {vname}  {rname}  {val}")
        if in_int:
            lines.append("    MARK0001  'MARKER'                 'INTEND'")
        lines.append("RHS")
        for cname, _, _, rhs in self._cons:
            lines.append(f"    RHS1  {cname}  {rhs}")
        lines.append("BOUNDS")
        for vname, lb, ub, is_int in self._vars:
            if is_int and lb == 0.0 and ub == 1.0:
                lines.append(f" BV BND1  {vname}")
            else:
                if lb == float("-inf"):
                    lines.append(f" MI BND1  {vname}")
                else:
                    lines.append(f" LO BND1  {vname}  {lb}")
                if ub < float("inf"):
                    lines.append(f" UP BND1  {vname}  {ub}")
        lines.append("ENDATA\n")
        return "\n".join(lines)

    def solve(
        self, *, time_limit: float = 10.0, seed: int = 0, gpu: bool = False
    ) -> dict[str, Any]:
        with tempfile.TemporaryDirectory() as td:
            mp = pathlib.Path(td) / "model.mps"
            mp.write_text(self.to_mps())
            return solve_mps(mp, time_limit=time_limit, seed=seed, gpu=gpu)
