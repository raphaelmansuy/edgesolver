"""Select one model per new name family by hash, from smaller to larger strata."""

from pathlib import Path
import csv
import sys
import hashlib
import re


def family(name):
    return re.split("[^a-z]", name.lower(), 1)[0] or name.lower()


spec = Path(__file__).resolve().parents[1]
prior = {
    r["instance"]
    for path in ["unseen/check20.csv", "unseen/all0.csv", "audit67/panel.csv"]
    for r in csv.DictReader((spec / path).open())
}
seen = set(map(family, prior))
pool = []
for entry in Path(sys.argv[1]).read_text().split("<tr>"):
    if "instance_details_" not in entry:
        continue
    x = re.sub("<[^>]*>", "", entry.split("</tr>")[0]).split()
    if x[-1] == "Infeasible" or "crypt" in x[0].lower():
        continue
    pool.append((x[0], int(x[1]), int(x[5]), int(x[6]), x[-2], x[-1]))
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(["instance", "columns", "rows", "nnz", "class", "reference"])
for lo, hi in [(0, 20000), (20000, 60000), (60000, 150000), (150000, 350000)]:
    count = 0
    for r in sorted(
        pool, key=lambda r: hashlib.sha256(("01c760e5:" + r[0]).encode()).digest()
    ):
        f = family(r[0])
        if lo < r[3] <= hi and f not in seen:
            seen.add(f)
            out.writerow(r)
            count += 1
            if count == 3:
                break
    assert count == 3
