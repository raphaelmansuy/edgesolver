"""Original oversized model, preserving both historical failures and all plans."""

import csv
import gzip
import json
import math
import subprocess
import sys
import large
from bench95 import HERE, TMP, check_lp, digest

large.prepare()
data = HERE / "raw.csv"
archive = HERE / "raw.json.gz"
builds = ("parent", "separate", "gates")
if "--run" in sys.argv:
    pts = {}
    with data.open("w") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(
            "build seed budget status seconds primal dual nodes sha256".split()
        )
        for seed in range(3):
            for j in range(3):
                b = builds[(j + seed) % 3]
                proc = subprocess.run(
                    [TMP / b, large.RAW, "2", str(seed)],
                    check=True,
                    capture_output=True,
                    text=True,
                    timeout=32,
                )
                header, *body = proc.stdout.splitlines()
                elapsed, status, p, d, n = header.split()
                if math.isfinite(float(p)):
                    pt = {k: float(v) for k, v in (s.split() for s in body)}
                    assert len(pt) == len(body)
                    pts[b + str(seed)] = pt
                writer.writerow(
                    (b, seed, 2, status, elapsed, p, d, n, digest(large.RAW))
                )
    archive.write_bytes(
        gzip.compress(json.dumps(pts, sort_keys=True).encode(), mtime=0)
    )
rows = list(csv.DictReader(data.open()))
assert [(r["build"], int(r["seed"])) for r in rows] == [
    (builds[(j + i) % 3], i) for i in range(3) for j in range(3)
]
pts = json.loads(gzip.decompress(archive.read_bytes()))
checks = []
for r in rows:
    assert r["sha256"] == digest(large.RAW) and r["budget"] == "2"
    if r["build"] == "gates":
        assert r["status"] == "Feasible" and float(r["dual"]) <= 1051266.38 <= float(
            r["primal"]
        )
        checks.append((pts[r["build"] + r["seed"]], float(r["primal"])))
    else:
        print("historical status", r["build"], r["seed"], r["status"])
assert len(checks) == len(pts)
large.check_original(checks, check_lp)
print(len(checks), "verified original model plans")
