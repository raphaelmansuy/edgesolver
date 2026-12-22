"""Full retest after the initial, frozen panel found an overrun."""

import csv
import json
import gzip
from pathlib import Path
import sys
from bench93 import HERE, bench, source, refs, panels

if not __debug__:
    raise RuntimeError("enable assertions")


def initial():
    return [
        r
        for name in ["runs", "short"]
        for r in csv.DictReader((HERE / (name + ".csv")).open())
        if r["tag"] == "edge"
    ]


def run():
    binary = Path("tmp/93/final")
    print(bench.digest(binary), file=sys.stderr)
    for i, r in enumerate(initial()):
        n, seed, limit = r["instance"], int(r["seed"]), json.loads(r["budget"])
        out = bench.solve(
            (n, seed, limit, "edge"), source(n), prefix="final93-edge-", binary=binary
        )
        out["tag"] = "edge"
        if i == 0:
            w = csv.DictWriter(sys.stdout, fieldnames=list(out), lineterminator="\n")
            w.writeheader()
        w.writerow(out)
        sys.stdout.flush()


def verify(pack):
    before = initial()

    def key(r):
        return tuple(
            r[k] for k in ["instance", "sha256", "seed", "budget", "tag", "solver"]
        )

    rows = list(csv.DictReader((HERE / "final.csv").open()))
    assert list(map(key, before)) == list(map(key, rows)) and len(rows) == 82
    path = HERE / "final.json.gz"
    points = {} if pack else json.loads(gzip.decompress(path.read_bytes()))
    used = set()
    for n, v in refs.items():
        used.update(
            bench.check(
                source(n),
                [r for r in rows if r["instance"] == n],
                v,
                points,
                pack,
                "final93",
            )
        )
    assert used == points.keys()
    if pack:
        path.write_bytes(
            gzip.compress(
                json.dumps(points, separators=(",", ":"), sort_keys=True).encode(),
                mtime=0,
            )
        )
    print(len(used), "points checked in", len(rows), "calls")
    for label, panel in {**panels, "overall": refs}.items():
        print(label)
        bench.score(
            [
                r
                for r in rows
                if r["instance"] in panel and r["seed"] == "0" and r["budget"] == "2"
            ],
            panel,
            ["edge"],
        )
    for limit in ("2", "1", "0.5", "0.25"):
        group = [r for r in rows if r["budget"] == limit]
        misses = [
            (r["instance"], r["seed"], r["seconds"])
            for r in group
            if float(r["seconds"]) > float(limit)
        ]
        print(
            limit,
            len(misses),
            "overruns among",
            len(group),
            "max",
            max(float(r["seconds"]) for r in group),
            misses,
        )


if __name__ == "__main__":
    if "--run" in sys.argv:
        run()
    else:
        verify("--pack" in sys.argv)
