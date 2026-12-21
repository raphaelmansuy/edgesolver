"""Compare saved binaries at the same budget. No starting points or objective targets."""

import csv
import sys
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor

HERE = Path(__file__).resolve().parent
AUDIT = HERE.parent / "audit67"
sys.path.insert(0, str(AUDIT))
from run import solve  # noqa: E402
from order import signature, permute, ROOTS, DATA  # noqa: E402
from score import read  # noqa: E402


def jobs():
    for i, row in enumerate(read("panel")):
        name = row["instance"]
        src = DATA / "data" / (name + ".mps")
        labels = ["base", "edge", "highs", "scip"]
        for j in range(4):
            yield src, src, "panel", labels[(i + j) % 4]
    for name, root in [("ns1208400", ROOTS[1]), ("neos859080", DATA / "data")]:
        orig = root / (name + ".mps")
        sig = signature(orig)
        for i, seed in enumerate([0, 67, 68, *range(101, 109)]):
            target = orig
            if seed:
                target = Path("tmp/68") / str(seed) / orig.name
                target.parent.mkdir(parents=True, exist_ok=True)
                permute(orig, target, seed)
                assert signature(target) == sig
            labels = ["base", "edge", "highs", "scip"] if i < 3 else ["edge"]
            for j in range(len(labels)):
                yield orig, target, str(seed), labels[(i + j) % len(labels)]
    for mode in ["columns", "rows"]:
        for seed in [67, 68]:
            orig = ROOTS[1] / "ns1208400.mps"
            target = Path("tmp/68") / (mode + str(seed)) / orig.name
            target.parent.mkdir(parents=True, exist_ok=True)
            permute(orig, target, seed, mode)
            assert signature(target) == signature(orig)
            yield orig, target, mode + str(seed), "edge"


def measure(job):
    orig, src, layout, solver = job
    label = "edge" if solver == "base" else solver
    binary = "tmp/68/base" if solver == "base" else "target/release/edgesolver"
    row = solve(
        (orig.stem, 0, 2, label), src, f"iter68-{layout}-{solver}-", orig, binary
    )
    row["solver"] = solver
    assert not row["status"].startswith(("Error", "Rejected")), row
    return dict(layout=layout, **row)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    with ProcessPoolExecutor(3) as pool:
        for k, r in enumerate(pool.map(measure, list(jobs()))):
            if not k:
                w = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
                w.writeheader()
            w.writerow(r)
            sys.stdout.flush()
