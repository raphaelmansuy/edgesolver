"""Serial AB/BA rerun of every final loss in the paired comparison."""

from repeat85 import run, HERE, PANEL, source, emit, compare, check
import gzip
import csv
import json
import sys


def jobs():
    rows = list(csv.DictReader((HERE / "proved.csv").open()))
    for n in PANEL:
        pair = {r["build"]: r for r in rows if r["instance"] == n}
        if any(
            "1" in compare([pair], "base", metric).split("/")[2:5:2]
            for metric in ["primal", "dual"]
        ):
            for i, lab in enumerate(["base", "edge", "edge", "base"]):
                yield n, lab, "loss" + str(i)


def verify(pack):
    rows = list(csv.DictReader((HERE / "losses.csv").open()))
    assert [(r["instance"], r["build"], r["tag"]) for r in rows] == [
        (n, lab, t + lab) for n, lab, t in jobs()
    ]
    assert all(
        r["budget"] == "2" and r["seed"] == "0" and r["solver"] == "edge" for r in rows
    )
    archive = HERE / "losses.json.gz"
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    used = set()
    for name in sorted({r["instance"] for r in rows}):
        group = [r for r in rows if r["instance"] == name]
        for r in group:
            print(name, r["build"], r["primal"] or "missing", r["dual"])
        with source(name) as path:
            used.update(check(path, group, PANEL[name], points, pack, "transfer85"))
    assert used == points.keys()
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    print(len(used), "witnesses")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if len(sys.argv) == 3:
        emit(
            run((n, lab, sys.argv[1 if lab == "base" else 2], tag))
            for n, lab, tag in jobs()
        )
    else:
        verify("--pack" in sys.argv)
