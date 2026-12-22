"""Descriptive sensitivity to repeated seeds and wall accounting."""

import csv
from math import inf, isclose
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
fresh = {r["instance"] for r in csv.DictReader((HERE / "panel.csv").open())}
rows = list(csv.DictReader((HERE / "paired" / "paired.csv").open()))
names = list(dict.fromkeys(r["instance"] for r in rows))
pairs = {(r["instance"], r["seed"], r["tag"]): r for r in rows}
assert len(pairs) == len(rows) == 114 and len(names) == 19


def value(n, seed, tag, metric, wall):
    r = pairs[n, str(seed), tag]
    if r[metric] and (not wall or float(r["wall"]) <= 2.2):
        return float(r[metric])
    return inf if metric == "primal" else -inf


def compare(a, b, metric):
    if isclose(a, b, abs_tol=1e-6, rel_tol=1e-6):
        return 0
    return 1 if (a < b) == (metric == "primal") else -1


for tag in ("base", "edge"):
    part = [r for r in rows if r["tag"] == tag]
    print(
        tag,
        "plans",
        sum(bool(r["primal"]) for r in part),
        "bounds",
        sum(bool(r["dual"]) for r in part),
    )
    for field in ("seconds", "wall"):
        times = [float(r[field]) for r in part]
        print(
            tag,
            field,
            "median",
            median(times),
            "max",
            max(times),
            "above 2.2",
            sum(v > 2.2 for v in times),
        )
for wall in (False, True):
    for panel in ("fresh", "controls"):
        for metric in ("primal", "dual"):
            signs = []
            raw = []
            for n in names:
                if (n in fresh) != (panel == "fresh"):
                    continue
                a, b = (
                    [value(n, s, t, metric, wall) for s in range(3)]
                    for t in ("edge", "base")
                )
                raw.extend(compare(x, y, metric) for x, y in zip(a, b, strict=True))
                direction = compare(median(a), median(b), metric)
                if direction and not wall:
                    print(n, metric, direction, "base", median(b), "edge", median(a))
                signs.append(direction)
            print(
                "wall limit" if wall else "all",
                panel,
                metric,
                "pairs",
                *[raw.count(i) for i in (1, 0, -1)],
                "medians",
                *[signs.count(i) for i in (1, 0, -1)],
            )
