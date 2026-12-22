"""Finite assignment construction with known optimum under two equivalent encodings."""

import csv
import gzip
import json
import random
import sys
from bench95 import HERE, LABELS, PREFIX, TMP, check, score, source, call


def model(n, k, flip):
    # (k+1)n-1 slots, n recipients. Each recipient can receive k
    # of its own 5-point slots, but one must get <= k slots in total.
    name = f"slots-{n}-{k}-{int(flip)}"
    rng = random.Random(123 * n + k)
    m = (k + 1) * n - 1
    lines = [f"NAME          {name}", "ROWS", " N  obj"]
    lines.extend(f" G  r{i}" for i in range(n))
    lines.extend(f" E  s{j}" for j in range(m))
    lines += ["COLUMNS", f"    t  obj  {1 if flip else -1}"]
    lines.extend(f"    t  r{i}  {1 if flip else -1}" for i in range(n))
    lines.append("    M0  'MARKER'  'INTORG'")
    rhs = [50 if flip else 0 for _ in range(n)]
    cols = []
    for i in range(n):
        for j in range(m):
            a = 5 if j % n == i else rng.randint(1, 5)
            if flip:
                rhs[i] -= a
                a = -a
            col = f"x{i}_{j}"
            cols.append(col)
            lines.append(f"    {col}  r{i}  {a}  s{j}  1")
    lines += ["    M1  'MARKER'  'INTEND'", "RHS"]
    lines.extend(f"    rhs  r{i}  {v}" for i, v in enumerate(rhs))
    lines.extend(f"    rhs  s{j}  {n - 1 if flip else 1}" for j in range(m))
    lines += ["BOUNDS", " UP bnd  t  50"]
    lines.extend(f" UP bnd  {col}  1" for col in cols)
    lines.append("ENDATA")
    (TMP / (name + ".mps")).write_text("\n".join(lines) + "\n")
    return name, (50 if flip else 0) - 5 * k


if __name__ == "__main__":
    refs = dict(
        model(n, k, f) for n, k in [(7, 1), (10, 2), (12, 3)] for f in (False, True)
    )
    jobs = [
        (n, 0, 1, LABELS[(i + j) % 4]) for i, n in enumerate(refs) for j in range(4)
    ]
    data = HERE / "transfer.csv"
    archive = HERE / "transfer.json.gz"
    if "--run" in sys.argv:
        with data.open("w") as f:
            for i, job in enumerate(jobs):
                row = call(job)
                row["tag"] = row["solver"]
                if i == 0:
                    w = csv.DictWriter(f, fieldnames=list(row), lineterminator="\n")
                    w.writeheader()
                w.writerow(row)
                f.flush()
    rows = list(csv.DictReader(data.open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["solver"]) for r in rows
    ] == jobs
    pack = "--pack" in sys.argv
    pts = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    used = set()
    for n, v in refs.items():
        used.update(
            check(
                source(n), [r for r in rows if r["instance"] == n], v, pts, pack, PREFIX
            )
        )
    assert pts.keys() == used
    if pack:
        archive.write_bytes(
            gzip.compress(json.dumps(pts, sort_keys=True).encode(), mtime=0)
        )
    print(len(used), "verified plans in", len(rows), "calls")
    score(rows, refs, LABELS)
