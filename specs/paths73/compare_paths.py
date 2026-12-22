"""Matched solver trials on assessment 71 and the implied-row control."""

import csv
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "transfer72"))
from control import prepare, path, solve  # noqa: E402


def run(job):
    name, budget, label, binary = job
    backend = label if label in ("highs", "scip") else "edge"
    source = path if name == "deleted" else Path("tmp/71") / (name + ".mps")
    r = solve(
        (name, 0, int(budget), backend),
        source,
        prefix=f"paths73-{label}-",
        binary=binary,
    )
    return dict(r, solver=label)


if __name__ == "__main__":
    label, binary, budgets, *names = sys.argv[1:]
    if not names:
        names = [
            r["instance"]
            for r in csv.DictReader((HERE.parent / "assessment71/panel.csv").open())
        ] + ["deleted"]
    if "deleted" in names:
        prepare()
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
