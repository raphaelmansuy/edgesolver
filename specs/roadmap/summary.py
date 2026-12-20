"""Recompute paired comparisons from CSVs using the Python standard library."""

import csv
import math
import random
import re
from collections import Counter
from pathlib import Path
from statistics import mean, median, quantiles

ROOT = Path(__file__).resolve().parent


def read(name):
    with (ROOT / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def cluster(rows, metric):
    # Resample whole job-shop families or whole instances, keeping paired outcomes.
    rng = random.Random(20261220)
    groups = {}
    for r, x in rows:
        family = re.sub("[0-9]+$", "", r["instance"]) if "cp" in r else r["instance"]
        groups.setdefault(family, []).append(x)
    groups = list(groups.values())
    means = [
        metric([v for group in rng.choices(groups, k=len(groups)) for v in group])
        for _ in range(2000)
    ]
    q = quantiles(means, n=40)
    return tuple(round(x, 3) for x in (q[0], q[-1]))


def pairs(rows, peer, fleet=False, dual=False):
    counts = Counter()
    changes = []

    def get(r, key):
        v = r[key + ("_lb" if dual else "")]
        if not v or not math.isfinite(float(v)):
            return None
        return (int(r[key + "_fleet"]) if fleet else 0, float(v) * (-1 if dual else 1))

    for r in rows:
        a, b = get(r, "after"), get(r, peer)
        if a is None or b is None:
            counts[
                (
                    "both missing"
                    if a == b
                    else "after missing" if a is None else "peer missing"
                )
            ] += 1
            continue
        tie = a[0] == b[0] and math.isclose(a[1], b[1], rel_tol=1e-6, abs_tol=1e-6)
        counts["T" if tie else "W" if a < b else "L"] += 1
        if a[0] == b[0]:
            changes.append((r, 100 * (a[1] - b[1]) / max(1, abs(b[1]))))
    print("  ", peer, "dual" if dual else "primal", dict(counts))
    if "after_fleet" in rows[0] or "cp" in rows[0]:
        vals = [v for _, v in changes]
        print(
            "   same fleet or shop mean, median, bootstrap mean interval",
            round(mean(vals), 3),
            round(median(vals), 3),
            cluster(changes, mean),
        )


def compare(suite, peers, size):
    rows = read(suite)
    assert len(rows) == len({r["instance"] for r in rows}) == size
    print(suite)
    for p in ["after", *peers]:
        accepted = [r for r in rows if r[p]]
        optimal = [r for r in accepted if r.get(p + "_status", "").lower() == "optimal"]
        print(
            " ",
            p,
            "accepted",
            len(accepted),
            "optimal",
            len(optimal),
            "median ms",
            round(1000 * median(float(r[p + "_s"]) for r in rows), 3),
            "max s",
            round(max(float(r[p + "_s"]) for r in rows), 3),
        )
        if "scip" in rows[0]:
            gaps = [
                100
                * max(0, float(r[p]) - float(r[p + "_lb"]))
                / max(1, abs(float(r[p])))
                for r in accepted
                if r[p + "_lb"]
            ]
            print("    median gap", round(median(gaps), 3), "n", len(gaps))
    for peer in peers:
        pairs(rows, peer, suite == "fleet")
        if "scip" in rows[0]:
            pairs(rows, peer, dual=True)


if __name__ == "__main__":
    for suite in ("mip", "integrated", "replicate"):
        compare(suite, ["before", "highs", "scip"], 31)
        rows = read(suite)
        peers = ["before", "after", "highs", "scip"]
        common = [r for r in rows if all(r[k] and r[k + "_lb"] for k in peers)]
        print(
            "  common median gaps",
            len(common),
            {
                k: round(
                    median(
                        100
                        * max(0.0, float(r[k]) - float(r[k + "_lb"]))
                        / max(1.0, abs(float(r[k])))
                        for r in common
                    ),
                    3,
                )
                for k in peers
            },
        )
    for r in read("gpu"):
        assert r["accepted"] == "True"
    for r in read("exact"):
        assert r["after_lb"] == r["after_ub"] == r["optimum"]
    for r in read("domains"):
        assert float(r["violation"]) <= 1e-6
        if r["optimum"]:
            assert abs(float(r["objective"]) - float(r["optimum"])) < 1e-5
        else:
            assert r["status"].lower() == "infeasible"
    for n in (5, 32, 128):
        for reverse in ("true", "false"):
            rows = [
                r
                for r in read("differences")
                if int(r["n"]) == n and r["reverse"] == reverse and int(r["repeat"])
            ]
            print(
                "difference chain us",
                n,
                reverse,
                {
                    solver: round(
                        1e6
                        * median(
                            float(r["seconds"]) for r in rows if r["solver"] == solver
                        ),
                        3,
                    )
                    for solver in ("before", "after")
                },
            )
    compare("lp", ["before", "highs"], 31)
    compare("shop", ["before", "cp"], 242)
    for suite in ["route", "fleet"]:
        compare(suite, ["before", "pyvrp"], 100)
    rows = read("exact")
    print(
        "exact us",
        [
            (p, round(1e6 * median(float(r[p + "_s"]) for r in rows), 2))
            for p in ("before", "after", "cp")
        ],
    )
    for suite, key in [("gpu", "n"), ("sparse", "n"), ("domains", "domain")]:
        rows = read(suite)
        for case, solver in sorted({(r[key], r["solver"]) for r in rows}):
            times = [
                float(r["seconds"])
                for r in rows
                if r[key] == case
                and r["solver"] == solver
                and (r.get("repeat") != "0" or solver == "highs")
            ]
            print(suite, case, solver, len(times), round(1e3 * median(times), 3), "ms")
