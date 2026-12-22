"""Independent exact lower bounds on the HiGHS import. Reuse earlier witnesses."""

import csv
import gzip
import json
import math
import runpy
import sys
from fractions import Fraction
import highspy as hs
from bench92 import HERE, related, refs, source, bench
import certify
import prove
from order import signature as model_signature, variant

archive = HERE / "prices.json.gz"


def model(n):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(n))) != hs.HighsStatus.kError
    h.setOptionValue("threads", 1)
    h.setOptionValue("solve_relaxation", True)
    return h, h.getLp()


def discover():
    data = {}
    for n in related:
        h, p = model(n)
        h.setOptionValue("time_limit", 45.0)
        node = prove.tree(p, h, 0, {})
        data[n] = [bench.digest(source(n)), node]
        print(n, float(prove.verify(p, node, {})), flush=True)
        archive.write_bytes(
            gzip.compress(json.dumps(data, separators=(",", ":")).encode(), mtime=0)
        )


def bounded(h):
    h.ensureRowwise()
    p = h.getLp()
    a = p.a_matrix_
    s = a.start_
    idx = a.index_
    v = a.value_
    u = p.col_upper_
    lower = p.col_lower_
    lo = p.row_lower_
    hi = p.row_upper_
    assert all(z >= 0 for z in lower)
    # Upper endpoints from the original row sides. Integer rounding here
    # is outwards even on continuous variables.
    for k in range(7):
        for i in range(p.num_row_):
            for sign, rhs in ((1, hi[i]), (-1, -lo[i])):
                if not math.isfinite(rhs):
                    continue
                if any(
                    v[j] * sign < 0 and not math.isfinite(u[idx[j]])
                    for j in range(s[i], s[i + 1])
                ):
                    continue
                m = Fraction(rhs) - sum(
                    Fraction(float(v[j] * sign)) * Fraction(float(u[idx[j]]))
                    for j in range(s[i], s[i + 1])
                    if v[j] * sign < 0
                )
                for j in range(s[i], s[i + 1]):
                    if sign * v[j] > 0:
                        val = math.ceil(m / Fraction(float(v[j] * sign)))
                        if val <= 2**52:
                            assert val >= lower[idx[j]]
                            u[idx[j]] = min(u[idx[j]], val)
    h.ensureColwise()
    p = h.getLp()
    p.col_upper_ = u
    return p


def split_model(n):
    if n == "neos-820879":
        h = runpy.run_path(str(HERE.parent / "transfer91" / "integer.py"))["h"]
        h.setOptionValue("threads", 1)
        h.setOptionValue("solve_relaxation", True)
        return h, h.getLp()
    h, _ = model(n)
    h.setOptionValue("primal_feasibility_tolerance", 1e-9)
    h.setOptionValue("dual_feasibility_tolerance", 1e-10)
    return h, bounded(h)


def tighten(tree, minimum):
    import numpy as np

    h, p = split_model("rentacar")
    a = p.a_matrix_
    ss = a.start_
    col = np.repeat(np.arange(p.num_col_), np.diff(ss))
    ids = np.array(a.index_)
    vs = np.array(a.value_)
    lower = np.array(p.col_lower_)
    u = np.array(p.col_upper_)
    lo = np.array(p.row_lower_)
    hi = np.array(p.row_upper_)
    c = np.array(p.col_cost_)

    def visit(t, f):
        if len(t) > 1:
            for bit in (0, 1):
                visit(t[bit + 1], {**f, t[0]: bit})
            return
        # The floating estimate only prioritizes recomputation. Replay
        # checks every price vector against the original cost exactly.
        y = np.array(t[0], dtype=float) / float(prove.D)
        r = c - np.bincount(col, weights=vs * y[ids], minlength=len(c))
        ends = np.where(r >= 0, lower, u)
        for j, z in f.items():
            ends[j] = z
        estimate = np.sum(np.where(y > 0, lo, np.where(y < 0, hi, 0)) * y) + np.dot(
            r, ends
        )
        if estimate > minimum + 0.0002:
            return
        for j, b in f.items():
            h.changeColBounds(j, b, b)
        w = c.copy()
        for _ in range(12):
            for j in np.flatnonzero(u > 1e4):
                j = int(j)
                price = t[0]
                rc = Fraction(float(c[j])) * prove.D - sum(
                    Fraction(float(vs[k])) * price[ids[k]]
                    for k in range(ss[j], ss[j + 1])
                    if price[ids[k]]
                )
                if -prove.D / 100 < rc < 0 and -float(rc / prove.D) * u[j] > 1.0e-6:
                    w[j] -= max(1e-9, -float(rc / prove.D) * 2)
                    h.changeColCost(j, w[j])
            h.run()
            sol = h.getSolution()
            assert sol.dual_valid
            t[0] = [
                round(y * prove.D) if math.isfinite(left if y > 0 else right) else 0
                for y, left, right in zip(sol.row_dual, lo, hi, strict=True)
            ]
            if prove.price(p, t[0], f) >= minimum:
                break
        for j in f:
            h.changeColBounds(j, 0.0, 1.0)
        for j in np.flatnonzero(w != c):
            h.changeColCost(int(j), c[j])

    visit(tree, {})


def splits(discover):
    out = {}
    saved = prove.D
    try:
        for n, scale, cutoff in [
            ("neos-820879", saved, 24994.0001),
            ("rentacar", 1 << 68, 30356760.98345),
        ]:
            prove.D = scale
            h, p = split_model(n)
            path = HERE / (n + ".json.gz")
            if discover:
                if n == "rentacar":
                    certify.elastic(h, p)
                tree = certify.split(p, h, {}, cutoff)
                if n == "rentacar":
                    tighten(tree, 30356760.983493)
                path.write_bytes(
                    gzip.compress(
                        json.dumps(tree, separators=(",", ":")).encode(), mtime=0
                    )
                )
            tree = json.loads(gzip.decompress(path.read_bytes()))
            out[n] = prove.verify(p, tree, {})
            if n == "neos-820879":
                assert (
                    p.offset_ == 0
                    and all(c.is_integer() for c in p.col_cost_)
                    and all(t == hs.HighsVarType.kInteger for t in p.integrality_)
                )
                out[n] = math.ceil(out[n])
            print(n, certify.leaves(tree), "leaves", flush=True)
    finally:
        prove.D = saved
    return out


def replay():
    rows = [
        r
        for name in ["runs.csv", "short.csv", "layout.csv"]
        for r in csv.DictReader((HERE / name).open())
        if r["tag"] == "edge"
    ]
    old = HERE.parent / "transfer91"
    data = {}
    for version in [88, 89, 90, 91, 92]:
        data.update(
            json.loads(
                gzip.decompress(
                    (HERE.parent / f"transfer{version}" / "prices.json.gz").read_bytes()
                )
            )
        )
    extra = splits(False)
    total = count = 0
    for n in refs:
        part = [r for r in rows if r["instance"] == n]
        digest = bench.digest(source(n))
        assert part
        for r in part:
            path = variant(n, r["layout"]) if "layout" in r else source(n)
            assert r["sha256"] == bench.digest(path)
            if path != source(n):
                assert model_signature(path) == model_signature(source(n))
        claims = [Fraction(float(r["dual"])) for r in part if r["dual"]]
        count += len(claims)
        if n in extra:
            z = extra[n]
        elif n in ("Test3", "blend2", "manna81"):
            assert all(
                r["sha256"] == digest
                for r in csv.DictReader((old / "runs.csv").open())
                if r["instance"] == n
            )
            if n == "Test3":
                s = runpy.run_path(str(old / "rounding.py"))
                z = prove.verify(
                    s["h"].getLp(),
                    json.loads(gzip.decompress(s["archive"].read_bytes()))[2],
                    {},
                )
            else:
                script = {
                    "blend2": "proof",
                    "manna81": "components",
                }[n]
                z = runpy.run_path(str(old / (script + ".py")))["z"]
        elif n == "triptim2":
            h, p = model(n)
            scale = prove.D
            try:
                prove.D = 1 << 60
                grid = Fraction(0.001) * prove.D
                assert grid.denominator == 1
                y = [
                    {
                        "setsumw": -prove.D,
                        "setsumr": int(grid),
                        "setr#245": int(grid),
                    }.get(r, 0)
                    for r in p.row_names_
                ]
                z = prove.price(p, y)
            finally:
                prove.D = scale
        else:
            h, p = model(n)
            signature, node = data[n]
            assert digest == signature
            z = prove.verify(p, node, {})
            if float(p.offset_).is_integer() and all(
                not c or (float(c).is_integer() and t == hs.HighsVarType.kInteger)
                for c, t in zip(p.col_cost_, p.integrality_, strict=True)
            ):
                z = Fraction(math.ceil(z))
        covers = sum(z >= v for v in claims)
        total += covers
        print(n, "lower", float(z), "covers", covers, "of", len(claims), flush=True)
    print(total, "of", count, "finite bounds in", len(rows), "candidate calls")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if "--splits" in sys.argv:
        splits(True)
    elif "--discover" in sys.argv:
        discover()
    else:
        replay()
