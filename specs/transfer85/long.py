"""Repeat the ten-second panel with the final binary, sharing original peer measurements."""

import csv
import gzip
import json
import sys
from concurrent.futures import ProcessPoolExecutor
from run85 import HERE, LONG, source, solve, emit
from replay import check, score


def run(item):
    n, binary = item
    with source(n) as path:
        r = solve((n, 0, 10, "edge"), path, prefix="transfer85-long-", binary=binary)
    return dict(r, build="edge", tag="long")


def verify(pack):
    archive = HERE / "long.json.gz"
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    rows = list(csv.DictReader((HERE / "long.csv").open()))
    assert [r["instance"] for r in rows] == list(LONG)
    assert all(
        (r["seed"], r["budget"], r["solver"], r["tag"]) == ("0", "10", "edge", "long")
        for r in rows
    )
    peers = [
        r for r in csv.DictReader((HERE / "peers.csv").open()) if r["budget"] == "10"
    ]
    for r in peers:
        assert r.pop("layout") == ""
        r["solver"] = r["build"]
    score(rows + peers, LONG, ["edge", "base", "highs", "scip"])
    used = set()
    for n, r in zip(LONG, rows, strict=True):
        with source(n) as path:
            used.update(check(path, [r], LONG[n], points, pack, "transfer85"))
    assert used == points.keys()
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    print(len(used), "verified points")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if len(sys.argv) > 1 and sys.argv[1] != "--pack":
        with ProcessPoolExecutor(2) as pool:
            emit(pool.map(run, [(n, sys.argv[1]) for n in LONG]))
    else:
        verify("--pack" in sys.argv)
