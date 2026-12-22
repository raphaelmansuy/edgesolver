"""Run both Edge versions consecutively, swapping order at each seed.
External rows are reused verbatim from the first panel."""

import csv
import sys
import runpy
from pathlib import Path
import bench90 as b

ROOT = Path(__file__).resolve().parent
b.HERE = ROOT / "paired"


def jobs():
    for seed in range(3):
        for i, n in enumerate([*b.DEV, *b.FRESH]):
            for t in b.PAIRED[:: 1 if (i + seed) % 2 == 0 else -1]:
                yield n, seed, 2, t


def join():
    rows = list(csv.DictReader((b.HERE / "paired.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["tag"]) for r in rows
    ] == list(jobs())
    new = {(r["instance"], r["seed"], r["tag"]): r for r in rows}
    writer = csv.DictWriter(sys.stdout, fieldnames=list(rows[0]), lineterminator="\n")
    writer.writeheader()
    for old in csv.DictReader((ROOT / "trial" / "runs.csv").open()):
        if old["tag"] in b.PAIRED:
            row = new.pop((old["instance"], old["seed"], old["tag"]))
            assert row["sha256"] == old["sha256"]
        else:
            row = old
        writer.writerow(row)
    assert not new


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if "--run" in sys.argv:
        b.run(jobs, candidate="paired")
    elif "--join" in sys.argv:
        join()
    elif len(sys.argv) > 1 and sys.argv[1] in ("regressions", "additional", "certify"):
        if sys.argv[1] != "regressions":
            b.HERE = ROOT
            sys.argv.append("--paired")
        runpy.run_path(str(ROOT / (sys.argv[1] + ".py")), run_name="__main__")
    else:
        b.verify("--pack" in sys.argv)
