"""Run baseline, candidate, and peer comparisons on the frozen review panel."""

import csv
from pathlib import Path
import sys
from concurrent.futures import ProcessPoolExecutor

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "audit67"))
from run import solve  # noqa: E402


def run(job):
    name, budget, solver, label = job
    path = Path("tmp/review69") / (name + ".mps")
    binary = {"edge": "target/release/edgesolver", "base": "tmp/70/base"}.get(
        solver, "tmp/70/" + solver
    )
    backend = solver if solver in ["highs", "scip"] else "edge"
    r = solve(
        (name, 0, budget, backend),
        path,
        prefix=f"iter70-{label}-{solver}-",
        binary=binary,
    )
    r["solver"] = solver
    return r


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    label, solvers, budgets, workers, *filters = sys.argv[1:]
    names = [
        r["instance"]
        for r in csv.DictReader((HERE.parent / "review69/panel.csv").open())
        if not filters or r["instance"] in filters
    ]
    labels = solvers.split(",")
    jobs = [
        (name, int(t), labels[(i + j) % len(labels)], label)
        for t in budgets.split(",")
        for j in range(len(labels))
        for i, name in enumerate(names)
    ]
    with ProcessPoolExecutor(int(workers)) as pool:
        for i, r in enumerate(pool.map(run, jobs)):
            if i == 0:
                w = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
                w.writeheader()
            w.writerow(r)
            sys.stdout.flush()
