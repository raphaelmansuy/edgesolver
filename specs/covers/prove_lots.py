"""Independent integer exclusion check for the tr12-30 witness.

No EdgeSolver code, stored tree, floating point LP results or reference
optimum are required. Use Python with the original MPS and points.json.
"""

import sys
import json
from fractions import Fraction
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "joint"))
from check_points import verify  # noqa: E402

# Arbitrary nonnegative search potentials in thousandths. They only
# control enumeration order/pruning. Derived by rounding the prices of
# the independent interval LP. Check the proof conditions below.
P = [
    2959,
    746,
    0,
    0,
    91,
    0,
    0,
    37,
    0,
    0,
    0,
    6,
    0,
    0,
    0,
    0,
    4,
    0,
    156,
    33,
    0,
    95,
    0,
    29,
    170,
    0,
    222,
    176,
    0,
    0,
]
Q = 1000
N = 12
T = 30


def data(path):
    # Match the exact decimal MPS to balances, gating, and capacity.
    # Extra constraints can be ignored because this checks a relaxation.
    rows = {}
    bounds = {}
    columns = {}
    integers = set()
    inside = False
    for line in path.read_text().splitlines():
        if not line or line.startswith("*"):
            continue
        k, *v = line.split()
        if not line[0].isspace():
            section = k
        elif section == "ROWS":
            rows[v[0]] = (k, {})
        elif section == "COLUMNS":
            if v[0] == "'MARKER'":
                inside = v[1] == "'INTORG'"
                continue
            if inside:
                integers.add(k)
            j = columns.setdefault(k, len(columns))
            for name, value in zip(v[::2], v[1::2], strict=True):
                assert j not in rows[name][1]
                rows[name][1][j] = Fraction(value)
        elif section == "RHS":
            for name, value in zip(v[::2], v[1::2], strict=True):
                bounds[name] = Fraction(value)
        elif section == "BOUNDS":
            assert k == "UP" and Fraction(v[2]) == 1
    assert len(rows) == 751 and len(columns) == 1080
    assert {columns[k] for k in integers} == set(range(360))
    all_rows = [
        (sense, coef, bounds.get(name, 0)) for name, (sense, coef) in rows.items()
    ]
    sense, c, offset = all_rows.pop(0)
    assert sense == "N" and offset == 0
    assert all(v >= 0 and int(v) == v and j < 720 for j, v in c.items())
    cap = []
    for t in range(T):
        sense, weights, b = all_rows[720 + t]
        assert sense == "L" and int(b) == b and b >= 0
        assert all(w >= 0 and int(w) == w for w in weights.values())
        cap.append(int(b))
    products = []
    for i in range(N):
        demand = []
        h = int(c[360 + i])
        charge = []
        load = []
        for t in range(T):
            r = T * i + t
            switch = t * N + i
            flow = 720 + r
            stock = 360 + switch
            eq = {flow: 1, stock: -1}
            if t:
                eq[stock - N] = 1
            sense, terms, d = all_rows[r]
            assert sense == "E" and terms == eq and d >= 0 and int(d) == d
            sense, terms, b = all_rows[360 + r]
            assert (
                sense == "L"
                and b == 0
                and terms[flow] == 1
                and terms[switch] < 0
                and len(terms) == 2
            )
            assert c[stock] == h and h >= 1
            weights = all_rows[720 + t][1]
            assert weights[flow] == 1
            demand.append(int(d))
            charge.append(int(c[switch]))
            load.append(int(weights[switch]))
        products.append((demand, h, charge, load))
    return products, cap


def exclude(products, cap, target):
    # Enumerate dates of successive open setups. A negative date code
    # denotes the first open setup. Otherwise retain whether the previous
    # setup is one period earlier or at least two periods earlier.
    assert len(P) == T and all(p >= 0 for p in P) and max(P[1:]) <= Q
    options = {}
    lower = -sum(p * b for p, b in zip(P, cap))
    for i, (d, h, c, g) in enumerate(products):
        future = [0] * (T + 1)
        for t in reversed(range(T)):
            choices = []
            for stop in range(t + 1, T + 1):
                amount = sum(d[t:stop])
                hold = h * sum((j - t) * d[j] for j in range(t, stop))
                weight = g[t] + amount
                val = (c[t] + hold) * Q + P[t] * weight + future[stop]
                code = stop if stop == t + 1 else stop + T + 1
                choices.append((val, weight, amount, code))
            if d[t] == 0:
                choices.append((future[t + 1], 0, 0, -t - 2))
            future[t] = min(a[0] for a in choices)
            options[i, t] = sorted((z - future[t], w, v, u) for z, w, v, u in choices)
        lower += future[0]
    states = {((-1,) * N, 0): lower}
    counts = []
    for t in range(T):
        new = {}
        for (key, free), value in states.items():
            due = []
            for i, a in enumerate(key):
                if (a < 0 and -a - 1 == t) or (a >= 0 and a % (T + 1) == t):
                    rate = 10**9 if a < 0 else products[i][1] * (1 + a // (T + 1))
                    due.append((rate, i))
            due.sort()
            after = list(key)
            transfers = []

            def visit(j, weight, cost):
                if j < len(due):
                    rate, i = due[j]
                    for gap, w, v, code in options[i, t]:
                        if cost + gap >= target:
                            break
                        if code < 0 and key[i] >= 0:
                            continue
                        after[i] = code
                        if key[i] >= 0:
                            transfers.append((rate, v))
                        visit(j + 1, weight + w, cost + gap)
                        if key[i] >= 0:
                            transfers.pop()
                    return
                extra = weight - cap[t]
                if t <= 1 and extra > free:
                    return
                cost -= P[t] * extra
                need = max(0, extra)
                for rate, v in transfers:
                    if not need:
                        break
                    qty = min(need, v)
                    cost += rate * Q * qty
                    need -= qty
                if need or cost >= target:
                    return
                state = (tuple(after), -extra if t == 0 else 0)
                if cost < new.get(state, target):
                    new[state] = cost

            visit(0, 0, value)
        states = new
        counts.append(len(new))
        print(t, len(new), file=sys.stderr, flush=True)
        if not new:
            break
    assert not states, "A cheaper relaxed schedule remains"
    return counts


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    path = Path(sys.argv[1])
    point = json.loads((HERE / "points.json").read_text())["tr12-30"]
    z, err = verify(path, point)
    assert err == 0 and z == int(z)
    counts = exclude(*data(path), int(z) * Q)
    print(
        json.dumps(
            dict(
                sha256=point["sha256"], objective=int(z), states_below_objective=counts
            ),
            indent=2,
        )
    )
