"""Freeze the panel before reading solver results. Same four size strata as review 69."""

from pathlib import Path
import csv
import hashlib
import re
import sys
import subprocess

revision = "9d7cace97c7c16976e6e214b64afa77f6813a4c4"
snapshot = Path(sys.argv[1])
assert (
    hashlib.sha256(snapshot.read_bytes()).hexdigest()
    == "cbd74ea7d59ff8f2f0214d110aeb9002dcef53fd13dce30526d62a95714f51d2"
)


def family(name):
    return re.split("[^a-z]", name.lower(), 1)[0] or name.lower()


history = subprocess.check_output(
    [
        "git",
        "grep",
        "-h",
        "-I",
        "-E",
        ".",
        revision,
        "--",
        "specs/*.csv",
        "specs/*.md",
        "src/*.rs",
        "tests/*.rs",
        "README.md",
    ]
).decode(errors="replace")
pool = []
seen = set()
for entry in snapshot.read_text().split("<tr>"):
    if "instance_details_" not in entry:
        continue
    x = re.sub("<[^>]*>", "", entry.split("</tr>")[0]).split()
    if x[0] in history:
        seen.add(family(x[0]))
    if x[-1] == "Infeasible" or "crypt" in x[0].lower():
        continue
    pool.append((x[0], int(x[1]), int(x[5]), int(x[6]), x[-2], x[-1]))
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(["instance", "columns", "rows", "nnz", "class", "reference"])
for lo, hi in [(0, 20000), (20000, 60000), (60000, 150000), (150000, 350000)]:
    count = 0
    for r in sorted(
        pool, key=lambda r: hashlib.sha256((revision + ":" + r[0]).encode()).digest()
    ):
        f = family(r[0])
        if lo < r[3] <= hi and f not in seen:
            seen.add(f)
            out.writerow(r)
            count += 1
            if count == 3:
                break
    assert count == 3
