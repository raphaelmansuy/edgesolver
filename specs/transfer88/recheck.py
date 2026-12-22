"""Reverse the first comparison order for repeated losses on the final build."""

import csv
import gzip
import json
import sys
from statistics import median
from bench88 import HERE, FRESH, DEV, PAIRED, jobs, run, source, bench


def models():
    old = {
        (r["instance"], r["seed"]): r
        for r in csv.DictReader((HERE / "runs.csv").open())
        if r["tag"] == "base"
    }
    new = {
        (r["instance"], r["seed"]): r
        for r in csv.DictReader((HERE / "final.csv").open())
        if r["budget"] == "2"
    }
    assert old.keys() == new.keys()
    both = set()
    for n in FRESH | DEV:
        for metric, s in (("primal", 1), ("dual", -1)):
            losses = 0
            for k in old:
                if k[0] != n or not old[k][metric] or not new[k][metric]:
                    continue
                a, b = float(old[k][metric]), float(new[k][metric])
                losses += s * (b - a) > 1e-6 * max(1.0, abs(a), abs(b))
            if losses >= 2:
                both.add(n)
    return both


def reverse():
    watch = models()
    for n, seed, b, t in jobs():
        if n in watch and t in PAIRED:
            yield n, seed, b, "base" if t == "edge" else "edge"


def verify(pack):
    rows = list(csv.DictReader((HERE / "recheck.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["tag"]) for r in rows
    ] == list(reverse())
    arc = HERE / "recheck.json.gz"
    points = {} if pack else json.loads(gzip.decompress(arc.read_bytes()))
    used = set()
    for n in sorted(models()):
        group = [r for r in rows if r["instance"] == n]
        used.update(
            bench.check(source(n), group, (FRESH | DEV)[n], points, pack, "reverse88")
        )
        for t in ("base", "edge"):
            g = [r for r in group if r["tag"] == t]

            def mid(key):
                values = [float(r[key]) for r in g if r[key]]
                return median(values) if values else "-"

            print(
                n,
                t,
                "plans",
                sum(bool(r["primal"]) for r in g),
                "median primal",
                mid("primal"),
                "dual",
                mid("dual"),
            )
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
    if "--run" in sys.argv:
        run(reverse, "reverse88", "final")
    else:
        verify("--pack" in sys.argv)
