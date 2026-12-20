"""Small differential tests with independently computable optima."""

import csv
import random
import sys
import tempfile
from itertools import product
from pathlib import Path
from time import perf_counter

import numpy as np
from campaign import run
from ortools.sat.python import cp_model as cp
from pyscipopt import Model
from scipy.optimize import minimize


def edges(src, suffix, case):
    with tempfile.TemporaryDirectory() as folder:
        p = Path(folder) / ("model." + suffix)
        p.write_text(src)
        for label, path in [
            ("before", "tmp/roadmap/before"),
            ("after", "target/release/edgesolver"),
        ][:: (-1) ** case]:
            d, t = run([path, p, "hxTimeLimit=1", "hxNbThreads=1"], 1)
            yield label, t, d


def differences(case):
    rng = random.Random(case)
    # Permute a chain with strict and non-strict order, then add a redundant
    # inequality or a reverse arc. Enumerate even the inconsistent cases.
    names = list(range(5))
    rng.shuffle(names)
    arcs = [(i, j, rng.randrange(2)) for i, j in zip(names, names[1:])]
    arcs.append((names[-1], names[0], 1) if case % 4 == 0 else (names[0], names[3], 0))
    first = case % 3
    maximize = case % 2 == 0
    target = names[-1] if not maximize else names[0]

    def feasible(x):
        return (
            all(0 <= v <= 4 and int(v) == v for v in x)
            and x[names[0]] >= first
            and all(x[i] + d <= x[j] for i, j, d in arcs)
        )

    opt = (max if maximize else min)(
        (x[target] for x in product(range(5), repeat=5) if feasible(x)), default=None
    )
    src = "".join(f"var 0..4: x{i} :: output_var;\n" for i in names)
    src += "".join(
        f'constraint int_{"lt" if d else "le"}(x{i},x{j});\n' for i, j, d in arcs
    )
    src += f"constraint int_lin_le([-1], [x{names[0]}], {-first});\n"
    src += f'solve {"maximize" if maximize else "minimize"} x{target};\n'
    m = cp.CpModel()
    v = [m.new_int_var(0, 4, f"x{i}") for i in range(5)]
    for i, j, d in arcs:
        m.add(v[i] + d <= v[j])
    m.add(v[names[0]] >= first)
    (m.maximize if maximize else m.minimize)(v[target])
    s = cp.CpSolver()
    s.parameters.num_workers = 1
    t = perf_counter()
    status = s.solve(m)
    elapsed = perf_counter() - t
    assert (
        status == cp.INFEASIBLE
        if opt is None
        else status == cp.OPTIMAL
        and s.objective_value == opt
        and feasible([s.value(a) for a in v])
    )
    yield "cp", case, "CP-SAT", elapsed, s.status_name(status), opt, opt, 0, 0
    for label, t, d in edges(src, "fzn", case):
        if opt is None:
            assert d["status"] == "Infeasible", (case, d)
        else:
            x = [d["decisions"][f"x{i}"] for i in range(5)]
            assert (
                d["status"] == "Optimal"
                and feasible(x)
                and x[target] == opt
                and d["objectives"] == [opt]
            ), (case, d)
        yield "cp", case, label, t, d["status"], opt, opt, 0, 0


def continuous(case):
    n = 2 ** (3 + case % 5)
    a = 0.5 + 0.25 * case
    # Pair equations force the mean to a. Strict convexity gives a unique
    # minimizer. The projected gradient is the alternating sum.
    src = f"""function model() {{
        x[i in 0...{n}] <- float(-2,4);
        for [i in 0...{n-1}] {{ constraint x[i]+x[i+1]=={2*a}; }}
        minimize sum[i in 0...{n}](x[i]*x[i]);
    }}"""

    def check(label, t, status, x, obj):
        err = max(0, -2 - min(x), max(x) - 4, max(abs(x[:-1] + x[1:] - 2 * a)))
        stationarity = abs(2 * (x[::2] - x[1::2]).sum()) / n
        assert (
            abs(x @ x - obj) < 1e-6
            and err < 1e-6
            and abs(obj - n * a * a) < 1e-5
            and stationarity < 1e-6
        ), (label, case, err, obj, stationarity)
        return "nlp", case, label, t, status, obj, n * a * a, err, stationarity

    A = (np.eye(n) + np.eye(n, k=1))[:-1]
    t = perf_counter()
    sol = minimize(
        lambda x: x @ x,
        np.zeros(n),
        jac=lambda x: 2 * x,
        bounds=[(-2, 4)] * n,
        constraints=[dict(type="eq", fun=lambda x: A @ x - 2 * a, jac=lambda x: A)],
        method="SLSQP",
        options=dict(ftol=1e-10),
    )
    assert sol.success
    yield check("SLSQP", perf_counter() - t, sol.message, sol.x, sol.fun)
    for label, t, d in edges(src, "hxm", case):
        yield check(
            label,
            t,
            d["status"],
            np.array([d["decisions"][f"x[{i}]"] for i in range(n)]),
            d["objectives"][0],
        )


def mixed(case):
    a = 0.75 + 0.25 * (case % 6)
    b = 7 + case * 5
    # Extra columns deliberately place the nonlinear factors past index 48.
    n = 50 if case >= 8 else 0
    extra = " ".join(f"z{i} <- float(0,1);" for i in range(n))
    src = f"""function model() {{
        {extra}
        x <- int(1,12); y <- float(1,12);
        constraint x*y>={b};
        minimize x+{a}*y{''.join(f' + z{i}' for i in range(n))};
    }}"""
    opt = min(i + a * max(1, b / i) for i in range(1, 13) if 12 * i >= b)

    def check(label, t, status, x, y, z, obj):
        err = max(
            0,
            1 - x,
            x - 12,
            1 - y,
            y - 12,
            b - x * y,
            abs(x - round(x)),
            -min(z, default=0),
            max(z, default=0) - 1,
        )
        assert (
            abs(x + a * y + sum(z) - obj) < 1e-6
            and err <= 1e-6
            and abs(obj - opt) < 1e-5
        ), (case, label, status, x, y, err, obj, opt)
        return "minlp", case, label, t, status, obj, opt, err, None

    m = Model()
    m.hideOutput()
    x = m.addVar("x", "I", lb=1, ub=12)
    y = m.addVar("y", "C", lb=1, ub=12)
    z = [m.addVar(lb=0, ub=1) for _ in range(n)]
    m.addCons(x * y >= b)
    m.setObjective(x + a * y + sum(z))
    t = perf_counter()
    m.optimize()
    yield check(
        "SCIP",
        perf_counter() - t,
        m.getStatus(),
        m.getVal(x),
        m.getVal(y),
        [m.getVal(j) for j in z],
        m.getObjVal(),
    )
    for label, t, d in edges(src, "hxm", case):
        v = d["decisions"]
        yield check(
            label,
            t,
            d["status"],
            v["x"],
            v["y"],
            [v[f"z{i}"] for i in range(n)],
            d["objectives"][0],
        )


if __name__ == "__main__":
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        "domain case solver seconds status objective optimum violation projected_gradient".split()
    )
    for fn, count in [(differences, 48), (continuous, 10), (mixed, 16)]:
        for case in range(count):
            w.writerows(fn(case))
