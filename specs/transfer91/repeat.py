"""Repeat all candidate jobs or run a target-only sensitivity check."""

import csv
import gzip
import json
import sys
from bench91 import HERE, jobs, run, bench, source

if not __debug__:
    raise RuntimeError("enable assertions")

targets = ("Test3", "blend2", "neos-4760493-puerua")


def schedule():
    for row in reversed(list(jobs())):
        if row[-1] == "edge" and (not sensitivity or row[0] in targets):
            yield row


sensitivity = "--reverse" in sys.argv
if "--run" in sys.argv:
    run(schedule, prefix="reverse91" if sensitivity else "transfer91")
elif sensitivity:
    rows = list(csv.DictReader((HERE / "reverse.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["tag"]) for r in rows
    ] == list(schedule())
    archive = HERE / "reverse.json.gz"
    pack = "--pack" in sys.argv
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    paired = {
        (r["instance"], r["seed"]): r["dual"]
        for r in csv.DictReader((HERE / "runs.csv").open())
        if r["tag"] == "edge"
    }
    assert all(r["dual"] == paired[r["instance"], r["seed"]] for r in rows)
    used = set()
    from bench91 import DEV

    for n in targets:
        used.update(
            bench.check(
                source(n),
                [r for r in rows if r["instance"] == n],
                DEV[n],
                points,
                pack,
                "reverse91",
            )
        )
    assert used == points.keys()
    print(len(used), "plans verified in", len(rows), "additional calls")
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
else:

    def key(r):
        return r["instance"], int(r["seed"]), int(r["budget"]), r["tag"]

    rows = list(csv.DictReader((HERE / "trial" / "runs.csv").open()))
    replacement = list(csv.DictReader((HERE / "candidate.csv").open()))
    assert list(map(key, rows)) == list(jobs())
    assert list(map(key, replacement)) == list(schedule())
    lookup = {key(r): r for r in replacement}
    writer = csv.DictWriter(sys.stdout, fieldnames=rows[0].keys(), lineterminator="\n")
    writer.writeheader()
    for r in rows:
        writer.writerow(lookup.get(key(r), r))
