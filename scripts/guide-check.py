"""Disable peer tie-breaking only. Use the ten controlled seed-1 jobs."""

import argparse
import csv
import sys
from pathlib import Path
from statistics import mean
from exchanges import audit, inputs, measure, read_rows
from vendor import ROOT

if not __debug__:
    raise RuntimeError("Enable assertions")
parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("path", type=Path)
parser.add_argument("--binary", type=Path)
args = parser.parse_args()
p = args.path
src, data, refs = inputs(True)
if args.binary:
    measure(p / "independent", src, data, 3, args.binary)
independent = audit(p / "independent", data, refs, "control")
vendor = {
    r["instance"]: int(r["vendor_hex16"])
    for r in read_rows(ROOT / "specs/dense/vendor.csv")[:-1]
}
rows = {
    r["instance"]: r
    for r in read_rows(p / "runs.csv")
    if r["seed"] == "1" and r["instance"] in vendor
}
assert len(rows) == len(independent) == len(vendor) == 10
table = []
for name, r in sorted(rows.items()):
    other = independent[name, 1]
    a, b = int(other["ub"]), int(r["ub"])
    table.append(
        [
            name,
            a,
            b,
            vendor[name],
            100 * (b / a - 1),
            int(other["repairs"]),
            int(r["repairs"]),
            float(other["solve_s"]),
            float(r["solve_s"]),
        ]
    )
table.append(["mean", *[mean(x) for x in zip(*(r[1:] for r in table))]])
w = csv.writer(sys.stdout, lineterminator="\n")
w.writerow(
    "instance independent guided hex16 guided_vs_independent_pct independent_passes guided_passes independent_s guided_s".split()
)
for name, *row in table:
    w.writerow([name, *[round(x, 6) for x in row]])
