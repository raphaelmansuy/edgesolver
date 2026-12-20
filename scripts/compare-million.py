"""Match independently audited large-shop orders with Hexaly's vendor table."""

import csv
from pathlib import Path
from statistics import mean
import sys

# Published 10-minute Hexaly 16.0 column, in tai_j1000_m1000_{1..10} order.
# https://www.hexaly.com/benchmarks/hexaly-vs-cp-optimizer-vs-or-tools-on-the-job-shop-scheduling-problem-jssp
vendor = [
    877025,
    876904,
    878270,
    876534,
    877537,
    875830,
    876140,
    875842,
    876086,
    875021,
]
path = Path(sys.argv[1])


def rows(name):
    with (path / name).open() as f:
        data = {r["instance"]: r for r in csv.DictReader(f)}
    assert len(data) == 10
    return data


short = rows("million-2.csv")
long = rows("million-30.csv")
with (path / "comparison.csv").open() as f:
    ref = {r["instance"]: r for r in csv.DictReader(f)}
out = csv.writer(sys.stdout, lineterminator="\n")
out.writerow(
    "instance published zz_2s zz_30s paper_hex14 vendor_hex16 gap_2s_vs_16_pct gap_30s_vs_16_pct".split()
)
results = []
for i, h in enumerate(vendor, 1):
    name = f"lta{80+i}"
    v = ref[name]
    assert v["published"] == f"tai_j1000_m1000_{i}"
    a, b = [int(d[name]["ub"]) for d in (short, long)]
    assert a == int(v["after_ub"])
    result = [a, b, int(v["hexaly14_ub"]), h, 100 * (a / h - 1), 100 * (b / h - 1)]
    results.append(result)
    out.writerow([name, v["published"], *[round(x, 5) for x in result]])
out.writerow(["mean", "", *[round(mean(c), 5) for c in zip(*results)]])
