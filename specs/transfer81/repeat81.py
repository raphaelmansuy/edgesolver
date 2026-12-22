"""Serial paired retest of observed losses against the parent."""

import csv
import json
import gzip
from statistics import median
import sys
from run81 import PANEL as ALL, HERE, source, solve, emit
from replay import check
from score import compare


def jobs():
    pairs = {n: {} for n in ALL}
    for label in ["base", "edge"]:
        for r in csv.DictReader(
            (HERE / ("peers.csv" if label == "base" else "edge.csv")).open()
        ):
            if (
                r["build"] == label
                and r["budget"] == "2"
                and r["seed"] == "0"
                and not r["layout"]
            ):
                pairs[r["instance"]][label] = r
    clean = {n: {} for n in ALL}
    for r in csv.DictReader((HERE / "paired.csv").open()):
        if r["budget"] == "2":
            clean[r["instance"]][r["build"]] = r
    for n in ALL:
        if any(
            compare([p[n]], "base", k).split("/")[2:5:2].count("1")
            for k in ("primal", "dual")
            for p in (pairs, clean)
        ):
            for i in range(2):
                for label in ["base", "edge"] if i % 2 == 0 else ["edge", "base"]:
                    yield n, label, label + str(i)


def run(n, label, tag, parent, edge):
    r = solve(
        (n, 0, 2, "edge"),
        source(n),
        prefix=f"transfer81-{tag}-",
        binary=parent if label == "base" else edge,
    )
    return dict(r, build=label, tag=tag)


def verify(pack):
    archive = HERE / "repeated.json.gz"
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    rows = list(csv.DictReader((HERE / "repeat.csv").open()))
    assert [(r["instance"], r["build"], r["tag"]) for r in rows] == list(jobs())
    assert all(
        (r["solver"], r["seed"], r["budget"]) == ("edge", "0", "2") for r in rows
    )
    used = set()
    for name in sorted({r["instance"] for r in rows}):
        group = [r for r in rows if r["instance"] == name]
        for label in ("base", "edge"):
            for k in ("primal", "dual"):
                vals = [float(r[k]) for r in group if r["build"] == label and r[k]]
                print(name, label, k, vals, median(vals) if vals else None)
        used.update(check(source(name), group, ALL[name], points, pack, "transfer81"))
    assert used == points.keys()
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    print(len(used), "assignments from", len(rows), "repeats")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if len(sys.argv) == 3:
        emit(run(*j, *sys.argv[1:]) for j in jobs())
    else:
        verify("--pack" in sys.argv)
