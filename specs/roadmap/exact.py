"""Enumerate all orders and all depot breaks, with no pricing assumptions."""

import csv
import math
import random
import subprocess
import sys
import time
from itertools import permutations

from ortools.sat.python import cp_model

if not __debug__:
    raise RuntimeError("Replay needs assertions")


def brute(c, dem, cap):
    n = len(dem)
    opt = math.inf
    for order in permutations(range(n)):
        for bits in range(1 << (n - 1)):
            prev = n
            cost = load = 0
            for k, i in enumerate(order):
                if k and bits & (1 << (k - 1)):
                    cost += c[prev][n]
                    prev = n
                    load = 0
                load += dem[i]
                if load > cap:
                    break
                cost += c[prev][i]
                prev = i
            else:
                opt = min(opt, c[prev][n] + cost)
    return opt


def cp(c, d, cap):
    m = cp_model.CpModel()
    # CP-SAT reserves node zero for the depot.
    nodes = range(len(d) + 1)
    arcs = {(i, j): m.new_bool_var("") for i in nodes for j in nodes if i != j}
    m.add_multiple_circuit([(i, j, v) for (i, j), v in arcs.items()])
    loads = [0] + [m.new_int_var(q, cap, "") for q in d]
    for (i, j), v in arcs.items():
        if j:
            m.add(loads[j] >= loads[i] + d[j - 1]).only_enforce_if(v)
    m.minimize(sum(c[i - 1][j - 1] * v for (i, j), v in arcs.items()))
    solver = cp_model.CpSolver()
    solver.parameters.num_workers = 1
    t = time.perf_counter()
    status = solver.solve(m)
    elapsed = time.perf_counter() - t
    assert status == cp_model.OPTIMAL
    return solver.objective_value, elapsed


w = csv.writer(sys.stdout, lineterminator="\n")
w.writerow(
    "case n optimum cp_s before_lb before_ub before_nodes before_s after_lb after_ub after_nodes after_s".split()
)
for case in range(20):
    rng = random.Random(case)
    n = 4 + case % 4
    cap = 6 + case % 3
    d = [rng.randint(1, 4) for _ in range(n)]
    coords = [(rng.randrange(100), rng.randrange(100)) for _ in range(n + 1)]
    c = [[round(math.dist(i, j)) for j in coords] for i in coords]
    opt = brute(c, d, cap)
    z, elapsed = cp(c, d, cap)
    assert z == opt
    row = [case, n, opt, elapsed]
    data = " ".join(map(str, [n, cap, *d, *sum(c, [])])).encode()
    for name in ["before", "after"]:
        result = (
            subprocess.check_output(
                ["tmp/roadmap/exact-" + name], input=data, timeout=4
            )
            .decode()
            .strip()
            .split(",")
        )
        lb, ub = map(int, result[:2])
        assert lb <= opt <= ub, (case, name, lb, opt, ub)
        if name == "after":
            assert lb == ub == opt
        row.extend(result)
    w.writerow(row)
