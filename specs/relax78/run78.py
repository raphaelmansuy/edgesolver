"""Frozen transfer set, two previous panels and paired target solves."""

import csv
import sys
from pathlib import Path
from time import perf_counter
from concurrent.futures import ProcessPoolExecutor

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "assignment77"))
from run77 import REFS, LABELS as LABELS, emit, permute, variant, solve, source as prev  # noqa: E402
from control77 import CONTROLS, original  # noqa: E402

FRESH = {
    r["instance"]: r["reference"] for r in csv.DictReader((HERE / "panel.csv").open())
}
ALL = REFS | CONTROLS | FRESH
TARGETS = ["milo-v12-6-r2-40-1", "rmatr100-p10"]
MODES = [f"joint78-{i}" for i in range(5)]


def source(n):
    if n in FRESH:
        return Path("tmp/78") / (n + ".mps")
    return original(n) if n in CONTROLS else prev(n)


def jobs(label):
    for n in list(CONTROLS) + list(REFS) + list(FRESH):
        yield n, 0, 2, ""
    for b in (2, 10):
        for k in range(3):
            if b == 2 and k == 0:
                continue
            for n in TARGETS:
                yield n, k, b, ""
    if label == "edge":
        for n in TARGETS:
            for mode in MODES:
                yield n, 0, 2, mode


def setup():
    for n in TARGETS:
        permute(n, MODES, source(n))


def task(t):
    label, binary, n, k, b, mode = t
    tag = label + mode
    solver = "edge" if label == "base" else label
    start = perf_counter()
    r = solve(
        (n, k, b, solver),
        variant(n, mode) if mode else source(n),
        prefix=f"relax78-{tag}-",
        original=source(n),
        binary=binary,
    )
    return dict(
        r, build=label, tag=tag, layout=mode, wall=round(perf_counter() - start, 6)
    )


if __name__ == "__main__":
    label, binary = sys.argv[1:]
    if label == "edge":
        setup()
    with ProcessPoolExecutor(2) as pool:
        emit(pool.map(task, [(label, binary, *j) for j in jobs(label)]))
