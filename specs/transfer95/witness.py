"""Offline independent bounds from saved prices, using exact binary64 fractions."""

import csv
import gzip
import json
import math
import sys
from fractions import Fraction as Q

import highspy as hs
from bench95 import HERE, NEW, digest, source, large

sys.path.insert(0, str(HERE.parent / "transfer88"))
from prove import tree, price  # noqa: E402

large.prepare()
build = "--build" in sys.argv
path = HERE / "prices.json.gz"
saved = {} if build else json.loads(gzip.decompress(path.read_bytes()))
data = list(csv.DictReader((HERE / "runs.csv").open()))
w = csv.writer(sys.stdout, lineterminator="\n")
w.writerow("instance witness edge supports_edge".split())
for n in NEW:
    (r,) = [r for r in data if r["instance"] == n and r["solver"] == "edge"]
    f = source(n)
    assert digest(f) == r["sha256"]
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(f)) != hs.HighsStatus.kError
    p = h.getLp()
    if build:
        for k, v in [("threads", 1), ("solve_relaxation", True), ("time_limit", 5.0)]:
            assert h.setOptionValue(k, v) == hs.HighsStatus.kOk
        saved[n] = []
        try:
            saved[n].append(tree(p, h, 0, {})[0])
        except (AssertionError, ArithmeticError):
            pass
    vals = []
    for y in [[0] * p.num_row_, *saved[n]]:
        try:
            vals.append(price(p, y))
        except ArithmeticError:
            pass
    z = max(vals, default=None)
    if (
        z is not None
        and float(p.offset_).is_integer()
        and all(
            not c or (float(c).is_integer() and t == hs.HighsVarType.kInteger)
            for c, t in zip(p.col_cost_, p.integrality_, strict=True)
        )
    ):
        z = Q(math.ceil(z))
    w.writerow(
        [
            n,
            float(z) if z is not None else None,
            r["dual"],
            z is not None and Q(float(r["dual"])) <= z,
        ]
    )
    sys.stdout.flush()
assert saved.keys() == NEW.keys()
if build:
    path.write_bytes(
        gzip.compress(json.dumps(saved, separators=(",", ":")).encode(), mtime=0)
    )
