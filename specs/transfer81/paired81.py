"""Rotate the execution order across the parent, retention alone and both changes."""

import csv
import gzip
import json
from concurrent.futures import ProcessPoolExecutor
from time import perf_counter
import sys
from run81 import PANEL, NEW, HERE, source, solve, emit
from replay import check, score

LABELS = ["base", "retain", "edge"]


def jobs():
    for i, n in enumerate(PANEL):
        for label in LABELS[i % 3 :] + LABELS[: i % 3]:
            yield n, label, 2
    for n in ("sct2", "thor50dday"):
        for label in LABELS[::-1]:
            yield n, label, 10


def run(args):
    (n, label, budget), binary = args
    tag = label + "-paired"
    start = perf_counter()
    r = solve(
        (n, 0, budget, "edge"), source(n), prefix=f"transfer81-{tag}-", binary=binary
    )
    return dict(r, build=label, tag=tag, wall=round(perf_counter() - start, 6))


def verify(pack):
    archive = HERE / "paired.json.gz"
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    rows = list(csv.DictReader((HERE / "paired.csv").open()))
    assert [(r["instance"], r["build"], int(r["budget"])) for r in rows] == list(jobs())
    assert all(
        r["solver"] == "edge"
        and r["seed"] == "0"
        and r["tag"] == r["build"] + "-paired"
        for r in rows
    )
    for panel in [PANEL, NEW]:
        print("panel", len(panel), "2 seconds")
        group = [
            dict(r, solver=r["build"])
            for r in rows
            if r["budget"] == "2" and r["instance"] in panel
        ]
        score(group, panel, ["edge", "base", "retain"])
        for lab in LABELS:
            print(
                lab,
                "within wall",
                sum(float(r["wall"]) <= 2 for r in group if r["solver"] == lab),
            )
    used = set()
    for name, v in PANEL.items():
        group = [r for r in rows if r["instance"] == name]
        used.update(check(source(name), group, v, points, pack, "transfer81"))
    assert used == points.keys()
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    print(len(used), "assignments from", len(rows), "calls")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if len(sys.argv) == 4:
        binaries = dict(zip(LABELS, sys.argv[1:]))
        with ProcessPoolExecutor(2) as pool:
            emit(pool.map(run, [(j, binaries[j[1]]) for j in jobs()]))
    else:
        verify("--pack" in sys.argv)
