"""Recheck the three target metrics after the iterator-only lint change."""

import csv
from pathlib import Path
from bench89 import WATCH, HERE, bench, source


def smoke():
    binary = Path("target/release/edgesolver")
    print("release", bench.digest(binary))
    rows = list(csv.DictReader((HERE / "runs.csv").open()))
    for n, v in WATCH.items():
        metric = "dual" if n == "maxgasflow" else "primal"
        expected = [r for r in rows if r["instance"] == n and r["tag"] == "edge"]
        actual = []
        for r in expected:
            now = bench.solve(
                (n, int(r["seed"]), 2, "edge"),
                source(n),
                prefix="smoke89-edge-",
                binary=binary,
            )
            now["tag"] = "edge"
            actual.append(now)
            print(
                n,
                now["seed"],
                metric,
                now[metric],
                "repeat",
                float(now[metric]) == float(r[metric]),
                flush=True,
            )
        assert len(bench.check(source(n), actual, v, {}, True, "smoke89")) == 3


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    smoke()
