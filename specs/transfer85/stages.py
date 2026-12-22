"""Interleaved parse time. Rotate which build sees each cached input first."""

import sys
from pathlib import Path
import csv
import subprocess

labels = ["old", "matrix", "new"]
files = Path("tmp/85/files").read_text().splitlines()
assert len(files) == 87
if __name__ == "__main__":
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        "instance,bytes,n,m,nnz,fingerprint,parse_us,format_us,trial,build".split(",")
    )
    for i, f in enumerate(files):
        first = None
        for t in range(3 if i < 23 else 1):
            for j in range(3):
                lab = labels[(i + j + t) % 3]
                row = (
                    subprocess.check_output([f"tmp/85/{lab}", f], text=True)
                    .strip()
                    .split(",")
                )
                if first is None:
                    first = row[:6]
                assert first == row[:6], (f, lab, row, first)
                w.writerow([*row, t, lab])
