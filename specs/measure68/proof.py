"""Proof by elimination on signed differences, independent of the Rust reducer."""

import sys
from fractions import Fraction
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "joint"))
from check_points import read_mps  # noqa: E402


def prove(path):
    m = read_mps(
        path, "127e8c4b5e67ac665bd5c7ff062375364c8716c2b31bdb38334ab23befa95fc7"
    )
    assert len(m.columns) == 160 and set(m.columns) == m.integers and not m.free
    for name, j in m.columns.items():
        assert 0 == m.lower.get(name, 0) and m.upper[name] == (10 if j < 80 else 1)
    inequalities = [
        (row, m.rhs.get(i, 0)) for i, (sense, row) in m.rows.items() if sense == "L"
    ]
    assert (dict.fromkeys(range(80), -1), -1) in inequalities
    for j in range(80):
        assert ({j: 1, j + 80: -10}, 0) in inequalities
    for j in range(40):
        assert ({j + 80: 1, j + 120: 1}, 1) in inequalities
    # Every equality involves only d_j = x_j - x_(40+j).
    a = []
    for i, (sense, row) in m.rows.items():
        if sense != "E":
            continue
        assert m.rhs.get(i, 0) == 0 and all(j < 80 for j in row)
        assert all(row.get(j, 0) == -row.get(40 + j, 0) for j in range(40))
        a.append([Fraction(row.get(j, 0)) for j in range(40)])
    # Full rank in the first 39 columns. Solve for each d_j in terms of d_39.
    for k in range(39):
        p = next(i for i in range(k, len(a)) if a[i][k])
        a[k], a[p] = a[p], a[k]
        pivot = a[k] = [x / a[k][k] for x in a[k]]
        for i, row in enumerate(a):
            if i != k and row[k]:
                a[i] = [x - row[k] * v for x, v in zip(row, pivot, strict=True)]
    assert all(not any(row) for row in a[39:])
    assert all(
        row[:39] == [int(i == j) for j in range(39)] for i, row in enumerate(a[:39])
    )
    # An integer d_0 forces the reduced denominator to divide d_39.
    ratio = -a[0][39]
    assert ratio.denominator > 10
    # Then all differences vanish. The two activation bits sum to at most one,
    # forcing each equal pair to zero, contradicting the positive total.
    print(f"rank 39, d_0 = {ratio} d_39, |d_39| <= 10, infeasible")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    prove(Path("tmp/audit67/data/neos859080.mps"))
