"""Matched budgets and ten fresh layouts of both scheduling targets."""

from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "projection75"))
from run75 import REFS, emit, permute, source, variant, solve  # noqa: E402

NAMES = ["academictimetablesmall", "comp21-2idx"]
MODES = [f"joint76-{i}" for i in range(10)]


def setup():
    for n in NAMES:
        permute(n, MODES, source(n))


def task(job):
    label, binary, n, b, mode, *trial = job
    seed = trial[0] if trial else 0
    solver = label if label in ("highs", "scip") else "edge"
    key = label + mode
    r = solve(
        (n, seed, b, solver),
        variant(n, mode) if mode else source(n),
        prefix=f"calendars76-{key}-",
        original=source(n),
        binary=binary,
    )
    if mode:
        r["layout"] = mode
    return dict(r, build=label, tag=key)


if __name__ == "__main__":
    label, binary, *extra = sys.argv[1:]
    if label == "seeds":
        jobs = [
            (s, binary if s == "base" else extra[0], n, b, "", k)
            for k in (1, 2)
            for n in NAMES
            for b in (2, 10)
            for s in ("base", "edge", "highs", "scip")
        ]
    elif label == "direct":
        jobs = [(label, binary, NAMES[1], b, "") for b in (2, 10)]
    elif extra:
        if "setup" in extra:
            setup()
        jobs = [(label, binary, n, 2, m) for n in NAMES for m in MODES]
    else:
        jobs = [(label, binary, n, b, "") for b in (2, 10) for n in REFS]
    with ProcessPoolExecutor(2) as pool:
        emit(pool.map(task, jobs))
