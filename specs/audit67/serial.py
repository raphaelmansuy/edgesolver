"""Post-hoc sensitivity checks. No overlap between solves."""

import csv
import sys
from order import DATA, ROOTS, permute, signature
from run import HERE, solve


def jobs():
    name = "ns1208400"
    path = ROOTS[1] / (name + ".mps")
    for seed in [67, 68]:
        for mode in ["rows", "columns"]:
            label = mode + str(seed)
            out = DATA / label / path.name
            out.parent.mkdir(exist_ok=True)
            permute(path, out, seed, mode)
            assert signature(out) == signature(path)
            yield dict(
                test=label, **solve((name, 0, 2, "edge"), out, label + "-", path)
            )
    solvers = ["edge", "highs", "scip"]
    for i, r in enumerate(csv.DictReader((HERE / "panel.csv").open())):
        for j in range(3):
            yield dict(
                test="serial",
                **solve((r["instance"], 0, 2, solvers[(i + j) % 3]), prefix="serial-"),
            )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    for i, r in enumerate(jobs()):
        if not i:
            w = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
            w.writeheader()
        w.writerow(r)
        sys.stdout.flush()
