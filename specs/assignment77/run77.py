"""Original panel plus seed and order controls for the two targets."""

from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "projection75"))
from run75 import REFS, emit, permute, source, variant, solve  # noqa: E402

NAMES = ["beasleyC3", "uct-subprob"]
MODES = [f"joint77-{i}" for i in range(10)]
LABELS = ["edge", "base", "highs", "scip"]


def setup():
    for name in NAMES:
        permute(name, MODES, source(name))


def jobs(label):
    for budget in (2, 10):
        for seed in range(3):
            for name in REFS if seed == 0 else NAMES:
                yield (name, seed, budget, "")
    if label == "edge":
        for name in NAMES:
            for mode in MODES:
                yield (name, 0, 2, mode)


def task(job):
    label, binary, name, seed, budget, mode = job
    solver = label if label in ("highs", "scip") else "edge"
    tag = label + mode
    r = solve(
        (name, seed, budget, solver),
        variant(name, mode) if mode else source(name),
        prefix=f"assignment77-{tag}-",
        original=source(name),
        binary=binary,
    )
    return dict(r, build=label, tag=tag, layout=mode)


if __name__ == "__main__":
    label, binary = sys.argv[1:]
    if label == "edge":
        setup()
    with ProcessPoolExecutor(2) as pool:
        emit(pool.map(task, [(label, binary, *j) for j in jobs(label)]))
