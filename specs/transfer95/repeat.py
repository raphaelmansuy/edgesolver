"""Revisit the single plan loss and repeat the proof on the lint-clean release."""

import csv
import gzip
import json
import sys
from statistics import median
import bench95 as bench

here = bench.HERE
bench.large.prepare()
bench.prepare(bench.TARGET, source=bench.source(bench.TARGET))
bench.FILES["edge"] = "final"
name = bench.large.NAME
jobs = [(n, s, 2, "edge") for n in bench.LAYOUTS for s in range(3)]
jobs.extend(
    (name, s, 2, ("edge", "base")[(s + j) % 2]) for s in range(3) for j in range(2)
)
bench.PREFIX = "repeat95"
data = here / "repeat.csv"
f = here / "repeat.json.gz"
if "--run" in sys.argv:
    with data.open("w") as out:
        for i, job in enumerate(jobs):
            r = bench.call(job)
            r["tag"] = r["solver"]
            if not i:
                w = csv.DictWriter(out, fieldnames=list(r), lineterminator="\n")
                w.writeheader()
            w.writerow(r)
            out.flush()
rows = list(csv.DictReader(data.open()))
assert [
    (r["instance"], int(r["seed"]), int(r["budget"]), r["solver"]) for r in rows
] == jobs
pack = "--pack" in sys.argv
pts = {} if pack else json.loads(gzip.decompress(f.read_bytes()))
used = set()
for n, v in ({k: -16 for k in bench.LAYOUTS} | {name: bench.NEW[name]}).items():
    g = [r for r in rows if r["instance"] == n]
    used.update(bench.check(bench.source(n), g, v, pts, pack, bench.PREFIX))
    if n == name:
        bench.large.check_original(
            [
                (
                    pts[f"repeat95-{r['solver']}-{name}-2-{r['seed']}-edge"],
                    float(r["primal"]),
                )
                for r in g
            ],
            bench.check_lp,
        )
    for lab in sorted({r["solver"] for r in g}):
        group = [r for r in g if r["solver"] == lab]
        print(
            n,
            lab,
            "optimal",
            sum(r["status"] == "Optimal" for r in group),
            "medians time/primal/dual",
            *(
                median(float(r[k]) for r in group)
                for k in ("seconds", "primal", "dual")
            ),
        )
assert used == pts.keys()
if pack:
    f.write_bytes(gzip.compress(json.dumps(pts, sort_keys=True).encode(), mtime=0))
