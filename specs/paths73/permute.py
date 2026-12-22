"""Replay the two targets and deletion control after joint permutations."""

from compare_paths import solve, prepare, path
from order import prepare as permute, variant
import csv
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

MODES = ["joint1", "joint2", "joint3"]
SOURCES = {n: Path("tmp/71") / (n + ".mps") for n in ("trento1", "tbfp-network")}
SOURCES["deleted"] = path


def run(job):
    name, mode, binary = job
    r = solve(
        (name, 0, 2, "edge"),
        variant(name, mode),
        prefix="paths73-" + mode + "-",
        binary=binary,
        original=SOURCES[name],
    )
    return dict(r, layout=mode)


def setup():
    prepare()
    for name, source in SOURCES.items():
        permute(name, MODES, source)


if __name__ == "__main__":
    setup()
    with ProcessPoolExecutor(2) as pool:
        for i, r in enumerate(
            pool.map(run, [(n, m, sys.argv[1]) for n in SOURCES for m in MODES])
        ):
            if i == 0:
                w = csv.DictWriter(sys.stdout, fieldnames=r, lineterminator="\n")
                w.writeheader()
            w.writerow(r)
            sys.stdout.flush()
