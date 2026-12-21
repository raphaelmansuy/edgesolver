"""Verify the sparse witnesses directly against the original MPS texts."""

from collections import defaultdict
from fractions import Fraction
import hashlib
import json
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent


def verify(path, record):
    raw = path.read_bytes()
    assert hashlib.sha256(raw).hexdigest() == record["sha256"]
    values = {k: Fraction(str(v)) for k, v in record["nonzero"].items()}
    rows, rhs, upper = {}, {}, {}
    sums = defaultdict(Fraction)
    integer = False
    columns = set()
    section = None
    for line in raw.decode().splitlines():
        if not line or line.startswith("*"):
            continue
        tag, *data = line.split()
        if not line[0].isspace():
            assert tag in {"NAME", "ROWS", "COLUMNS", "RHS", "BOUNDS", "ENDATA"}
            section = tag
        elif section == "ROWS":
            rows[data[0]] = tag
        elif section == "BOUNDS":
            assert tag in {"UP", "PL", "LO", "BV", "FX"}
            if tag == "BV":
                assert values.get(data[1], 0) in (0, 1)
            if tag in ("LO", "FX"):
                assert values.get(data[1], 0) >= Fraction(data[2])
            if tag in ("UP", "FX"):
                upper[data[1]] = Fraction(data[2])
        elif section in ("COLUMNS", "RHS"):
            if data[0] == "'MARKER'":
                integer = data[1] == "'INTORG'"
                continue
            if section == "COLUMNS":
                columns.add(tag)
                value = values.get(tag, Fraction(0))
                if integer:
                    upper.setdefault(tag, Fraction(1))
                assert value >= 0 and (not integer or value.denominator == 1)
            for name, v in zip(data[::2], data[1::2], strict=True):
                assert name in rows
                if section == "COLUMNS":
                    sums[name] += value * Fraction(v)
                else:
                    rhs[name] = Fraction(v)
        else:
            raise ValueError(line)
    assert values.keys() <= columns and len(columns) == record["columns"]
    assert all(values.get(k, 0) <= b for k, b in upper.items())
    obj = next(k for k, sense in rows.items() if sense == "N")
    assert not rhs.get(obj, 0)
    residual = Fraction(0)
    for name, sense in rows.items():
        delta = sums[name] - rhs.get(name, 0)
        if sense in ("E", "L"):
            residual = max(residual, delta)
        if sense in ("E", "G"):
            residual = max(residual, -delta)
    assert residual < Fraction(1, 10**12)
    assert abs(sums[obj] - Fraction(str(record["objective"]))) < Fraction(1, 10**12)
    return float(sums[obj]), float(residual)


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
