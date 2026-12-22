"""Independent lower certificate on the original truss.

Use rational centered force modes, exact rank and integer enclosures.
No pivots, witnesses or prices are imported from EdgeSolver.
"""

from fractions import Fraction as F
from itertools import product
from math import ceil, floor, inf
from run78 import TARGETS
from model import model

A = (2, 10, 25, 100, 200)
U = 10**14
CAP = 32648114282798900000  # 326481.142827989


def check():
    rows, cost, bits, _ = model(TARGETS[0])
    assert {j for j, v in cost.items() if v} == {f"x_{i}" for i in range(210)}
    D = F(0.7071067811865476)
    s = F(rows[1008][1])
    assert 0 < s < F("0.028")
    data = []
    # Verify all member laws and the transpose relation geometrically.
    for j in range(210):
        q, y, x, w = [f"{p}_{j}" for p in ("q", "sigma", "x", "psi")]
        z = [f"z_{j}_{t}" for t in range(4)]
        phi = [f"phi_{j}_{t}" for t in range(4)]
        inc = (8, 15, 75, 100)
        assert bits.issuperset(z)
        assert rows[j] == (-2, -2, {x: -1, **dict(zip(z, inc))})
        for t in range(3):
            assert rows[210 + j * 3 + t] == (0, inf, {z[t]: 1, z[t + 1]: -1})
        assert rows[1008 + j] == (-inf, s, {y: 1}) and rows[1218 + j] == (
            -s,
            inf,
            {y: 1},
        )
        col = {f"d{i}": r[q] for i, (_, _, r) in enumerate(rows[840:1008]) if q in r}
        assert rows[1428 + j] == (0, 0, {w: -1, **col})
        E = F(rows[1638 + j][2][w])
        assert E > 0 and rows[1638 + j] == (0, 0, {y: -1, w: E})
        assert rows[1848 + j] == (0, 0, {q: -1, y: 2, **dict(zip(phi, inc))})
        beta = -F(rows[2058 + j][2][x])
        assert beta > 0 and rows[2058 + j] == (-inf, 0, {x: -beta, y: -1})
        for t, (b, p) in enumerate(zip(z, phi)):
            start = 2268 + 16 * j + 4 * t
            assert rows[start : start + 4] == [
                (-inf, 0, {p: 1, b: -s}),
                (0, inf, {p: 1, b: s}),
                (-inf, s, {p: 1, b: s, y: -1}),
                (-s, inf, {p: 1, b: -s, y: -1}),
            ]
        i, k = divmod(j, 5)
        load = F(0.1) / 2
        a = [
            -(83 - 2 * i) * load,
            load / D,
            load if i == 41 else F(0),
            -load / D,
            (83 - 2 * i) * load,
        ][k]
        b = 1 / D if k in (1, 3) else F(-1)
        data.append((a, b, E, beta, F(cost[x])))
    pivots = {}
    for lo, hi, r in rows[840:1008]:
        assert lo == hi
        v = {int(name.removeprefix("q_")): F(c) for name, c in r.items()}
        assert all(f"q_{j}" in r for j in v)
        assert sum(c * data[j][0] for j, c in v.items()) == lo
        residual = [F(0)] * 42
        for j, c in v.items():
            i, k = divmod(j, 5)
            residual[i] += c * data[j][1]
            if k == 2 and i < 41:
                residual[i + 1] -= c
        assert not any(residual)
        while v:
            j = min(v)
            if j not in pivots:
                pivots[j] = {k: t / v[j] for k, t in v.items()}
                break
            h = v[j]
            for k, t in pivots[j].items():
                v[k] = v.get(k, 0) - h * t
                if not v[k]:
                    del v[k]
    # Each mode has a distinct private diagonal, so these 42 span the kernel.
    assert len(pivots) == 168
    assert all(data[j] == data[2] for j in range(2, 205, 5))
    assert data[2][4] == 30
    return s, data


def divlo(x, a, b):
    assert 0 < a <= b
    return x * U // (b if x >= 0 else a)


def divhi(x, a, b):
    return -divlo(-x, a, b)


def local(s, data, i):
    # Exact private contributions to the virtual work, scaled by E_link.
    def options(j):
        a, b, e, beta, c = data[j]
        for v in A:
            lower_limit, h = sorted(((-v * min(s, beta * v) - a) / b, (v * s - a) / b))
            assert j % 5 != 0 or -10 <= lower_limit <= h <= 10
            f = b * data[2][2] / (v * e)
            yield floor(lower_limit * U), ceil(h * U), f * a, f * b, c * v

    idx = [5 * i + k for k in range(5) if k != 2 or i == 41]
    radius = ceil(U * s) * (1 + (0 < i < 41))
    out = []
    for values in product(*(options(j) for j in idx)):
        low, high, h, k, c = zip(*values)
        lower_limit = max(low)
        r = min(high)
        if lower_limit > r:
            continue
        a = sum(h) * U
        b = sum(k) * U
        assert b > 0
        lower_limit = max(lower_limit, floor((-radius - a) * U / b))
        r = min(r, ceil((radius - a) * U / b))
        if lower_limit <= r:
            out.append(
                (
                    floor(U * sum(c)),
                    lower_limit,
                    r,
                    floor(a),
                    ceil(a),
                    floor(b),
                    ceil(b),
                )
            )
    return sorted(out)


def suffix(panels, limit, links):
    # Condition the retained choices on existence of a design below CAP.
    # All other cells and all links cost at least their separate minima.
    base = sum(p[0][0] for p in panels) + 41 * links[0][0]
    table = []
    for i in reversed(range(42)):
        cur = []
        for price, lower_limit, r, a, b, m, n in panels[i]:
            if base + price - panels[i][0][0] >= CAP:
                break
            best = 0 if i == 41 else CAP
            # z=(t_i+t_{i+1})/v must satisfy the two local work equations.
            low = -b + (-max(m * r, n * r)) // U
            high = -a - min(m * lower_limit, n * lower_limit) // U
            if i < 41:
                for w, x, y, left, right, *_ in table[-1]:
                    if w + links[0][0] >= best:
                        break
                    for c, v, z in links:
                        if (
                            max(-limit, low - limit * (i > 0), left) * v
                            <= min(r + y, min(z, high + limit * (i > 0), right) * v)
                            and lower_limit + x
                            <= min(z, high + limit * (i > 0), right) * v
                        ):
                            best = min(best, w + c)
                            break
            outside = limit * (i < 41)
            if best < CAP:
                cur.append(
                    (
                        price + best,
                        lower_limit,
                        r,
                        low - outside,
                        high + outside,
                        price,
                        a,
                        b,
                        m,
                        n,
                    )
                )
        table.append(sorted(cur))
    return table[::-1]


def verify():
    s, data = check()
    limit = ceil(U * s)
    links = [(30 * v * U, v, ceil(U * min(s, data[2][3] * v))) for v in A]
    panels = [local(s, data, i) for i in range(42)]
    H = suffix(panels, limit, links)
    print("truss suffix", H[0][0][0] / U, flush=True)
    paths = {0: (-10 * U, 10 * U, 0, 0, 0, 0, 0)}
    peak = 0
    for i, panel in enumerate(H):
        new = {}
        mn = H[i + 1][0][0] if i < 41 else 0
        for lower_limit, h, p1, p2, q1, q2, w in paths.values():
            for price, L, R, _, _, cost, a, b, m, n in panel:
                if w + price >= CAP:
                    break
                left = max(lower_limit, L)
                right = min(h, R)
                if left > right:
                    continue
                g1 = a + p1
                g2 = b + p2
                m1 = m + q1
                m2 = n + q2
                total = w + cost
                if i == 41:
                    assert left > divhi(-g1, m1, m2) or right < divlo(-g2, m1, m2)
                    continue
                for c, v, z in links:
                    if total + c + mn >= CAP:
                        break
                    low = max(left, divlo(-z - g2, m1, m2))
                    high = min(right, divhi(limit - g1, m1, m2))
                    if low > high:
                        continue
                    y1 = U + v * m1
                    y2 = U + v * m2
                    t1 = max(-v * g2 + (-max(y1 * high, y2 * high)) // U, -10 * U)
                    t2 = min(-v * g1 - min(y1 * low, y2 * low) // U, 10 * U)
                    if t1 > t2:
                        continue
                    p = divlo(-g2, y1, y2)
                    r = divhi(-g1, y1, y2)
                    q = m1 * U // y1
                    d = -((-m2 * U) // y2)
                    key = (
                        max(-U // 3, t1) * 1200 // U,
                        min(U // 3, t2) * 1200 // U,
                        p * 8000 // U,
                        q * 800 // U,
                    )
                    if key not in new:
                        new[key] = (t1, t2, p, r, q, d, total + c)
                    else:
                        u, j, k, o, e, f, w0 = new[key]
                        new[key] = (
                            min(u, t1),
                            max(j, t2),
                            min(k, p),
                            max(o, r),
                            min(e, q),
                            max(f, d),
                            min(w0, total + c),
                        )
        paths = new
        peak = max(peak, len(paths))
    print("truss peak", peak)
    return F(CAP, U)


if __name__ == "__main__":
    print(verify())


def witness(point, lower):
    """Rebuild elastic displacements from the integer areas over Q."""
    rows, cost, bits, _ = model(TARGETS[0])
    x = {}
    mat = [{} for _ in range(168)]
    rhs = [F(v) for v, _, _ in rows[840:1008]]
    cols = []
    for j in range(210):
        v = int(point[f"x_{j}"])
        assert v in A
        x[f"x_{j}"] = v
        col = {
            int(k[1:]): F(a) for k, a in rows[1428 + j][2].items() if k.startswith("d")
        }
        e = F(rows[1638 + j][2][f"psi_{j}"])
        cols.append((col, e, v))
        for i, a in col.items():
            for k, b in col.items():
                mat[i][k] = mat[i].get(k, 0) + v * e * a * b
    for i, row in enumerate(mat):
        for k in range(i + 1, len(mat)):
            if not mat[k].get(i):
                continue
            f = mat[k][i] / row[i]
            for h, v in row.items():
                mat[k][h] = mat[k].get(h, 0) - f * v
                if not mat[k][h]:
                    del mat[k][h]
            rhs[k] -= f * rhs[i]
    for i in reversed(range(168)):
        row = mat[i]
        x[f"d{i}"] = (
            rhs[i] - sum(v * x[f"d{k}"] for k, v in row.items() if k != i)
        ) / row[i]
    for j, (col, e, v) in enumerate(cols):
        strain = sum(a * x[f"d{i}"] for i, a in col.items())
        stress = e * strain
        x[f"psi_{j}"] = strain
        x[f"sigma_{j}"] = stress
        x[f"q_{j}"] = v * stress
        for t in range(4):
            z = int(t < A.index(v))
            x[f"z_{j}_{t}"] = z
            x[f"phi_{j}_{t}"] = z * stress
    assert x.keys() == cost.keys() and all(x[j] in (0, 1) for j in bits)
    for lower_limit, h, r in rows:
        assert lower_limit <= sum(F(a) * x[j] for j, a in r.items()) <= h
    import highspy as hs
    from run78 import source

    h = hs.Highs()
    h.silent()
    h.readModel(str(source(TARGETS[0])))
    lp = h.getLp()
    for j, lower_limit, u, t in zip(
        lp.col_names_, lp.col_lower_, lp.col_upper_, lp.integrality_
    ):
        assert float(lower_limit) <= x[j] <= float(u)
        assert t == hs.HighsVarType.kContinuous or j in bits
    obj = sum(F(c) * x[j] for j, c in cost.items())
    # Any possible value is 30 times an integer plus diagonal cost
    # times an integer in [0,200 * number of diagonals].
    (diag,) = [F(v) for v in set(cost.values()) if v not in (0, 30)]
    assert obj == min(
        diag * i + 30 * ceil((lower - diag * i) / 30)
        for i in range(1 + 200 * list(cost.values()).count(diag))
    )
    print("exact binary64-input optimum", obj, float(obj))
