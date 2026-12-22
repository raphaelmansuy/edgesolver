"""Offline LP lower bounds. Only count exact domination on the binary64 import."""

import csv
import gzip
import json
import math
from fractions import Fraction
import sys
from audit import HERE, source, PANEL, digest, hs

sys.path.insert(0, str(HERE.parent / "transfer88"))
from prove import price, tree  # noqa: E402

archive = HERE / "prices.json.gz"
build = "--build" in sys.argv
records = {} if build else json.loads(gzip.decompress(archive.read_bytes()))
rows = list(csv.DictReader((HERE / "runs.csv").open()))
assert len(rows) == 3 * len(PANEL)
w = csv.writer(sys.stdout, lineterminator="\n")
w.writerow(
    [
        "instance",
        "witness",
        "reported_edge",
        "supported_edge",
        "supported_highs",
        "supported_scip",
    ]
)
for n in PANEL:
    f = source(n)
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(f)) != hs.HighsStatus.kError
    p = h.getLp()
    group = {r["solver"]: r for r in rows if r["instance"] == n}
    assert all(r["sha256"] == digest(f) for r in group.values())
    if build:
        for k, v in [("threads", 1), ("solve_relaxation", True), ("time_limit", 8.0)]:
            assert h.setOptionValue(k, v) == hs.HighsStatus.kOk
        # Always try the zero multiplier as well. A missing witness earns no credit.
        records[n] = []
        try:
            records[n].append(tree(p, h, 0, {})[0])
        except (AssertionError, ArithmeticError):
            pass
    lb = []
    for y in [[0] * p.num_row_, *records[n]]:
        try:
            lb.append(price(p, y))
        except ArithmeticError:
            pass
    z = max(lb, default=None)
    if (
        z is not None
        and float(p.offset_).is_integer()
        and all(
            not c or (float(c).is_integer() and t == hs.HighsVarType.kInteger)
            for c, t in zip(p.col_cost_, p.integrality_, strict=True)
        )
    ):
        z = Fraction(math.ceil(z))

    def covered(s):
        val = group[s]["dual"]
        return bool(z is not None and Fraction(float(val)) <= z) if val else None

    w.writerow(
        [
            n,
            float(z) if z is not None else None,
            group["edge"]["dual"],
            *(covered(s) for s in ("edge", "highs", "scip")),
        ]
    )
    sys.stdout.flush()
if build:
    archive.write_bytes(
        gzip.compress(json.dumps(records, separators=(",", ":")).encode(), mtime=0)
    )
assert records.keys() == PANEL.keys()
