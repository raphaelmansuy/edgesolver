"""Metamorphic regression test. Check the model signature and both builds."""

import csv
import gzip
import json
import sys
from pathlib import Path
from bench92 import HERE, LABELS, source, bench, panels
from order import variant, prepare

WATCH = panels["targets"]
PAIRED = LABELS[:2]


def jobs():
    for i, n in enumerate(WATCH):
        for j, layout in enumerate(("rows", "columns")):
            for k in range(2):
                yield n, layout, PAIRED[(i + j + k) % 2]


def execute():
    for i, (n, layout, t) in enumerate(jobs()):
        start = bench.perf_counter()
        r = bench.solve(
            (n, 0, 2, "edge"),
            variant(n, layout),
            prefix=f"perm92-{layout}-{t}-",
            binary=Path("tmp/92") / t,
        )
        r["wall"] = round(bench.perf_counter() - start, 6)
        r["layout"] = layout
        r["tag"] = t
        if i == 0:
            out = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
            out.writeheader()
        out.writerow(r)
        sys.stdout.flush()


def verify(pack):
    rows = list(csv.DictReader((HERE / "layout.csv").open()))
    assert [(r["instance"], r["layout"], r["tag"]) for r in rows] == list(jobs())
    arc = HERE / "layout.json.gz"
    points = {} if pack else json.loads(gzip.decompress(arc.read_bytes()))
    used = set()
    for n, ref in WATCH.items():
        for layout in ("rows", "columns"):
            g = [r for r in rows if r["instance"] == n and r["layout"] == layout]
            assert all(
                r["solver"] == "edge" and r["seed"] == "0" and r["budget"] == "2"
                for r in g
            )
            used.update(
                bench.check(source(n), g, ref, points, pack, "perm92-" + layout)
            )
            for r in g:
                print(n, layout, r["tag"], r["primal"] or "-", r["dual"] or "-")
    assert used == points.keys()
    print(len(used), "assignments from", len(rows), "calls")
    if pack:
        arc.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    Path("tmp/71").mkdir(exist_ok=True)
    for n in WATCH:
        prepare(n, source=source(n))
    if "--run" in sys.argv:
        execute()
    elif "--prepare" not in sys.argv:
        verify("--pack" in sys.argv)
