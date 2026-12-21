"""Recheck the constructed optimum and report accuracy before timing."""

import csv
from statistics import median
from pathlib import Path

HERE = Path(__file__).resolve().parent


def summarize(name):
    rows = list(csv.DictReader((HERE / (name + ".csv")).open()))
    assert len(rows) == 108
    print(name)
    for shape in ["uniform", "varying"]:
        for n in [512, 4096, 16384]:
            # Sum dual prices in exact multiples of 1/64. Every row is tight at x=1.
            opt = (
                -sum(16 + (i * 17 % 13 if shape == "varying" else 0) for i in range(n))
                / 16
            )
            for engine in ["ipm", "rpdhg", "metal"]:
                run = [
                    r
                    for r in rows
                    if r["shape"] == shape
                    and int(r["n"]) == n
                    and r["engine"] == engine
                ]
                assert sorted(int(r["rep"]) for r in run) == list(range(6))
                passed = 0
                for r in run:
                    assert float(r["reference"]) == opt
                    gap = max(abs(float(r[v]) - opt) for v in ["objective", "bound"])
                    ok = gap <= 1e-6 * abs(opt) and float(r["violation"]) <= 1e-6
                    assert ok == (r["accepted"] == "true")
                    passed += ok
                    if name == "crossover" and engine == "metal":
                        assert (
                            ok
                            and r["status"] == "Optimal"
                            and int(r["iterations"]) <= 4000
                        )
                ms = median(
                    float(r["seconds"]) * 1000 for r in run if int(r["rep"]) > 0
                )
                print(
                    shape,
                    n,
                    engine,
                    passed,
                    round(ms, 2),
                    max(float(r["violation"]) for r in run),
                )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    for label in ["before", "polish300", "crossover"]:
        summarize(label)
