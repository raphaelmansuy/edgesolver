"""Repeat all observed regressions and trento1 side by side, swapping order."""

import csv
import json
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import sys
from panel import run, HERE
from verify import read, check

CASES = [
    (2, "beasleyC3"),
    (2, "uct-subprob"),
    (2, "trento1"),
    (10, "trento1"),
    (10, "rococoC11-011100"),
    (10, "seymour"),
    (10, "istanbul-no-cutoff"),
    (10, "tbfp-network"),
]
BINARIES = {"base": "tmp/70/v17", "edge": "target/release/edgesolver"}


def repeat():
    with ProcessPoolExecutor(2) as pool:
        writer = None
        for rep in (0, 1):
            for budget, name in CASES:
                jobs = [
                    (name, budget, f"repeat{rep}-{label}", binary)
                    for label, binary in BINARIES.items()
                ]
                for r in pool.map(run, jobs if rep == 0 else jobs[::-1]):
                    if writer is None:
                        writer = csv.DictWriter(
                            sys.stdout, fieldnames=r, lineterminator="\n"
                        )
                        writer.writeheader()
                    writer.writerow(r)
                    sys.stdout.flush()


def verify(pack):
    archive = HERE / "repeated.json"
    points = {} if pack else json.loads(archive.read_text())
    used = set()
    refs = {r["instance"]: r["reference"] for r in read("../assessment71/panel.csv")}
    rows = read("repeat.csv")
    assert len(rows) == 4 * len(CASES)
    for b, n in CASES:
        group = [
            dict(r, tag=r["solver"], solver="edge")
            for r in rows
            if r["instance"] == n and r["budget"] == str(b)
        ]
        assert {r["tag"] for r in group} == {
            f"repeat{rep}-{label}" for rep in [0, 1] for label in BINARIES
        }
        used.update(
            check(
                Path("tmp/71") / (n + ".mps"),
                group,
                refs[n],
                points,
                pack,
                "transfer72",
            )
        )
        print(
            n,
            b,
            [
                (r["tag"], r["primal"], r["dual"])
                for r in sorted(group, key=lambda t: t["tag"])
            ],
        )
    assert used == points.keys()
    print(len(used), "assignments from", len(rows), "runs")
    if pack:
        archive.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if "--run" in sys.argv:
        repeat()
    else:
        verify("--pack" in sys.argv)
