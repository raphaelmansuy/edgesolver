"""Bind an EdgeSolver VIPR file to an independently parsed LP/MPS and CLI result."""

import argparse
from collections import Counter
from fractions import Fraction as Q
from hashlib import sha256
import json
import math
from pathlib import Path
import subprocess

import highspy as hs


def require(condition, message):
    if not condition:
        raise ValueError(message)


def sparse(tokens, names):
    k = int(tokens[0])
    require(len(tokens) == 2 * k + 1, "bad sparse vector")
    entries = {}
    for i in range(k):
        j = int(tokens[2 * i + 1])
        require(
            0 <= j < len(names) and names[j] not in entries, "invalid or repeated index"
        )
        entries[names[j]] = Q(tokens[2 * i + 2])
    return tuple(sorted(entries.items()))


def sides(lo, hi, expr):
    if lo != -math.inf:
        yield "G", Q(str(lo)), expr
    if hi != math.inf:
        yield "L", Q(str(hi)), expr


def verify(model, report, proof, checker):
    source_bytes = model.read_bytes()
    result_bytes = report.read_bytes()
    proof_bytes = proof.read_bytes()
    r = json.loads(result_bytes)
    names = r["vipr_columns"]
    h = hs.Highs()
    h.silent()
    require(
        h.readModel(str(model)) == hs.HighsStatus.kOk, "source reader warning or error"
    )
    lp = h.getLp()
    require(
        h.getModel().hessian_.dim_ == 0 and lp.offset_ == 0,
        "unsupported quadratic or offset",
    )
    require(
        len(names) == len(set(names)) == lp.num_col_
        and set(names) == set(lp.col_names_),
        "column mismatch",
    )
    require(lp.a_matrix_.format_ == hs.MatrixFormat.kColwise, "expected column matrix")
    expected = Counter()
    rows = [[] for _ in range(lp.num_row_)]
    obj = {}
    ints = set()
    a = lp.a_matrix_
    for j, col in enumerate(lp.col_names_):
        if lp.col_cost_[j]:
            obj[col] = Q(str(lp.col_cost_[j]))
        if lp.integrality_:
            kind = lp.integrality_[j]
            require(
                kind in [hs.HighsVarType.kContinuous, hs.HighsVarType.kInteger],
                "unsupported domain",
            )
            if kind == hs.HighsVarType.kInteger:
                ints.add(col)
        expected.update(sides(lp.col_lower_[j], lp.col_upper_[j], ((col, Q(1)),)))
        for k in range(a.start_[j], a.start_[j + 1]):
            rows[a.index_[k]].append((col, Q(str(a.value_[k]))))
    bounds = sum(expected.values())
    for i, row in enumerate(rows):
        expected.update(sides(lp.row_lower_[i], lp.row_upper_[i], tuple(sorted(row))))
    lines = iter(proof_bytes.decode().splitlines())

    def header(key):
        tokens = next(lines).split()
        require(tokens[0] == key, f"expected {key}")
        return tokens[1:]

    require(
        header("VER") == ["1.0"] and header("VAR") == [str(len(names))],
        "version or dimensions",
    )
    for j in range(len(names)):
        require(next(lines) == f"x{j}", "VIPR variable mismatch")
    require(header("INT") == [str(len(ints))], "integer count mismatch")
    require(
        [next(lines) for _ in ints]
        == [str(j) for j, v in enumerate(names) if v in ints],
        "integer domain mismatch",
    )
    require(
        header("OBJ") == ["max" if lp.sense_ == hs.ObjSense.kMaximize else "min"],
        "objective direction",
    )
    require(dict(sparse(next(lines).split(), names)) == obj, "objective mismatch")
    count, nbounds = map(int, header("CON"))
    require(
        nbounds == bounds and count == sum(expected.values()),
        "source constraint count mismatch",
    )
    actual = Counter()
    for i in range(count):
        op, b, *coeffs = header(f"C{i}")
        actual[op, Q(b), sparse(coeffs, names)] += 1
    require(actual == expected, "constraint matrix or side mismatch")
    membership, low, high = header("RTP")
    require(
        membership == "range" and Q(low) == Q(high),
        "expected a single proven objective",
    )
    require(header("SOL") == ["1"], "missing solution")
    x = dict(sparse(header("best"), names))
    value = sum(v * x.get(j, 0) for j, v in obj.items())
    require(value == Q(low), "witness objective mismatch")
    require(all(x.get(j, Q(0)).denominator == 1 for j in ints), "nonintegral witness")
    for op, b, terms in expected:
        activity = sum(v * x.get(j, 0) for j, v in terms)
        require(activity >= b if op == "G" else activity <= b, "infeasible witness")
    require(
        r["status"] == "Optimal" and set(r["decisions"]) == set(names),
        "incomplete report",
    )
    for k in ("objective", "dual_bound"):
        require(
            abs(float(value) - r[k]) <= 1e-6, "reported objective or bound mismatch"
        )
    require(
        all(abs(float(x.get(j, 0)) - r["decisions"][j]) <= 1e-6 for j in names),
        "reported vector mismatch",
    )
    run = subprocess.run(
        [str(checker), str(proof)], capture_output=True, check=True, text=True
    )
    require(
        "Successfully verified optimal value range" in run.stdout, "no checker success"
    )
    for path, content in [
        (model, source_bytes),
        (proof, proof_bytes),
        (report, result_bytes),
    ]:
        require(path.read_bytes() == content, "artifact changed while checking")
        print(sha256(content).hexdigest(), path)
    print("Source, reported solution and VIPR proof agree at", value)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for arg in ("model", "report", "proof"):
        parser.add_argument(arg, type=Path)
    parser.add_argument("--checker", default="viprchk")
    verify(**vars(parser.parse_args()))
