"""Run serially from the repository root, or pass --replay to check saved orders."""

import csv
import json
from pathlib import Path
import random
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, str(Path("scripts").resolve()))
import frontier  # noqa: E402
from vendor import check  # noqa: E402

HERE = Path(__file__).resolve().parent


def cases():
    for i, (jobs, machines) in enumerate([(10, 10), (15, 10), (20, 15), (30, 15)]):
        rng = random.Random(6900 + i)
        base = list(range(1, machines + 1))
        times = [[rng.randint(1, 99) for _ in base] for _ in range(jobs)]
        routes = [rng.sample(base, machines) for _ in times]
        similar = []
        for _ in times:
            r = base.copy()
            a, b = rng.sample(range(machines), 2)
            r[a], r[b] = r[b], r[a]
            similar.append(r)
        for kind, order in [
            ("random", routes),
            ("similar", similar),
            ("bottleneck", routes),
        ]:
            durations = [
                [
                    row[m - 1] * (6 if kind == "bottleneck" and m == 1 else 1)
                    for m in route
                ]
                for row, route in zip(times, order)
            ]

            def lines(matrix):
                return [" ".join(map(str, row)) for row in matrix]

            raw = (
                "\n".join(
                    [
                        "nb_jobs nb_machines",
                        f"{jobs} {machines} 0 0 0 0",
                        "Times",
                        *lines(durations),
                        "Machines",
                        *lines(order),
                    ]
                )
                + "\n"
            )
            yield f"{kind}-{jobs}x{machines}", raw


def solve(label, raw):
    import market

    with tempfile.TemporaryDirectory() as folder:
        data = Path(folder) / "shop.in"
        data.write_text(raw)
        out = Path(folder) / "answer"
        start = time.perf_counter()
        if label == "edge":
            p = subprocess.run(
                [
                    "target/release/edgesolver",
                    "tmp/vendor/jobshop.hxm",
                    f"inFileName={data}",
                    f"outFileName={out}",
                    "hxTimeLimit=1",
                    "hxSeed=0",
                    "hxNbThreads=1",
                ],
                capture_output=True,
                check=True,
                timeout=30,
            )
            elapsed = time.perf_counter() - start
            d = json.loads(p.stdout)
            check("jobshop", raw, out.read_text(), d)
            status, z, lb = d["status"], int(d["objectives"][0]), d.get("lower_bound")
            orders = list(map(frontier.ints, out.read_text().splitlines()))
        else:
            orders = []
            setup, search, status, z, lb, *_ = market.schedule(data, 0, 1, 1, orders)
            elapsed = setup + search
        return [status, z, lb, round(elapsed, 6), orders]


def review(records):
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        ["instance", "solver", "status", "primal", "bound", "seconds", "replayed"]
    )
    for name, raw in cases():
        results = records[name]
        for label in ["edge", "cp"]:
            status, z, lb, elapsed, orders = results[label]
            cost = frontier.RECONSTRUCT(raw, orders)
            assert cost <= z and all(
                r[2] is None or r[2] <= cost for r in results.values()
            )
            w.writerow([name, label, status, z, lb, elapsed, cost])


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    path = HERE / "orders.json"
    if "--replay" not in sys.argv:
        records = {}
        for i, (name, raw) in enumerate(cases()):
            records[name] = {
                label: solve(label, raw)
                for label in (["edge", "cp"] if i % 2 == 0 else ["cp", "edge"])
            }
        path.write_text(json.dumps(records) + "\n")
    review(json.loads(path.read_text()))
