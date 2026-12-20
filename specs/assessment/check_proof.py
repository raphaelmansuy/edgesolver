"""Check the emitted VIPR model against an independent MPS read, then run viprchk.

Usage: python specs/assessment/check_proof.py tmp/viprchk [path/to/flugpl.mps]
"""

import hashlib
import json
import math
import subprocess
import sys
import tempfile
from fractions import Fraction
from pathlib import Path

import highspy as hs


def rational(value):
    return Fraction(str(value))


def pairs(tokens):
    n = int(tokens[0])
    assert len(tokens) == 2 * n + 1
    result = {int(tokens[i]): Fraction(tokens[i + 1]) for i in range(1, len(tokens), 2)}
    assert len(result) == n
    return result


def compare(source, proof, result):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source)) != hs.HighsStatus.kError
    lp = h.getLp()
    assert lp.offset_ == 0 and lp.sense_ == hs.ObjSense.kMinimize
    lines = iter(proof.read_text().splitlines())
    assert next(lines) == "VER 1.0"
    assert next(lines) == f"VAR {lp.num_col_}"
    for j in range(lp.num_col_):
        assert next(lines) == f"x{j}"
    integers = [
        j for j, t in enumerate(lp.integrality_) if t == hs.HighsVarType.kInteger
    ]
    assert all(
        t in (hs.HighsVarType.kContinuous, hs.HighsVarType.kInteger)
        for t in lp.integrality_
    )
    assert next(lines) == f"INT {len(integers)}"
    assert [int(next(lines)) for j in integers] == integers
    assert next(lines) == "OBJ min"
    assert pairs(next(lines).split()) == {
        j: rational(c) for j, c in enumerate(lp.col_cost_) if c
    }

    expected = []

    def add(expr, lo, hi):
        for direction, value in (("G", lo), ("L", hi)):
            if math.isfinite(value):
                expected.append((direction, rational(value), expr))

    for j in range(lp.num_col_):
        add({j: Fraction(1)}, lp.col_lower_[j], lp.col_upper_[j])
    bounds = len(expected)
    matrix = lp.a_matrix_
    assert matrix.format_ == hs.MatrixFormat.kColwise
    rows = [{} for _ in range(lp.num_row_)]
    for j in range(lp.num_col_):
        for k in range(matrix.start_[j], matrix.start_[j + 1]):
            rows[matrix.index_[k]][j] = rational(matrix.value_[k])
    for i, row in enumerate(rows):
        add(row, lp.row_lower_[i], lp.row_upper_[i])
    assert next(lines) == f"CON {len(expected)} {bounds}"
    for i, reference in enumerate(expected):
        name, direction, value, *terms = next(lines).split()
        assert name == f"C{i}"
        assert (direction, Fraction(value), pairs(terms)) == reference, name
    kind, relation, lo, hi = next(lines).split()
    assert (kind, relation) == ("RTP", "range")
    assert Fraction(lo) == Fraction(hi) == rational(result["objective"])
    assert next(lines) == "SOL 1"
    x = pairs(next(lines).split()[1:])
    for j, name in enumerate(lp.col_names_):
        assert x.get(j, 0) == rational(result["decisions"][name]), name
    return dict(
        variables=lp.num_col_,
        integers=len(integers),
        bound_sides=bounds,
        row_sides=len(expected) - bounds,
        objective=result["objective"],
        derivations=int(next(lines).split()[1]),
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable Python assertions")
    checker = sys.argv[1]
    src = Path(
        sys.argv[2] if len(sys.argv) > 2 else "tmp/suites/miplib2017_extra/flugpl.mps"
    )
    with tempfile.TemporaryDirectory() as folder:
        proof = Path(folder) / "out.vipr"
        result = json.loads(
            subprocess.check_output(
                [
                    "target/release/edgesolver",
                    str(src),
                    "hxTimeLimit=10",
                    "--proof",
                    str(proof),
                ]
            )
        )
        assert result["status"] == "Optimal"
        info = compare(src, proof, result)
        verify = subprocess.run(
            [checker, str(proof)], capture_output=True, text=True, check=True
        )
        info["verification"] = next(
            line
            for line in verify.stdout.splitlines()
            if line.startswith("Successfully verified optimal value range")
        )
        info["mps_sha256"] = hashlib.sha256(src.read_bytes()).hexdigest()
        info["proof_sha256"] = hashlib.sha256(proof.read_bytes()).hexdigest()
        print(json.dumps(info, indent=2))
