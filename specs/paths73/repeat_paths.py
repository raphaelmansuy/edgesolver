"""An alternating serial check of the remaining ten-second bound loss."""

import csv
import sys

from compare_paths import run

NAME = "istanbul-no-cutoff"
ORDER = ["base", "final", "final", "base"]

if __name__ == "__main__":
    for i, label in enumerate(ORDER):
        r = run((NAME, 10, f"repeat{i}", sys.argv[1 if label == "base" else 2]))
        if i == 0:
            writer = csv.DictWriter(sys.stdout, fieldnames=r, lineterminator="\n")
            writer.writeheader()
        writer.writerow(r)
        sys.stdout.flush()
