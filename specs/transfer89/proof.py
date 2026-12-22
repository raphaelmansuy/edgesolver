"""Check witness prices and disjoint flow intervals on the imported binary64 data."""

import csv
import gzip
import json
import math
import sys
from fractions import Fraction as Q
import highspy as hs
import numpy as np
from bench89 import HERE, FRESH, WATCH, bench, source
import prove as previous


def gate_certificate(h):
    # Independently reconstruct pairs from rows, including their capacities.
    # Require pure two-term gates and a complete disjoint matching here.
    h.ensureRowwise()
    p = h.getLp()
    assert p.sense_ == hs.ObjSense.kMinimize
    a = p.a_matrix_
    indices, values, ptr = a.index_, a.value_, a.start_
    rows = []
    for i in range(p.num_row_):
        d = {indices[k]: Q(float(values[k])) for k in range(ptr[i], ptr[i + 1])}
        assert len(d) == ptr[i + 1] - ptr[i]
        rows.append(d)
    lower = [Q(float(v)) for v in p.col_lower_]
    switches = {
        j for j, t in enumerate(p.integrality_) if t == hs.HighsVarType.kInteger
    }
    assert all(p.col_upper_[j] == 1 for j in switches)
    mate = {}
    caps = {}
    arcs = {}
    for i, d in enumerate(rows):
        bits = switches.intersection(d)
        if not bits:
            continue
        assert len(bits) == 1 and len(d) == 2
        b = bits.pop()
        (j,) = d.keys() - {b}
        assert max(0, d[b]) == p.row_upper_[i] and d[b] and d[j] > 0
        assert j not in caps and lower[j] == lower[b] == 0
        caps[j] = abs(d[b]) / d[j]
        arcs.setdefault(b, []).append((j, d[b]))
    for (x, a), (y, b) in arcs.values():
        assert a * b < 0
        mate[x] = y
        mate[y] = x
    assert arcs.keys() == switches and caps.keys() == mate.keys()
    # On equality rows of signed differences, a net flow cannot
    # exceed the total residual capacity of its neighbours.
    upper = {j: Q(float(u)) for j, u in enumerate(p.col_upper_) if math.isfinite(u)}
    upper.update(caps)

    equalities = [
        (d, Q(float(p.row_lower_[i])))
        for i, d in enumerate(rows)
        if p.row_lower_[i] == p.row_upper_[i]
    ]
    for _ in range(100):
        changed = False
        for d, rhs in equalities:
            for j, c in d.items():
                if j not in mate or any(
                    k != mate[j] and k not in upper and v * c < 0 for k, v in d.items()
                ):
                    continue
                z = rhs / c + sum(
                    -v * (upper[k] if v * c < 0 else lower[k]) / c
                    for k, v in d.items()
                    if k != j and k != mate[j]
                )
                if upper[j] > max(0, z):
                    changed = True
                    upper[j] = max(0, z)
        if not changed:
            break
    costs = [
        Q(float(c)) * (upper[j] if c < 0 else lower[j])
        for j, c in enumerate(p.col_cost_)
    ]
    return (
        Q(float(p.offset_))
        + sum(min(0, costs[j], costs[k]) for j, k in mate.items() if j < k)
        + sum(min(0, c) for j, c in enumerate(costs) if j not in mate)
    )


def generate():
    data = {}
    for n in ("biella1", *FRESH):
        h = hs.Highs()
        h.silent()
        assert h.readModel(str(source(n))) != hs.HighsStatus.kError
        p = h.getLp()
        h.setOptionValue("threads", 1)
        h.setOptionValue("solve_relaxation", True)
        h.setOptionValue("time_limit", 5.0)
        try:
            proof = previous.tree(p, h, 0, {})
        except (ArithmeticError, AssertionError):
            # At an infinite upper bound even a tiny negative reduced
            # cost ruins the certificate. Seek prices inside the sign
            # constraints, then verify with the ORIGINAL coefficients.
            delta = np.isneginf(p.col_lower_).astype(float) - np.isposinf(p.col_upper_)
            if not np.any(delta):
                print(n, "no usable LP prices", flush=True)
                continue
            h.changeColsCost(
                p.num_col_,
                np.arange(p.num_col_, dtype=np.int32),
                p.col_cost_ + 1e-6 * delta,
            )
            h.clearSolver()
            h.setOptionValue("time_limit", 12.0)
            try:
                proof = previous.tree(p, h, 0, {})
            except (ArithmeticError, AssertionError):
                print(n, "no usable interior prices", flush=True)
                continue
        data[n] = [bench.digest(source(n)), proof]
        print(n, "priced", flush=True)
    archive.write_bytes(
        gzip.compress(json.dumps(data, separators=(",", ":")).encode(), mtime=0)
    )


def check():
    data = json.loads(gzip.decompress(archive.read_bytes()))
    data.update(
        json.loads(
            gzip.decompress(
                (HERE.parent / "transfer88" / "prices.json.gz").read_bytes()
            )
        )
    )
    rows = [r for r in csv.DictReader((HERE / "runs.csv").open()) if r["tag"] == "edge"]
    total = 0
    for n in (*WATCH, "transportmoment", *FRESH):
        h = hs.Highs()
        h.silent()
        assert h.readModel(str(source(n))) != hs.HighsStatus.kError
        p = h.getLp()
        digest = bench.digest(source(n))
        if n in ("maxgasflow", "transportmoment"):
            z = gate_certificate(h)
        elif n in data:
            signature, proof = data[n]
            assert digest == signature
            z = previous.verify(p, proof, {})
            if float(p.offset_).is_integer() and all(
                not c or (float(c).is_integer() and t == hs.HighsVarType.kInteger)
                for c, t in zip(p.col_cost_, p.integrality_, strict=True)
            ):
                z = Q(math.ceil(z))
        else:
            print(n, "no independent certificate")
            continue
        part = [r for r in rows if r["instance"] == n]
        assert len(part) == (1 if n == "transportmoment" else 3) and all(
            r["sha256"] == digest for r in part
        )
        claims = [Q(r["dual"]) for r in part if r["dual"]]
        covered = sum(v <= z for v in claims)
        print(n, "independent lower", float(z), "covers", covered, "of", len(claims))
        if n in WATCH:
            assert covered == 3
        total += covered
    print(total, "covered Edge bounds in", len(WATCH | FRESH) * 3 + 1, "calls")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    archive = HERE / "prices.json.gz"
    if "--build" in sys.argv:
        generate()
    else:
        check()
