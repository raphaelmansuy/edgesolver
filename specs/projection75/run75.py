"""Run the full panel, deletion control and joint permutations."""

from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import csv
import sys
import random

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "paths73"))
from compare_paths import solve, prepare, path  # noqa: E402
from order import prepare as permute, variant  # noqa: E402

REFS = {
    r["instance"]: r["reference"]
    for r in csv.DictReader((HERE.parent / "assessment71/panel.csv").open())
}
MODES = ["joint75a", "joint75b", "joint75c"]
FOCUS = ["lectsched-5-obj", "trento1", "deleted", "academictimetablesmall"]


def source(n):
    return path if n == "deleted" else Path("tmp/71") / (n + ".mps")


def setup():
    prepare()
    for n in FOCUS:
        permute(n, MODES, source(n))


def run(job):
    tag, binary, n, b, mode, trial = job
    solver = tag if tag in ("highs", "scip") else "edge"
    key = mode or tag + trial
    r = solve(
        (n, 0, b, solver),
        variant(n, mode) if mode else source(n),
        prefix=f"projection75-{key}-",
        original=source(n),
        binary=binary,
    )
    if mode:
        r["layout"] = mode
    return dict(r, build=tag, tag=key)


def repeat_jobs(parent, candidate):
    rng = random.Random(75)
    for b in (2, 10):
        for i in range(10):
            builds = [("base", parent), ("edge", candidate)]
            rng.shuffle(builds)
            for tag, binary in builds:
                yield (tag, binary, "trento1", b, None, str(i))


def emit(results):
    for i, r in enumerate(results):
        if not i:
            w = csv.DictWriter(sys.stdout, fieldnames=r, lineterminator="\n")
            w.writeheader()
        w.writerow(r)
        sys.stdout.flush()


if __name__ == "__main__":
    tag, binary, *other = sys.argv[1:]
    if tag == "short":
        jobs = [
            (label, b, "comp21-2idx", 2, None, str(i))
            for i, (label, b) in enumerate(
                [
                    ("base", binary),
                    ("edge", other[0]),
                    ("edge", other[0]),
                    ("base", binary),
                ]
                * 2
            )
        ]
        emit(map(run, jobs))
    elif tag == "repeat":
        emit(map(run, repeat_jobs(binary, *other)))
    else:
        if tag == "shuffle":
            setup()
            jobs = [("edge", binary, n, 2, m, "") for n in FOCUS for m in MODES]
        else:
            prepare()
            jobs = [
                (tag, binary, n, b, None, "")
                for b in (2, 10)
                for n in [*REFS, "deleted"]
            ]
        with ProcessPoolExecutor(2) as pool:
            emit(pool.map(run, jobs))
