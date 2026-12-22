"""Fixed comparison panel, seed controls and fresh families."""

from concurrent.futures import ProcessPoolExecutor
import csv
from pathlib import Path
import sys
from time import perf_counter

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "relax78"))
from run78 import FRESH, ALL, source as old, solve, emit, variant, permute  # noqa: E402

NEW = {
    r["instance"]: r["reference"] for r in csv.DictReader((HERE / "panel.csv").open())
}
PANEL = FRESH | NEW | ALL
MISSES = list(FRESH)[1:]
MODES = [f"joint79-{i}" for i in range(3)]


def source(name):
    return Path("tmp/79") / (name + ".mps") if name in NEW else old(name)


def setup():
    for n in MISSES:
        permute(n, MODES, source(n))


def jobs(labels):
    for sec, seed in [(2, 0), (2, 1), (2, 2), (10, 0)]:
        for i, n in enumerate(PANEL if (sec, seed) == (2, 0) else MISSES):
            for k in range(len(labels)):
                yield labels[(i + k + seed) % len(labels)], n, seed, sec, ""
    if labels in (["edge"], ["shipping"]):
        for n in MISSES:
            for mode in MODES:
                yield labels[0], n, 0, 2, mode


def task(t):
    binary, label, n, seed, sec, mode = t
    tag = label + mode
    start = perf_counter()
    r = solve(
        (n, seed, sec, "edge" if label in ("base", "shipping") else label),
        variant(n, mode) if mode else source(n),
        prefix=f"transfer79-{tag}-",
        original=source(n),
        binary=binary,
    )
    return dict(
        r, build=label, tag=tag, layout=mode, wall=round(perf_counter() - start, 6)
    )


if __name__ == "__main__":
    binary, *labels = sys.argv[1:]
    if labels in (["edge"], ["shipping"]):
        setup()
    with ProcessPoolExecutor(2) as pool:
        emit(pool.map(task, [(binary, *j) for j in jobs(labels)]))
