"""Wait for both builds on each model before advancing to the next."""

import csv
import gzip
import json
import sys
from concurrent.futures import ProcessPoolExecutor
from run85 import HERE, PANEL, TARGETS, NEW, source, solve, emit
from replay import check, score
from score import compare


PROVED = "--proved" in sys.argv
RELEASE = "--release" in sys.argv or PROVED
TAG = "proved" if PROVED else "release" if RELEASE else "pair"


def jobs():
    for i, n in enumerate(PANEL):
        yield [(n, lab) for lab in (["base", "edge"] if i % 2 else ["edge", "base"])]


def run(job):
    n, label, binary, tag = job
    with source(n) as path:
        r = solve(
            (n, 0, 2, "edge"), path, prefix=f"transfer85-{tag}{label}-", binary=binary
        )
    return dict(r, build=label, tag=tag + label)


def paired(binaries):
    with ProcessPoolExecutor(2) as pool:
        for batch in jobs():
            yield from pool.map(run, [(n, lab, binaries[lab], TAG) for n, lab in batch])


def verify(pack):
    archive = HERE / (TAG + ".json.gz" if RELEASE else "repeated.json.gz")
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    rows = list(
        csv.DictReader((HERE / (TAG + ".csv" if RELEASE else "repeat.csv")).open())
    )
    assert [(r["instance"], r["build"]) for r in rows] == [
        j for batch in jobs() for j in batch
    ]
    assert all(
        (r["solver"], r["seed"], r["budget"], r["tag"])
        == ("edge", "0", "2", TAG + r["build"])
        for r in rows
    )
    score([dict(r, solver=r["build"]) for r in rows], PANEL, ["edge", "base"])
    original = [
        r
        for file in ["peers.csv", "edge.csv"]
        for r in csv.DictReader((HERE / file).open())
        if r["budget"] == "2" and r["build"] in ("base", "edge")
    ]

    if RELEASE:
        peers = [
            r
            for r in csv.DictReader((HERE / "peers.csv").open())
            if r["budget"] == "2" and r["build"] in ("highs", "scip")
        ]
        for peer in peers:
            assert peer.pop("layout") == ""
        for subset in (NEW, TARGETS):
            print("panel", len(subset))
            score(
                [
                    dict(r, solver=r["build"])
                    for r in rows + peers
                    if r["instance"] in subset
                ],
                subset,
                ["edge", "base", "highs", "scip"],
            )
        original = list(csv.DictReader((HERE / "repeat.csv").open()))

    def losses(data, metric):
        return {
            n
            for n in PANEL
            if "1"
            in compare(
                [{r["build"]: r for r in data if r["instance"] == n}], "base", metric
            ).split("/")[2:5:2]
        }

    for metric in ["primal", "dual"]:
        a, b = losses(original, metric), losses(rows, metric)
        print(metric, len(a), len(b), "lost twice", sorted(a & b))
    used = set()
    for n in PANEL:
        with source(n) as path:
            used.update(
                check(
                    path,
                    [r for r in rows if r["instance"] == n],
                    PANEL[n],
                    points,
                    pack,
                    "transfer85",
                )
            )
    assert used == points.keys()
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    print(len(used), "assignments from", len(rows), "paired calls")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if RELEASE:
        sys.argv.remove("--proved" if PROVED else "--release")
    if len(sys.argv) == 3:
        emit(paired(dict(zip(["base", "edge"], sys.argv[1:]))))
    else:
        verify("--pack" in sys.argv)
