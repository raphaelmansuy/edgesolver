"""Measure the first tested time allowance that produces a validated incumbent."""

import csv
import sys
from trials import run, TARGETS

LIMITS = (0.05, 0.1, 0.25, 0.5, 1)
MISSING = TARGETS + ["lectsched-5-obj", "academictimetablesmall"]

if __name__ == "__main__":
    for i, (sec, name) in enumerate((s, n) for s in LIMITS for n in MISSING):
        rec = run(("limits", sys.argv[1], name, sec, None))
        if i == 0:
            w = csv.DictWriter(sys.stdout, fieldnames=rec, lineterminator="\n")
            w.writeheader()
        w.writerow(rec)
        sys.stdout.flush()
