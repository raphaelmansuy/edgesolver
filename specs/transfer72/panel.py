"""Run the assessment panel with a specified binary and save raw results."""

from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
import csv
import sys
from trial import HERE, solve


def run(job):
    name, budget, label, binary = job
    backend = label if label in ("highs", "scip") else "edge"
    r = solve(
        (name, 0, int(budget), backend),
        Path("tmp/71") / (name + ".mps"),
        prefix=f"transfer72-{label}-",
        binary=binary,
    )
    return dict(r, solver=label)


if __name__ == "__main__":
    label, binary, budgets, *names = sys.argv[1:]
    if not names:
        names = [
            r["instance"]
            for r in csv.DictReader((HERE.parent / "assessment71/panel.csv").open())
        ]
    with ProcessPoolExecutor(2) as pool:
        for i, r in enumerate(
            pool.map(
                run, [(n, b, label, binary) for b in budgets.split(",") for n in names]
            )
        ):
            if i == 0:
                w = csv.DictWriter(sys.stdout, fieldnames=r, lineterminator="\n")
                w.writeheader()
            w.writerow(r)
            sys.stdout.flush()
