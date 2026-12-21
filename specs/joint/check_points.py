"""Verify the sparse witnesses directly against the original MPS texts."""

from collections import namedtuple
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent


Model = namedtuple("Model", "columns rows rhs upper integers free lower")


def read_mps(path, sha256):
    """Read the supported MPS subset with exact decimal coefficients."""
    raw = path.read_bytes()
    assert hashlib.sha256(raw).hexdigest() == sha256
    rows, rhs, upper, lower = {}, {}, {}, {}
    integers, free = set(), set()
    columns = {}
    integer = False
    section = None
    for line in raw.decode().splitlines():
        if not line or line.startswith("*"):
            continue
        tag, *data = line.split()
        if not line[0].isspace():
            assert tag in {"NAME", "ROWS", "COLUMNS", "RHS", "BOUNDS", "ENDATA"}
            section = tag
        elif section == "ROWS":
            assert tag in ("G", "L", "E", "N") and data[0] not in rows
            rows[data[0]] = tag, {}
        elif section == "BOUNDS":
            assert tag in {"UP", "PL", "LO", "BV", "FX", "FR"}
            k = data[1]
            assert k in columns
            if tag == "BV":
                integers.add(k)
                upper[k] = 1
            if tag == "FR":
                free.add(k)
            if tag in ("LO", "FX"):
                lower[k] = Fraction(data[2])
            if tag in ("UP", "FX"):
                upper[k] = Fraction(data[2])
            if tag in ("PL", "FR"):
                upper.pop(k, None)
        elif section in ("COLUMNS", "RHS"):
            if data[0] == "'MARKER'":
                integer = data[1] == "'INTORG'"
                continue
            if section == "COLUMNS":
                j = columns.setdefault(tag, len(columns))
                if integer:
                    integers.add(tag)
                    upper.setdefault(tag, Fraction(1))
            for name, v in zip(data[::2], data[1::2], strict=True):
                assert name in rows
                if section == "COLUMNS":
                    terms = rows[name][1]
                    assert j not in terms
                    terms[j] = Fraction(v)
                else:
                    rhs[name] = Fraction(v)
        else:
            raise ValueError(line)
    return Model(columns, rows, rhs, upper, integers, free, lower)


def check(model, record, tol=Fraction(1, 10**12)):
    columns, rows, rhs, upper, integers, free, lower = model
    values = {k: Fraction(str(v)) for k, v in record["nonzero"].items()}
    assert values.keys() <= columns.keys() and len(columns) == record["columns"]
    assert all(values.get(k, 0).denominator == 1 for k in integers)
    assert all(values.get(k, 0) >= lower.get(k, 0) for k in columns if k not in free)
    assert all(values.get(k, 0) <= b for k, b in upper.items())
    x = [values.get(k, 0) for k in columns]
    residual = Fraction(0)
    z = None
    for name, (sense, terms) in rows.items():
        delta = sum(x[j] * a for j, a in terms.items() if x[j]) - rhs.get(name, 0)
        if sense == "N" and z is None:
            assert z is None and not rhs.get(name, 0)
            z = delta
        if sense in ("E", "L"):
            residual = max(residual, delta)
        if sense in ("E", "G"):
            residual = max(residual, -delta)
    assert residual < tol
    assert abs(z - Fraction(str(record["objective"]))) < tol
    return float(z), float(residual)


def verify(path, record):
    return check(read_mps(path, record["sha256"]), record)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    for name, r in json.loads((HERE / "points.json").read_text()).items():
        path = next(
            root / (name + ".mps")
            for root in map(Path, sys.argv[1:])
            if (root / (name + ".mps")).exists()
        )
        print(name, *verify(path, r))
