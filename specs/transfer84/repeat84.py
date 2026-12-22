"""Paired retest of observed losses against the parent."""

from concurrent.futures import ProcessPoolExecutor
import csv
import json
import gzip
from statistics import median
import sys
from run84 import PANEL as ALL, TARGETS, HERE, source, solve, emit
from replay import check
from score import compare


LONG = "--long" in sys.argv
BUDGET = 10 if LONG else 2
STEM = "long" if LONG else "repeat"


def jobs():
    pairs = {n: {} for n in (TARGETS if LONG else ALL)}
    for label in ["base", "edge"]:
        for r in csv.DictReader(
            (HERE / ("peers.csv" if label == "base" else "edge.csv")).open()
        ):
            if (
                r["build"] == label
                and r["budget"] == str(BUDGET)
                and r["seed"] == "0"
                and not r["layout"]
            ):
                pairs[r["instance"]][label] = r
    for n, pair in pairs.items():
        if any(
            compare([pair], "base", k).split("/")[2:5:2].count("1")
            for k in ("primal", "dual")
        ):
            for i in range(2):
                for label in ["base", "edge"] if i % 2 == 0 else ["edge", "base"]:
                    yield n, label, ("" if LONG else "pair") + label + str(i)


def run(n, label, tag, parent, edge, budget):
    with source(n) as path:
        r = solve(
            (n, 0, budget, "edge"),
            path,
            prefix=f"transfer84-{tag}-",
            binary=parent if label == "base" else edge,
        )
    return dict(r, build=label, tag=tag)


def worker(job):
    return run(*job)


def verify(pack):
    archive = HERE / ("long.json.gz" if LONG else "repeated.json.gz")
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    rows = list(csv.DictReader((HERE / (STEM + ".csv")).open()))
    assert [(r["instance"], r["build"], r["tag"]) for r in rows] == list(jobs())
    assert all(
        (r["solver"], r["seed"], r["budget"]) == ("edge", "0", str(BUDGET))
        for r in rows
    )
    used = set()
    for name in sorted({r["instance"] for r in rows}):
        group = [r for r in rows if r["instance"] == name]
        for label in ("base", "edge"):
            for k in ("primal", "dual"):
                vals = [float(r[k]) for r in group if r["build"] == label and r[k]]
                print(name, label, k, vals, median(vals) if vals else None)
        with source(name) as path:
            used.update(check(path, group, ALL[name], points, pack, "transfer84"))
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
    if LONG:
        sys.argv.remove("--long")
    if len(sys.argv) == 3:
        if LONG:
            with ProcessPoolExecutor(2) as pool:
                emit(pool.map(worker, [(*j, *sys.argv[1:], BUDGET) for j in jobs()]))
        else:
            emit(run(*j, *sys.argv[1:], BUDGET) for j in jobs())
    else:
        verify("--pack" in sys.argv)
