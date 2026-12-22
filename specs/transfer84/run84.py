"""Paired runs on a frozen panel. Materialize compressed inputs outside the clock."""

from contextlib import contextmanager
from concurrent.futures import ProcessPoolExecutor
import csv
import gzip
from pathlib import Path
from shutil import copyfileobj
import sys
from tempfile import NamedTemporaryFile
from time import perf_counter

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "transfer83"))
from run83 import NEW as DEV, PANEL as PREV, source as old, solve, emit  # noqa: E402

NEW = {
    r["instance"]: r["reference"] for r in csv.DictReader((HERE / "panel.csv").open())
}
PANEL = DEV | NEW | PREV
TARGETS = DEV | NEW


@contextmanager
def source(n):
    if n not in NEW:
        yield old(n)
        return
    with NamedTemporaryFile(dir="tmp/84", suffix=".mps") as f:
        with gzip.open(f"tmp/84/{n}.mps.gz") as src:
            copyfileobj(src, f)
        f.flush()
        yield Path(f.name)


def jobs(labels):
    for sec, cohort in [(2, PANEL), (10, TARGETS)]:
        for i, n in enumerate(cohort):
            selected = labels if n in TARGETS else labels[:1]
            for k in range(len(selected)):
                yield selected[(i + k) % len(selected)], n, 0, sec, ""


def task(t):
    binary, label, n, seed, sec, mode = t
    with source(n) as path:
        start = perf_counter()
        r = solve(
            (n, seed, sec, "edge" if label == "base" else label),
            path,
            prefix=f"transfer84-{label}-",
            original=path,
            binary=binary,
        )
        return dict(
            r,
            build=label,
            tag=label,
            layout=mode,
            wall=round(perf_counter() - start, 6),
        )


if __name__ == "__main__":
    binary, *labels = sys.argv[1:]
    with ProcessPoolExecutor(2) as pool:
        emit(pool.map(task, [(binary, *j) for j in jobs(labels)]))
