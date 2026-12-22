"""Run the three time-sensitive bound losses with alternating build order."""

from concurrent.futures import ProcessPoolExecutor
import csv
import sys

from trials import run

NAMES = ("beasleyC3", "trento1", "mzzv11")
ORDER = ("base", "edge", "edge", "base")

if __name__ == "__main__":
    with ProcessPoolExecutor(3) as pool:
        for i, build in enumerate(ORDER):
            binary = sys.argv[1 if build == "base" else 2]
            data = list(
                pool.map(run, [(f"check{i}", binary, n, 10, None) for n in NAMES])
            )
            for j, r in enumerate(data):
                if i == 0 and j == 0:
                    w = csv.DictWriter(
                        sys.stdout,
                        fieldnames=[*r, "build", "trial"],
                        lineterminator="\n",
                    )
                    w.writeheader()
                w.writerow(dict(r, build=build, trial=i))
            sys.stdout.flush()
