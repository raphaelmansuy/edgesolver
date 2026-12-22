"""Select outside the MIPLIB benchmark, without using solver outcomes."""

import csv
import hashlib
import math
import re
import subprocess
import sys
from pathlib import Path

REV = "b3df7de4908d237566fe54eba19b6e0df47cd40e"


def records(path, digest):
    raw = Path(path).read_bytes()
    assert hashlib.sha256(raw).hexdigest() == digest
    return [
        re.sub("<[^>]*>", "", t.split("</tr>")[0]).split()
        for t in raw.decode().split("<tr>")
        if "instance_details_" in t
    ]


def families(x):
    return {re.split("[^a-z]", x[0].lower(), 1)[0] or x[0].lower()} | (
        {x[-3].lower()} if x[-3] != "–" else set()
    )


pool = records(
    "tmp/86/catalog.html",
    "0e1a6f99b6e3844bec06d19ef157dc98ff83224a36e07b0ec962b0fe67707794",
)
bench = records(
    "tmp/unseen/set.html",
    "cbd74ea7d59ff8f2f0214d110aeb9002dcef53fd13dce30526d62a95714f51d2",
)
history = subprocess.check_output(
    [
        "git",
        "grep",
        "-h",
        "-I",
        "-E",
        ".",
        REV,
        "--",
        "specs",
        "src",
        "tests",
        "README.md",
        "benchmarks",
        "scripts",
    ]
).lower()
blocked = {x[0] for x in bench} | {
    x[0] for x in pool if x[0].lower().encode() in history
}
seen = set().union(*(families(x) for x in pool if x[0] in blocked))
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(["instance", "columns", "rows", "nnz", "group", "class", "reference"])
for lo, hi in [(0, 20000), (20000, 60000), (60000, 150000), (150000, 350000)]:
    count = 0
    for x in sorted(
        pool, key=lambda x: hashlib.sha256((REV + ":" + x[0]).encode()).digest()
    ):
        n = x[0]
        if (
            n in blocked
            or families(x) & seen
            or not lo < float(x[6]) <= hi
            or re.search("crypt|aes|rsa|sha[0-9]", n, re.I)
        ):
            continue
        try:
            v = float(x[-1])
        except ValueError:
            continue
        if not math.isfinite(v):
            continue
        out.writerow([n, x[1], x[5], x[6], *x[-3:]])
        seen.update(families(x))
        count += 1
        if count == 3:
            break
