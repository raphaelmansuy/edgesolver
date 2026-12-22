"""Pair a frozen binary and candidate on joint row/column permutations."""

from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
import csv
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "assessment71"))
from order import original, variant, prepare, solve  # noqa: E402

NAMES = {"net12": 214, "radiationm18-12-05": 17566}
MODES = ["original", "rows", "columns"] + [f"joint72-{i}" for i in range(20)]


def run(job):
    name, mode, label = job
    backend = label if label in ["highs", "scip"] else "edge"
    r = solve(
        (name, 0, 2, backend),
        variant(name, mode),
        prefix=f"transfer72-{label}-{mode}-",
        original=original(name),
        binary="tmp/70/v17" if label == "base" else "target/release/edgesolver",
    )
    return dict(r, solver=label, layout=mode)


if __name__ == "__main__":
    label = sys.argv[1]
    if label == "prepare":
        for name in NAMES:
            prepare(name, MODES[1:])
    else:
        assert label in ("base", "edge", "highs", "scip")
        with ProcessPoolExecutor(2) as pool:
            for i, r in enumerate(
                pool.map(run, [(n, m, label) for m in MODES for n in NAMES])
            ):
                if i == 0:
                    w = csv.DictWriter(sys.stdout, fieldnames=r, lineterminator="\n")
                    w.writeheader()
                w.writerow(r)
                sys.stdout.flush()
