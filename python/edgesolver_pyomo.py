"""
Drop-In Pyomo-Compatible Python Interface for EdgeSolver (`python/edgesolver_pyomo.py`).

Allows any Python or Pyomo user to solve `.lp`, `.mps`, `.nl`, or `.fzn` models via
EdgeSolver with zero external Python dependencies (plus optional VIPR proof export):

    from python.edgesolver_pyomo import EdgeSolverInterface
    solver = EdgeSolverInterface()
    res = solver.solve_file("model.lp", time_limit=5.0, proof_path="out.vipr")
    # Or directly on a Pyomo ConcreteModel:
    # res = solver.solve_pyomo(pyomo_model, time_limit=5.0)
"""
import json
import os
import shutil
import subprocess
import tempfile
from typing import Any, Dict, Optional


class EdgeSolverInterface:
    """Zero-dependency Python & Pyomo drop-in wrapper around `edgesolver`."""

    def __init__(self, executable: Optional[str] = None):
        if executable:
            self.exe = executable
        else:
            local = os.path.join(
                os.path.dirname(os.path.dirname(os.path.abspath(__file__))),
                "target",
                "release",
                "edgesolver",
            )
            self.exe = local if os.path.isfile(local) else (shutil.which("edgesolver") or "edgesolver")

    def solve_file(
        self,
        path: str,
        time_limit: Optional[float] = None,
        seed: int = 0,
        proof_path: Optional[str] = None,
    ) -> Dict[str, Any]:
        cmd = [self.exe, path, f"hxSeed={seed}"]
        if time_limit is not None:
            cmd.append(f"hxTimeLimit={time_limit}")
        if proof_path is not None:
            cmd.extend(["--proof", proof_path])
        out = subprocess.check_output(cmd, text=True)
        return json.loads(out)

    def solve_pyomo(
        self,
        model: Any,
        time_limit: Optional[float] = None,
        seed: int = 0,
        fmt: str = "nl",
    ) -> Dict[str, Any]:
        """Export a Pyomo `ConcreteModel` to `.nl` or `.lp`, solve with EdgeSolver, and load primal values back."""
        suffix = ".nl" if fmt == "nl" else ".lp"
        with tempfile.TemporaryDirectory() as td:
            fpath = os.path.join(td, f"pyomo_model{suffix}")
            model.write(fpath, io_options={"symbolic_solver_labels": True})
            res = self.solve_file(fpath, time_limit=time_limit, seed=seed)
            decs = res.get("decisions") or {}
            if decs:
                for var in model.component_data_objects(ctype=type(next(iter(model.component_objects())))):
                    name = var.name
                    if name in decs:
                        var.set_value(decs[name])
            return res
