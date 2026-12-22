"""Independent LP witnesses. Exact arithmetic on the HiGHS binary64 import."""

import csv
import gzip
import json
import math
import sys
from fractions import Fraction as Q
import highspy as hs
from bench88 import HERE, source, bench

MODELS = (
    "transportmoment",
    "msc98-ip",
    "ab69-40-100",
    "core2536-691",
    "2club200v15p5scn",
    "nsrand-ipx",
)
D = 10**12


def price(p, y, fixed=None):
    assert len(y) == p.num_row_ and all(type(v) is int for v in y)
    assert p.sense_ == hs.ObjSense.kMinimize
    a = p.a_matrix_
    assert a.format_ == hs.MatrixFormat.kColwise
    ix, v, ptr = a.index_, a.value_, a.start_

    def term(cost, lo, hi):
        if not cost:
            return 0
        endpoint = lo if cost > 0 else hi
        if not math.isfinite(endpoint):
            raise ArithmeticError("wrong sign at infinity")
        return cost * Q(float(endpoint))

    z = Q(float(p.offset_)) * D
    z += sum(
        term(r, lower, u)
        for r, lower, u in zip(y, p.row_lower_, p.row_upper_, strict=True)
    )
    for j, (c, lower, u) in enumerate(
        zip(p.col_cost_, p.col_lower_, p.col_upper_, strict=True)
    ):
        r = Q(float(c)) * D
        for k in range(ptr[j], ptr[j + 1]):
            if y[ix[k]]:
                r -= Q(float(v[k])) * y[ix[k]]
        if fixed and j in fixed:
            lower = u = fixed[j]
        z += term(r, lower, u)
    return z / D


def tree(p, h, depth, fixed):
    h.run()
    sol = h.getSolution()
    assert sol.dual_valid
    if depth:
        xs = sol.col_value
        j = min(
            (j for j in range(p.num_col_) if j not in fixed),
            key=lambda j: abs(xs[j] - 0.5),
        )
        out = [j]
        for bit in (0, 1):
            h.changeColBounds(j, bit, bit)
            out.append(tree(p, h, depth - 1, {**fixed, j: bit}))
        h.changeColBounds(j, 0, 1)
        return out
    for scale in (1.0, 1.0 - 1e-8, 1.0 + 1e-8):
        y = [
            round(v * scale * D) if math.isfinite(lo if v > 0 else hi) else 0
            for v, lo, hi in zip(sol.row_dual, p.row_lower_, p.row_upper_, strict=True)
        ]
        try:
            price(p, y, fixed)
        except ArithmeticError:
            continue
        return [y]
    raise ArithmeticError("no finite witness")


def verify(p, node, fixed):
    if len(node) == 1:
        return price(p, node[0], fixed)
    j, left, right = node
    assert type(j) is int and 0 <= j < p.num_col_ and j not in fixed
    assert p.integrality_[j] == hs.HighsVarType.kInteger
    assert p.col_lower_[j] == 0 and p.col_upper_[j] == 1
    return min(verify(p, left, {**fixed, j: 0}), verify(p, right, {**fixed, j: 1}))


def main(build):
    path = HERE / "prices.json.gz"
    data = {} if build else json.loads(gzip.decompress(path.read_bytes()))
    for name in MODELS:
        h = hs.Highs()
        h.silent()
        file = source(name)
        assert h.readModel(str(file)) != hs.HighsStatus.kError
        p = h.getLp()
        if build:
            h.setOptionValue("threads", 1)
            h.setOptionValue("solve_relaxation", True)
            h.setOptionValue("time_limit", 20.0)
            data[name] = [
                bench.digest(file),
                tree(p, h, 3 if name == "2club200v15p5scn" else 0, {}),
            ]
        digest, witness = data[name]
        assert digest == bench.digest(file)
        z = verify(p, witness, {})
        # Apply an objective lattice only after checking every nonzero
        # cost belongs to an integer variable and the offset is integral.
        if float(p.offset_).is_integer() and all(
            not c or (float(c).is_integer() and t == hs.HighsVarType.kInteger)
            for c, t in zip(p.col_cost_, p.integrality_, strict=True)
        ):
            z = Q(math.ceil(z))
        print(
            name,
            p.num_col_,
            "columns",
            "certified lower",
            z,
            float(z),
        )
        if not build:
            rows = [
                r
                for table in (
                    ["runs.csv", "final.csv"] if "--final" in sys.argv else ["runs.csv"]
                )
                for r in csv.DictReader((HERE / table).open())
                if r["instance"] == name and r["tag"] == "edge"
            ]
            assert len(rows) == (6 if "--final" in sys.argv else 3) + (
                2
                if "--final" in sys.argv
                and name in ("2club200v15p5scn", "transportmoment")
                else 0
            )
            for r in rows:
                assert r["sha256"] == digest
                claim = Q(r["dual"])
                assert claim <= z
                print(
                    " seed", r["seed"], "reported", float(claim), "covered", claim <= z
                )
    if build:
        path.write_bytes(
            gzip.compress(json.dumps(data, separators=(",", ":")).encode(), mtime=0)
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--build" in sys.argv)
