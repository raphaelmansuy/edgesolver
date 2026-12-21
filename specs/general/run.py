"""Paired development builds and independent peers, alternating solve order."""

import argparse
import csv
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "roadmap"))
from campaign import linear, linear_models


def main():
    p = argparse.ArgumentParser()
    p.add_argument("builds", nargs="+", help="labels of binaries in tmp/general")
    p.add_argument("--seed", type=int, default=0)
    p.add_argument("--seconds", type=int, default=2)
    p.add_argument("--jobs", type=int, default=2)
    p.add_argument("--only", nargs="*")
    p.add_argument(
        "--directory", type=Path, help="Use an alternate directory of MPS inputs"
    )
    args = p.parse_args()
    models = (
        linear_models()
        if args.directory is None
        else {f.stem: f for f in sorted(args.directory.glob("*.mps"))}
    )
    items = []
    for i, (name, path) in enumerate(models.items()):
        if args.only and name not in args.only:
            continue
        binaries = [
            (label, str(Path("tmp/general") / label)) for label in args.builds
        ] + [("highs", None)]
        k = (i + args.seed) % len(binaries)
        binaries = binaries[k:] + binaries[:k]
        items.append((name, path, args.seconds, args.seed, binaries, False))
    assert items
    with ProcessPoolExecutor(max_workers=args.jobs) as pool:
        for i, row in enumerate(pool.map(linear, items)):
            if i == 0:
                w = csv.DictWriter(
                    sys.stdout, fieldnames=list(row), lineterminator="\n"
                )
                w.writeheader()
            w.writerow(row)
            sys.stdout.flush()


if __name__ == "__main__":
    main()
