"""Two-second regression control outside the twelve development instances."""

import csv
import sys
from concurrent.futures import ProcessPoolExecutor
from run77 import HERE, LABELS, emit, solve
from order import original
from replay import check, score

CONTROLS = {
    r["instance"]: r["reference"]
    for r in csv.DictReader((HERE.parent / "review69/panel.csv").open())
}


def jobs():
    for i, n in enumerate(CONTROLS):
        for j in range(4):
            yield n, LABELS[(i + j) % 4]


def task(job):
    name, label, parent, candidate = job
    solver = "edge" if label == "base" else label
    result = solve(
        (name, 0, 2, solver),
        original(name),
        prefix=f"assignment77-{label}-",
        binary=parent if label == "base" else candidate,
    )
    return dict(result, build=label, tag=label)


def replay(points, pack):
    rows = list(csv.DictReader((HERE / "control.csv").open()))
    assert [(r["instance"], r["build"]) for r in rows] == list(jobs())
    for r in rows:
        assert r["tag"] == r["build"] and r["solver"] == (
            "edge" if r["build"] == "base" else r["build"]
        )
        assert r["budget"] == "2" and r["seed"] == "0"
        r["solver"] = r["build"]
    print("second panel")
    score(rows, CONTROLS, LABELS)
    used = set()
    for n, ref in CONTROLS.items():
        used.update(
            check(
                original(n),
                [r for r in rows if r["instance"] == n],
                ref,
                points,
                pack,
                "assignment77",
            )
        )
    return used, len(rows)


if __name__ == "__main__":
    with ProcessPoolExecutor(2) as pool:
        emit(pool.map(task, [(n, label, *sys.argv[1:]) for n, label in jobs()]))
