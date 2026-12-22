"""Reuse the pinned catalog and history screen, then rank unseen groups first."""

import csv
import hashlib
import math
import re
import sys
from pathlib import Path

namespace = {}
exec(
    Path("specs/assessment86/freeze.py").read_text().split("seen = set().union")[0],
    namespace,
)
pool, blocked, families, REV = (
    namespace[k] for k in ("pool", "blocked", "families", "REV")
)
for folder in (
    "assessment86",
    "transfer87",
    "transfer88",
    "transfer89",
    "transfer90",
    "transfer91",
):
    blocked.update(
        r["instance"] for r in csv.DictReader(open(f"specs/{folder}/panel.csv"))
    )
blocked.update(r["instance"] for r in csv.DictReader(open("specs/transfer92/runs.csv")))
seen = set().union(*(families(x) for x in pool if x[0] in blocked))
ranked = sorted(
    pool, key=lambda r: hashlib.sha256((REV + ":93:" + r[0]).encode()).digest()
)
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(
    ["instance", "columns", "rows", "nnz", "group", "class", "reference", "overlap"]
)
picked = set()
for lo, hi in ((0, 40000), (40000, 150000), (150000, 400000), (400000, 850000)):
    count = 0
    for x in sorted(ranked, key=lambda row: bool(families(row) & seen)):
        n = x[0]
        if (
            n in blocked
            or families(x) & picked
            or not lo < float(x[6]) <= hi
            or n.endswith("i")
            or re.search("crypt|aes|rsa|sha[0-9]", n, re.I)
        ):
            continue
        try:
            v = float(x[-1])
        except ValueError:
            continue
        if not math.isfinite(v):
            continue
        out.writerow([n, x[1], x[5], x[6], *x[-3:], int(bool(families(x) & seen))])
        picked.update(families(x))
        count += 1
        if count == 2:
            break
