"""Independent optimal values by integer enumeration and 1D recourse."""

import csv
import itertools
import random
import sys
import tempfile
from fractions import Fraction
from pathlib import Path

from run import linear


def generate(seed, folder):
    rng = random.Random(seed)
    n = 6 + seed % 4
    upper = 2 if seed % 4 == 0 else 1
    c = [rng.randint(-8, 8) for _ in range(n)] + [rng.choice([-3, 2])]
    point = [rng.randint(0, upper) for _ in range(n)] + [rng.randrange(4)]
    rows = []
    for _ in range(n + 4):
        a = [rng.randint(-5, 5) for _ in range(n)] + [
            rng.choice([-3, -1, 0, 1, 2]) if seed % 3 else 0
        ]
        b = sum(q * v for q, v in zip(a, point)) + rng.randint(0, 4)
        rows.append((a, b))
    best = None
    for x in itertools.product(range(upper + 1), repeat=n):
        lo, hi = 0, 3
        for a, b in rows:
            slack = b - sum(i * j for i, j in zip(a, x))
            if a[-1] > 0:
                hi = min(hi, Fraction(slack, a[-1]))
            elif a[-1] < 0:
                lo = max(lo, Fraction(slack, a[-1]))
            elif slack < 0:
                break
            if lo > hi:
                break
        else:
            z = sum(q * v for q, v in zip(c, x)) + c[-1] * (lo if c[-1] > 0 else hi)
            if best is None or z < best:
                best = z
    assert best is not None
    src = ["NAME          generated", "ROWS", " N  COST"] + [
        f" L  R{i}" for i in range(len(rows))
    ]
    src += ["COLUMNS", "    MARK0  'MARKER'  'INTORG'"]
    for j, q in enumerate(c):
        if j == n:
            src.append("    MARK1  'MARKER'  'INTEND'")
        src.append(f"    X{j}  COST  {q}")
        src.extend(f"    X{j}  R{i}  {a[j]}" for i, (a, b) in enumerate(rows) if a[j])
    src += ["RHS"] + [f"    RHS1  R{i}  {b}" for i, (a, b) in enumerate(rows)]
    src += ["BOUNDS"] + [f" UP BND1  X{j}  {upper if j<n else 3}" for j in range(n + 1)]
    path = Path(folder) / f"generated{seed}.mps"
    path.write_text("\n".join(src + ["ENDATA", ""]))
    return path, float(best)


if __name__ == "__main__":
    labels = sys.argv[1:] or ["base", "dense"]
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(
        [
            "case",
            "sha256",
            "oracle",
            "solver",
            "status",
            "objective",
            "bound",
            "violation",
            "seconds",
            "consistent",
        ]
    )
    with tempfile.TemporaryDirectory() as d:
        for i in range(120):
            path, z = generate(i, d)
            binaries = [(label, "tmp/general/" + label) for label in labels] + [
                ("highs", None)
            ]
            row = linear((path.stem, path, 1, 0, binaries, False))
            for key in labels + ["scip", "highs"]:
                val, lb, status = row[key], row[key + "_lb"], row[key + "_status"]
                ok = (
                    (val is None or val >= z - 1e-6)
                    and (lb is None or lb <= z + 1e-6)
                    and status.lower() not in ["infeasible", "unbounded"]
                    and not status.startswith("Rejected")
                    and (
                        status.lower() != "optimal"
                        or val is not None
                        and abs(val - z) < 1e-6
                    )
                )
                writer.writerow(
                    [
                        i,
                        row["sha256"],
                        z,
                        key,
                        status,
                        val,
                        lb,
                        row[key + "_error"],
                        row[key + "_s"],
                        ok,
                    ]
                )
            sys.stdout.flush()
