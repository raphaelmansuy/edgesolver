"""Build separate disjunction witnesses. Replay uses no optimizer calls."""

import csv
import gzip
import json
import sys
import math
from fractions import Fraction as Q
import highspy as hs
import numpy as np
from bench90 import HERE, FRESH, DEV, bench, source
import runpy
import prove as previous

gate_certificate = runpy.run_path(str(HERE.parent / "transfer89" / "proof.py"))[
    "gate_certificate"
]


def elastic(h, p):
    # Add costly signed row slacks so even an infeasible child supplies
    # ordinary dual multipliers. None of these slacks enter the proof.
    m = p.num_row_
    r = np.arange(m, dtype=np.int32)
    assert (
        h.addCols(
            2 * m,
            np.full(2 * m, 1e6),
            np.zeros(2 * m),
            np.full(2 * m, np.inf),
            2 * m,
            np.arange(2 * m + 1, dtype=np.int32),
            np.tile(r, 2),
            np.repeat([1.0, -1.0], m),
        )
        == hs.HighsStatus.kOk
    )


def split(p, h, fixed, target):
    h.run()
    sol = h.getSolution()
    assert sol.dual_valid
    if h.getObjectiveValue() >= target:
        # Re-solving an unchanged MIP relaxation can discard its basis.
        # Freeze the current prices before changing another column.
        y = [
            round(v * previous.D) if math.isfinite(lo if v > 0 else u) else 0
            for v, lo, u in zip(sol.row_dual, p.row_lower_, p.row_upper_, strict=True)
        ]
        previous.price(p, y, fixed)
        return [y]
    x = sol.col_value
    j = max(
        (
            j
            for j, t in enumerate(p.integrality_)
            if t == hs.HighsVarType.kInteger
            and j not in fixed
            and p.col_lower_[j] == 0
            and p.col_upper_[j] == 1
        ),
        key=lambda j: min(x[j], 1 - x[j]),
    )
    assert min(x[j], 1 - x[j]) > 1e-7
    node = [j]
    for bit in (0, 1):
        h.changeColBounds(j, bit, bit)
        node.append(split(p, h, {**fixed, j: bit}, target))
    h.changeColBounds(j, 0.0, 1.0)
    return node


def generate():
    data = {}
    for n in ("rentacar", "dolom1", *FRESH):
        h = hs.Highs()
        h.silent()
        assert h.readModel(str(source(n))) != hs.HighsStatus.kError
        p = h.getLp()
        h.setOptionValue("threads", 1)
        h.setOptionValue("solve_relaxation", True)
        delta = np.isneginf(p.col_lower_).astype(float) - np.isposinf(p.col_upper_)
        for margin in [1e-5, 1e-4, 1e-3] if n == "rentacar" else [0.0, 1e-6]:
            if margin:
                if not np.any(delta):
                    break
                h.passModel(p)
                h.changeColsCost(
                    p.num_col_,
                    np.arange(p.num_col_, dtype=np.int32),
                    p.col_cost_ + margin * delta,
                )
            h.setOptionValue("time_limit", 12.0 if margin else 5.0)
            if n == "rentacar":
                elastic(h, p)
            try:
                node = (
                    split(p, h, {}, 30000000)
                    if n == "rentacar"
                    else previous.tree(p, h, 0, {})
                )
            except (ArithmeticError, AssertionError) as e:
                print(n, margin, repr(e), flush=True)
                continue
            data[n] = [bench.digest(source(n)), node]
            print(n, margin, "priced", flush=True)
            break
        archive.write_bytes(
            gzip.compress(json.dumps(data, separators=(",", ":")).encode(), mtime=0)
        )


def leaves(node):
    return 1 if len(node) == 1 else leaves(node[1]) + leaves(node[2])


def check():
    data = {}
    for version in (88, 89, 90):
        data.update(
            json.loads(
                gzip.decompress(
                    (HERE.parent / f"transfer{version}" / "prices.json.gz").read_bytes()
                )
            )
        )
    rows = [
        r
        for r in csv.DictReader(
            (
                HERE
                / (
                    "middle"
                    if "--middle" in sys.argv
                    else "paired"
                    if "--paired" in sys.argv
                    else "."
                )
                / "runs.csv"
            ).open()
        )
        if r["tag"] == "edge"
    ]
    total = 0
    for n in (*DEV, *FRESH):
        h = hs.Highs()
        h.silent()
        assert h.readModel(str(source(n))) != hs.HighsStatus.kError
        p = h.getLp()
        digest = bench.digest(source(n))
        part = [r for r in rows if r["instance"] == n]
        assert len(part) == 3 and all(r["sha256"] == digest for r in part)
        claims = [Q(r["dual"]) for r in part if r["dual"]]
        if n == "maxgasflow":
            z = gate_certificate(h)
            kind = "gates"
        elif n == "ger50_17_trans":
            old = json.loads((HERE.parent / "transfer87" / "dual.json").read_text())
            assert old["sha256"] == digest and old["denominator"] == 100 * previous.D
            # Reprice the finer fixed-point grid with the same rational checker.
            prior_scale = previous.D
            try:
                previous.D = old["denominator"]
                z = previous.price(p, old["prices"])
            finally:
                previous.D = prior_scale
            kind = "fixed point"
        elif n in data:
            signature, node = data[n]
            assert digest == signature
            z = previous.verify(p, node, {})
            kind = f"{leaves(node)} LP leaves"
            if float(p.offset_).is_integer() and all(
                not c or (float(c).is_integer() and t == hs.HighsVarType.kInteger)
                for c, t in zip(p.col_cost_, p.integrality_, strict=True)
            ):
                z = Q(math.ceil(z))
        else:
            print(n, "no independent certificate for", len(claims), "bounds")
            continue
        covered = sum(v <= z for v in claims)
        print(n, kind, "lower", float(z), "covers", covered, "of", len(claims))
        if n == "rentacar":
            assert covered == 3
        total += covered
    print(
        total,
        "covered of",
        sum(bool(r["dual"]) for r in rows),
        "bounds in",
        len(rows),
        "calls",
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    archive = HERE / "prices.json.gz"
    if "--build" in sys.argv:
        generate()
    else:
        check()
