"""Matched panel and joint permutation runs, with sparse witness capture."""

import csv
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "assessment71"))
from order import prepare, variant, solve  # noqa: E402

REFS = {
    r["instance"]: r["reference"]
    for r in csv.DictReader((HERE.parent / "assessment71/panel.csv").open())
}
TARGETS = ["istanbul-no-cutoff", "rococoC11-011100", "fastxgemm-n2r6s0t2"]
MODES = ["joint74-1", "joint74-2", "joint74-3"]


def original(n):
    return Path("tmp/71") / (n + ".mps")


def setup():
    for n in TARGETS:
        prepare(n, MODES, original(n))


def run(job):
    tag, binary, n, sec, mode = job
    solver = tag if tag in ("highs", "scip") else "edge"
    r = solve(
        (n, 0, sec, solver),
        variant(n, mode) if mode else original(n),
        prefix=f"circuits74-{mode or tag}-",
        original=original(n),
        binary=binary,
    )
    if mode:
        r["layout"] = mode
    return dict(r, solver=solver)


if __name__ == "__main__":
    tag, binary = sys.argv[1:]
    if tag == "shuffle":
        setup()
        jobs = [(tag, binary, n, 2, m) for n in TARGETS for m in MODES]
    else:
        jobs = [(tag, binary, n, b, None) for b in (2, 10) for n in REFS]
    with ProcessPoolExecutor(2) as pool:
        for i, r in enumerate(pool.map(run, jobs)):
            if i == 0:
                w = csv.DictWriter(sys.stdout, fieldnames=r, lineterminator="\n")
                w.writeheader()
            w.writerow(r)
            sys.stdout.flush()
