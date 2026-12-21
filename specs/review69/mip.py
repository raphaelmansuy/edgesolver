"""Fresh cases, using the same audit harness and tolerances."""

from concurrent.futures import ProcessPoolExecutor
import csv
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "audit67"))
from run import solve  # noqa: E402


serial = "--serial" in sys.argv


def run(job):
    return solve(
        job,
        Path("tmp/review69") / (job[0] + ".mps"),
        prefix="review69-serial-" if serial else "review69-",
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    names = [r["instance"] for r in csv.DictReader((HERE / "panel.csv").open())]
    labels = ["edge", "highs", "scip"]
    with ProcessPoolExecutor(1 if serial else 3) as pool:
        for seconds in [2] if serial else [2, 10]:
            jobs = [
                (group[i], 0, seconds, labels[(k + i) % 3])
                for j in range(0, len(names), 3)
                for group in [names[j : j + 3]]
                for k in range(3)
                for i in range(len(group))
            ]
            for i, result in enumerate(pool.map(run, jobs)):
                if seconds == 2 and i == 0:
                    w = csv.DictWriter(
                        sys.stdout, fieldnames=list(result), lineterminator="\n"
                    )
                    w.writeheader()
                w.writerow(result)
                sys.stdout.flush()
