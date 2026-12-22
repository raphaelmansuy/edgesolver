"""Serial paired retest of observed losses against the parent."""

import csv
import json
from statistics import median
import sys
from run78 import ALL, HERE, source, solve, emit
from replay import check
from score import compare


def jobs():
    pairs = {n: {} for n in ALL}
    for label in ["base", "edge"]:
        for r in csv.DictReader((HERE / (label + ".csv")).open()):
            if r["budget"] == "2" and r["seed"] == "0" and not r["layout"]:
                pairs[r["instance"]][label] = r
    for n, pair in pairs.items():
        if any(
            compare([pair], "base", k).split("/")[2:3] == ["1"]
            for k in ("primal", "dual")
        ):
            for i in range(4):
                for label in ["base", "edge"] if i % 2 == 0 else ["edge", "base"]:
                    yield n, label, label + str(i)


def run(n, label, tag, parent, edge):
    r = solve(
        (n, 0, 2, "edge"),
        source(n),
        prefix=f"relax78-{tag}-",
        binary=parent if label == "base" else edge,
    )
    return dict(r, build=label, tag=tag)


def verify(pack):
    archive = HERE / "repeated.json"
    points = {} if pack else json.loads(archive.read_text())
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
        used.update(check(source(name), group, ALL[name], points, pack, "relax78"))
    assert used == points.keys()
    if pack:
        archive.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )
    print(len(used), "assignments from", len(rows), "repeats")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if len(sys.argv) == 3:
        emit(run(*j, *sys.argv[1:]) for j in jobs())
    else:
        verify("--pack" in sys.argv)
