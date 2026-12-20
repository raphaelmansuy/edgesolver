"""One separate longer run and independent replay on the first million-task input."""

import argparse
import gzip
import json
from pathlib import Path

from bottleneck import inputs, replay
from industrial import million
from wide import FIELDS

p = argparse.ArgumentParser(description=__doc__)
p.add_argument("directory", type=Path)
p.add_argument("--run", action="store_true")
args = p.parse_args()
src, data, refs = inputs(all_sizes=True)
name = "lta81"
file = args.directory / "long.json.gz"
if args.run:
    [(row, order)] = million(src, name, data[name], 30)
    with gzip.open(file, "xt", compresslevel=2) as f:
        json.dump(
            [dict(zip(FIELDS + ["output_s"], row, strict=True)), order],
            f,
            separators=(",", ":"),
        )
with gzip.open(file, "rt") as f:
    r, order = json.load(f)
assert (
    r["instance"] == name
    and r["seconds"] == 30
    and r["workers"] == 4
    and r["seed"] == 1
)
assert r["lb"] <= refs[name][20] and refs[name][19] <= r["ub"]
assert replay(data[name], order) == r["ub"]
assert r["status"] == ("Optimal" if r["lb"] == r["ub"] else "Feasible")
print(json.dumps(r, indent=2))
