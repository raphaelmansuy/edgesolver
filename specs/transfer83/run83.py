"""Fixed comparison panel, seed controls and fresh families."""

from concurrent.futures import ProcessPoolExecutor
import csv
from pathlib import Path
import sys
from time import perf_counter

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "transfer82"))
from run82 import (  # noqa: E402
    NEW as DEV,
    PANEL as PREV,
    source as old,
    solve,
    emit,
)

NEW = {
    r["instance"]: r["reference"] for r in csv.DictReader((HERE / "panel.csv").open())
}
PANEL = DEV | NEW | PREV
TARGETS = list(NEW)


def source(name):
    return Path("tmp/83") / (name + ".mps") if name in NEW else old(name)


def jobs(labels):
    for sec, seed in [(2, 0), (2, 1), (2, 2), (10, 0)]:
        for i, n in enumerate(PANEL if (sec, seed) == (2, 0) else TARGETS):
            for k in range(len(labels)):
                yield labels[(i + k + seed) % len(labels)], n, seed, sec, ""


def task(t):
    binary, label, n, seed, sec, mode = t
    tag = label + mode
    start = perf_counter()
    r = solve(
        (n, seed, sec, "edge" if label == "base" else label),
        source(n),
        prefix=f"transfer83-{tag}-",
        original=source(n),
        binary=binary,
    )
    return dict(
        r, build=label, tag=tag, layout=mode, wall=round(perf_counter() - start, 6)
    )


if __name__ == "__main__":
    binary, *labels = sys.argv[1:]
    with ProcessPoolExecutor(2) as pool:
        emit(pool.map(task, [(binary, *j) for j in jobs(labels)]))
