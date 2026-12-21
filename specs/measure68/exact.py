"""Model-level oracle for signed integer differences and activation switches."""

import csv
from itertools import product
import json
from pathlib import Path
import random
import subprocess
import sys


def cases():
    rng = random.Random(6801)
    for i in range(240):
        a, b, c, d = (rng.randint(1, 8) for _ in range(4))
        exclusive = i % 3 != 0
        need = i % 2
        cols = list("xyuvgh")
        rng.shuffle(cols)
        cost = {k: rng.randint(-9, 9) for k in cols}
        rows = [
            ("E", 0, dict(x=a, y=-a, u=b, v=-b)),
            ("L", 0, dict(x=1, g=-3)),
            ("L", 0, dict(y=1, h=-3)),
            ("G", need, dict(x=1, y=1, u=1, v=1)),
        ]
        if exclusive:
            rows.append(("L", 1, dict(g=1, h=1)))
        if i % 4 >= 2:
            rows.append(("E", 0, dict(x=c, y=-c, u=d, v=-d)))
        if i >= 120:
            rows.append(("L", 1, dict(u=1, v=1)))
        rng.shuffle(rows)
        lines = [
            "NAME SIGNED",
            "ROWS",
            " N obj",
            *[f" {s} r{k}" for k, (s, _, _) in enumerate(rows)],
            "COLUMNS",
        ]
        for j in cols:
            lines.append(f" {j} obj {cost[j]}")
            lines.extend(
                f" {j} r{k} {co[j]}" for k, (_, _, co) in enumerate(rows) if j in co
            )
        lines += [
            "RHS",
            *[f" rhs r{k} {b}" for k, (_, b, _) in enumerate(rows) if b],
            "BOUNDS",
        ]
        bounds = {j: 1 if j in "gh" or (i >= 120 and j in "uv") else 3 for j in cols}
        lines.extend(f" UI set {j} {bounds[j]}" for j in cols)
        lines.append("ENDATA")

        def evaluate(x):
            if any(not 0 <= x[j] <= bounds[j] for j in cols):
                return None
            for sense, rhs, co in rows:
                lhs = sum(v * x[j] for j, v in co.items())
                if not {"G": lhs >= rhs, "E": lhs == rhs, "L": lhs <= rhs}[sense]:
                    return None
            return sum(cost[j] * x[j] for j in cols)

        feasible = [
            z
            for values in product(*(range(bounds[j] + 1) for j in cols))
            if (z := evaluate(dict(zip(cols, values, strict=True)))) is not None
        ]
        yield i, "\n".join(lines) + "\n", min(feasible, default=None), evaluate


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        ["case", "reference", "build", "status", "objective", "nodes", "correct"]
    )
    for i, text, ref, score in cases():
        path = Path("tmp/68/signed.mps")
        path.write_text(text)
        for label, binary in [
            ("base", "tmp/68/base"),
            ("edge", "target/release/edgesolver"),
        ]:
            r = json.loads(subprocess.check_output([binary, path, "hxTimeLimit=1"]))
            z = r["objective"]
            if ref is None:
                ok = r["status"] == "Infeasible" and z is None
            else:
                x = {j: round(v) for j, v in r["decisions"].items()}
                ok = (
                    r["status"] == "Optimal"
                    and abs(z - ref) < 1e-6
                    and score(x) == ref
                    and all(abs(v - x[j]) <= 1e-6 for j, v in r["decisions"].items())
                )
            w.writerow([i, ref, label, r["status"], z, r["nodes"], ok])
