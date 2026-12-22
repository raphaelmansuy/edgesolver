"""A separate fixed-route scheduling transfer test. One second and eight requested workers."""

import csv
import gzip
import json
import random
import sys
from pathlib import Path
from statistics import median, mean
from tempfile import TemporaryDirectory
from time import perf_counter

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "roadmap"))
from campaign import run, VENDOR, check, digest  # noqa:E402
import frontier  # noqa: E402
import market  # noqa:E402


def cases():
    for i, (j, m) in enumerate([(12, 12), (20, 15), (25, 25), (60, 12)]):
        for k, kind in enumerate(["independent", "cluster", "bottleneck", "flow"]):
            rng = random.Random(86000 + i * 4 + k)
            base = list(range(1, m + 1))
            rng.shuffle(base)
            times = []
            routes = []
            for _ in range(j):
                order = base.copy()
                if kind == "cluster":
                    a, b = rng.sample(range(m), 2)
                    order[a], order[b] = order[b], order[a]
                elif kind != "flow":
                    rng.shuffle(order)
                durations = [
                    rng.randint(1, 99) * (5 if kind == "bottleneck" and v == 1 else 1)
                    for v in order
                ]
                times.append(" ".join(map(str, durations)))
                routes.append(" ".join(map(str, order)))
            raw = (
                "\n".join(
                    [
                        "nb_jobs nb_machines",
                        f"{j} {m} 0 0 0 0",
                        "Times",
                        *times,
                        "Machines",
                        *routes,
                    ]
                )
                + "\n"
            )
            yield f"{kind}-{j}x{m}", raw


def bench():
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow("instance sha256 solver status primal replay bound seconds".split())
    points = {}
    for i, (name, raw) in enumerate(cases()):
        with TemporaryDirectory() as td:
            path = Path(td) / "input"
            out = Path(td) / "out"
            path.write_text(raw)
            for lab in ["edge", "cp"] if (i + i // 4) % 2 else ["cp", "edge"]:
                start = perf_counter()
                if lab == "cp":
                    order = []
                    _, _, status, cost, lb, *_ = market.schedule(path, 0, 1, 8, order)
                    elapsed = perf_counter() - start
                else:
                    sol, elapsed = run(
                        [
                            "target/release/edgesolver",
                            VENDOR / "jobshop.hxm",
                            f"inFileName={path}",
                            f"outFileName={out}",
                            "hxTimeLimit=1",
                            "hxSeed=0",
                            "hxNbThreads=8",
                        ],
                        1,
                    )
                    check("jobshop", raw, out.read_text(), sol)
                    status, cost, lb = (
                        sol["status"],
                        int(sol["objectives"][0]),
                        sol.get("lower_bound"),
                    )
                    order = list(map(frontier.ints, out.read_text().splitlines()))
                replay = frontier.RECONSTRUCT(raw, order) if cost is not None else None
                if cost is not None:
                    assert replay <= cost
                w.writerow([name, digest(path), lab, status, cost, replay, lb, elapsed])
                sys.stdout.flush()
                points[name + lab] = order
    (HERE / "orders.json.gz").write_bytes(
        gzip.compress(json.dumps(points, sort_keys=True).encode(), mtime=0)
    )


def verify():
    import hashlib

    points = json.loads(gzip.decompress((HERE / "orders.json.gz").read_bytes()))
    rows = list(csv.DictReader((HERE / "shop.csv").open()))
    assert len(rows) == 32
    gaps = []
    for n, raw in cases():
        g = {r["solver"]: r for r in rows if r["instance"] == n}
        assert set(g) == {"edge", "cp"}
        for lab, r in g.items():
            assert hashlib.sha256(raw.encode()).hexdigest() == r["sha256"]
            assert (
                int(r["replay"])
                == frontier.RECONSTRUCT(raw, points[n + lab])
                <= int(r["primal"])
            )
        e, c = [int(g[label]["replay"]) for label in ("edge", "cp")]
        assert all(not r["bound"] or float(r["bound"]) <= min(e, c) for r in g.values())
        print(n, e, c)
        gaps.append(100 * (c - e) / c)
    print(
        "Edge wins/ties/losses",
        sum(x > 0 for x in gaps),
        gaps.count(0),
        sum(x < 0 for x in gaps),
        "mean/median reduction %",
        round(mean(gaps), 2),
        round(median(gaps), 2),
    )
    for lab in ("edge", "cp"):
        group = [r for r in rows if r["solver"] == lab]
        print(
            lab,
            "optimal",
            sum(r["status"].lower() == "optimal" for r in group),
            "over 1.1s",
            sum(float(r["seconds"]) > 1.1 for r in group),
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    bench() if "--run" in sys.argv else verify()
