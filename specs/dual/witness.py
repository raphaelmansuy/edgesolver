"""Decimal-exact checks on the regression instances and an independent CP-SAT proof."""

import hashlib
import json
import subprocess
import sys
from fractions import Fraction
from pathlib import Path

from ortools.sat.python import cp_model

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "roadmap"))
from campaign import digest, linear_models


def read(path):
    # Deliberately restricted MPS subset. Refuse unknown sections and bounds.
    rows = {}
    cols = set()
    upper = {}
    rhs = {}
    kinds = {}
    in_integer = False
    for line in path.read_text().splitlines():
        if not line.strip() or line.startswith("*"):
            continue
        a = line.split()
        if not line[0].isspace():
            section = a[0]
            assert section in {"NAME", "ROWS", "COLUMNS", "RHS", "BOUNDS", "ENDATA"}
        elif section == "ROWS":
            kind, name = a
            assert kind in {"N", "E", "L"} and name not in rows
            kinds[name] = kind
            rows[name] = {}
        elif section == "COLUMNS" and a[1] == "'MARKER'":
            assert a[2] in ["'INTORG'", "'INTEND'"]
            in_integer = a[2] == "'INTORG'"
        elif section in {"COLUMNS", "RHS"}:
            assert len(a) in (3, 5)
            for name, value in zip(a[1::2], a[2::2]):
                if section == "RHS":
                    assert name not in rhs and kinds[name] != "N"
                    rhs[name] = Fraction(value)
                else:
                    assert in_integer and a[0] not in rows[name]
                    cols.add(a[0])
                    rows[name][a[0]] = Fraction(value)
        else:
            assert section == "BOUNDS" and a[0] in {"LI", "UP"} and a[2] in cols
            if a[0] == "LI":
                assert Fraction(a[3]) == 0
            else:
                assert Fraction(a[3]) == 1
                upper[a[2]] = 1
    (obj,) = [key for key, v in kinds.items() if v == "N"]
    return (
        cols,
        upper,
        rows.pop(obj),
        [(kinds[r], terms, rhs.get(r, 0)) for r, terms in rows.items()],
    )


def prove(cols, upper, c, rows):
    # The nonbinary variables occur in singleton columns and have finite
    # implied upper bounds from their equality and the binary boxes.
    model = cp_model.CpModel()
    variables = {j: model.new_bool_var(j) for j in sorted(upper)}
    for j in sorted(cols - upper.keys()):
        ((_, a, b),) = [row for row in rows if j in row[1]]
        assert a[j] == -2 and all(k == j or k in upper for k in a)
        cap = (sum(max(0, v) for k, v in a.items() if k != j) - b) // 2
        variables[j] = model.new_int_var(0, int(cap), j)

    def expression(a):
        assert all(v == int(v) for v in a.values())
        return sum(int(v) * variables[j] for j, v in a.items())

    for kind, a, b in rows:
        assert kind == "E" and b == int(b)
        model.add(expression(a) == int(b))
    model.minimize(expression(c))
    solver = cp_model.CpSolver()
    solver.parameters.num_workers = 1
    solver.parameters.max_time_in_seconds = 10
    assert solver.solve(model) == cp_model.OPTIMAL
    return solver.objective_value


def objective(cols, upper, c, rows, x):
    assert set(x) == cols and all(int(v) == v and v >= 0 for v in x.values())
    assert all(x[j] <= u for j, u in upper.items())

    def value(a):
        return sum(v * x[j] for j, v in a.items())

    for kind, a, b in rows:
        assert value(a) <= b if kind == "L" else value(a) == b
    z = value(c)
    return z


def replay():
    for filename in ["witness", "portfolio"]:
        records = json.loads(Path(__file__).with_name(filename + ".json").read_text())[
            "models"
        ]
        for name, data in records.items():
            path = linear_models()[name]
            assert digest(path) == data["sha256"]
            model = read(path)
            assert [w["seed"] for w in data["assignments"]] == [0, 1]
            for w in data["assignments"]:
                z = objective(*model, w["x"])
                assert str(z) == w["exact"] and float(z) == w["objective"]
            if name == "enlight_hard":
                assert prove(*model) == data["cp_sat"] == z
            print(filename, name, "verified")


def verify(name, binary):
    path = linear_models()[name]
    cols, upper, c, rows = read(path)
    data = dict(sha256=digest(path), rows=len(rows), assignments=[])
    if name == "enlight_hard":
        data["cp_sat"] = prove(cols, upper, c, rows)
    for seed in [0, 1]:
        proc = subprocess.run(
            [binary, path, "hxTimeLimit=2", f"hxSeed={seed}"],
            capture_output=True,
            check=True,
            timeout=15,
        )
        res = json.loads(proc.stdout, parse_float=Fraction)
        x = res["decisions"]
        z = objective(cols, upper, c, rows, x)
        assert abs(z - res["objective"]) <= Fraction(1, 10**6)
        if "cp_sat" in data:
            assert (
                res["status"] == "Optimal" and z == res["dual_bound"] == data["cp_sat"]
            )
        data["assignments"].append(
            dict(
                seed=seed,
                exact=str(z),
                objective=float(z),
                x={k: int(v) for k, v in x.items()},
            )
        )
    return data


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    if sys.argv[1:] == ["--replay"]:
        replay()
        sys.exit(0)
    binary = (
        Path(sys.argv[1]) if len(sys.argv) > 1 else Path("target/release/edgesolver")
    )
    print(
        json.dumps(
            dict(
                binary=hashlib.sha256(binary.read_bytes()).hexdigest(),
                models={
                    k: verify(k, binary)
                    for k in ["gen-ip054", "gen-ip002", "enlight_hard"]
                },
            ),
            indent=2,
        )
    )
