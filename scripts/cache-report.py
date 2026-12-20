"""Audit the archived timing, allocation, and independent solution-check results."""

import csv
from pathlib import Path
from statistics import mean, median

here = Path(__file__).resolve().parents[1] / "specs/cache"


def rows(name):
    with (here / name).open() as f:
        return list(csv.DictReader(f))


if not __debug__:
    raise RuntimeError("Enable assertions to audit results")
ref = {r["instance"]: float(r["reference"]) for r in rows("../market/references.csv")}
run = rows("replay.csv")
assert len(run) == 69 and {(r["instance"], int(r["seed"])) for r in run} == {
    (i, s) for i in ref for s in [1, 2, 3]
}
for family in ["jobshop", "cvrp", "knapsack"]:
    group = [r for r in run if r["family"] == family]
    gaps = []
    for r in group:
        assert r["status"] in ("Feasible", "Optimal") and int(r["limit_s"]) == 1
        gap = (
            100
            * (float(r["objective"]) / ref[r["instance"]] - 1)
            * (-1 if family == "knapsack" else 1)
        )
        assert gap >= 0 and (r["status"] != "Optimal" or gap == 0)
        gaps.append(gap)
    print(
        family,
        "mean gap (%)",
        round(mean(gaps), 5),
        "hits",
        gaps.count(0),
        "of",
        len(gaps),
        "proven",
        sum(r["status"] == "Optimal" for r in group),
    )
profiles = rows("profile.csv") + rows("extra-profile.csv")
assert len(profiles) == 17 * 7
for name in dict.fromkeys(r["case"] for r in profiles):
    for version, workers in [("previous", "1"), ("current", "1")] + (
        [("current", "4")] if name.endswith(".vrp") else []
    ):
        case = [
            r
            for r in profiles
            if (r["case"], r["version"], r["threads"]) == (name, version, workers)
        ]
        assert len({r["objective"] for r in case}) == 1
        timing = [r for r in case if r["mode"] == "timing"]
        assert sorted(int(r["trial"]) for r in timing) == list(range(6))
        (alloc,) = [r for r in case if r["mode"] == "allocation"]
        assert int(alloc["requests"]) > 0
        warm = [r for r in timing if int(r["trial"])]
        solve = median(int(r["solve_ns"]) for r in warm) / 1e6
        both = median(int(r["solve_ns"]) + int(r["setup_ns"]) for r in warm) / 1e6
        if version == "previous":
            old = solve, both
        print(
            name,
            version,
            workers,
            alloc["objective"],
            alloc["status"],
            solve,
            both,
            round(old[0] / solve, 2),
            round(old[1] / both, 2),
            alloc["requests"],
            alloc["requested_bytes"],
        )
with (here / "metal.log").open() as f:
    print(f.readline().strip())
    trials = list(csv.DictReader(f))[1:]
assert len(trials) == 7 and all(int(r["cost"]) == 5138 for r in trials)
for k in ["cpu", "gpu"]:
    prep = [float(r[k + "_setup_ms"]) for r in trials]
    search = [
        float(r[("cpu" if k == "cpu" else "gpu_graph") + "_search_ms"]) for r in trials
    ]
    print(k, median(prep), median(a + b for a, b in zip(prep, search)))

targets = rows("targets.csv")
assert len(targets) == 48
for instance, objective in [
    ("la01.txt", 666),
    ("la06.txt", 926),
    ("la11.txt", 1222),
    ("ft06.txt", 55),
]:
    for version in ["previous", "current"]:
        group = [
            r for r in targets if r["case"] == instance and r["version"] == version
        ]
        assert sorted(int(r["trial"]) for r in group) == list(range(6))
        assert all(
            int(r["objective"]) == objective and r["mode"] == "target" for r in group
        )
        warm = [r for r in group if int(r["trial"])]
        ms = median(int(r["solve_ns"]) for r in warm) / 1e6
        total = median(int(r["solve_ns"]) + int(r["setup_ns"]) for r in warm) / 1e6
        if version == "previous":
            baseline = ms, total
        print(
            instance,
            version,
            ms,
            total,
            round(baseline[0] / ms, 2),
            round(baseline[1] / total, 2),
        )
