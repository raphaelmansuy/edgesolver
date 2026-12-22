"""Retest every Edge case. Reuse exactly the frozen parent and peer rows."""

import csv
import io
import sys
from contextlib import redirect_stdout

import bench90 as b


def repeat():
    original = list(csv.DictReader((b.HERE / "trial" / "runs.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["tag"]) for r in original
    ] == list(b.jobs())
    new = io.StringIO()
    with redirect_stdout(new):
        b.run(
            lambda: (job for job in b.jobs() if job[-1] == "edge"),
            candidate="final" if "--middle" in sys.argv else "release",
        )
    new.seek(0)
    replacements = iter(csv.DictReader(new))
    writer = csv.DictWriter(
        sys.stdout, fieldnames=list(original[0]), lineterminator="\n"
    )
    writer.writeheader()
    for old in original:
        if old["tag"] == "edge":
            row = next(replacements)
            assert all(
                row[k] == old[k]
                for k in ("sha256", "instance", "seed", "tag", "budget")
            )
            writer.writerow(row)
        else:
            writer.writerow(old)
    assert not list(replacements)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if "--run" in sys.argv:
        repeat()
    else:
        b.HERE /= "middle" if "--middle" in sys.argv else "trial"
        if "--losses" in sys.argv:
            import runpy

            runpy.run_path(str(b.HERE.parent / "regressions.py"))
        else:
            b.verify(False)
