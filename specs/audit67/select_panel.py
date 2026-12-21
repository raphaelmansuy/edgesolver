"""Select before solving. Supply the MIPLIB benchmark HTML snapshot as argv[1]."""

from pathlib import Path
import csv
import re
import sys
import hashlib

root = Path(__file__).resolve().parents[1]
seen = {
    r["instance"]
    for f in ["unseen/check20.csv", "unseen/all0.csv"]
    for r in csv.DictReader((root / f).open())
}
pool = []
for part in Path(sys.argv[1]).read_text().split("<tr>"):
    if "instance_details_" not in part:
        continue
    x = re.sub("<[^>]*>", "", part.split("</tr>")[0]).split()
    if x[0] not in seen and int(x[6]) <= 150000 and "crypt" not in x[0].lower():
        pool.append((x[0], int(x[1]), int(x[5]), int(x[6]), x[-2], x[-1]))


def rank(x):
    return hashlib.sha256(("8b68a0f:" + x[0]).encode()).digest()


w = csv.writer(sys.stdout, lineterminator="\n")
w.writerow(["instance", "columns", "rows", "nnz", "class", "reference"])
finite = sorted((r for r in pool if r[-1] != "Infeasible"), key=lambda r: (r[3], r[0]))
for i in range(3):
    group = finite[len(finite) * i // 3 : len(finite) * (i + 1) // 3]
    w.writerows(sorted(group, key=rank)[:4])
w.writerows(sorted((r for r in pool if r[-1] == "Infeasible"), key=rank)[:2])
print(len(pool), len(finite), file=sys.stderr)
