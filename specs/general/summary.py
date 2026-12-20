"""Paired objectives, bounds and gap measurements. No external packages."""

import csv
import math
import statistics as stats
from collections import Counter
from pathlib import Path

ROOT = Path(__file__).parent
STRUCTURED = {"tr12-30", "markshare_4_0", "p200x1188c"}


def read(name):
    with (ROOT / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def gap(r, c):
    z = float(r[c])
    return 100 * max(0, z - float(r[c + "_lb"])) / max(1, abs(z))


def pairs(rows, build, peer, suffix):
    results = Counter()
    losses = []
    for r in rows:
        x, y = r[build + suffix], r[peer + suffix]
        if not x or not y:
            continue
        a, b = float(x), float(y)
        if not math.isfinite(a) or not math.isfinite(b):
            continue
        if math.isclose(a, b, rel_tol=1e-6, abs_tol=1e-6):
            results["T"] += 1
        elif (a < b) != bool(suffix):
            results["W"] += 1
        else:
            losses.append(r["instance"])
            results["L"] += 1
    return "/".join(str(results[k]) for k in "WTL"), losses


def reference():
    return {
        r["instance"]: float(r["miplib_benchmark_objective"])
        for r in read("../assessment/reference")
    }


def validate(raw, build):
    refs = reference()
    for r in raw:
        solvers = [k.removesuffix("_status") for k in r if k.endswith("_status")]
        assert {"base", "highs", "scip", build}.issubset(solvers)
        values = [float(r[c]) for c in solvers if r[c]]
        if r["instance"] in refs:
            values.append(refs[r["instance"]])
        for c in solvers:
            if r[c]:
                assert math.isfinite(float(r[c])) and float(r[c + "_error"]) <= 1e-6
            if r[c + "_lb"] and values:
                ref = min(values)
                assert float(r[c + "_lb"]) <= ref + 1e-6 * max(1, abs(ref)), (
                    r["instance"],
                    c,
                )


def report(name, build):
    raw = read(name)
    assert len({r["instance"] for r in raw}) == len(raw) == 31
    validate(raw, build)
    rows = [r for r in raw if r["instance"] not in STRUCTURED]
    peers = ["base", build, "highs", "scip"]
    common = [
        r
        for r in rows
        if all(
            r[c] and r[c + "_lb"] and math.isfinite(float(r[c + "_lb"])) for c in peers
        )
    ]
    print(name, build, "common", len(common))
    for c in peers:
        accepted = [r for r in rows if r[c]]
        print(
            c,
            len(accepted),
            "gap",
            round(stats.median(gap(r, c) for r in common), 3),
            "median ms",
            round(stats.median(float(r[c + "_s"]) for r in rows) * 1000, 1),
        )
        if c != build:
            z, losses = pairs(rows, build, c, "")
            lb, _ = pairs(rows, build, c, "_lb")
            print(
                "  objective",
                z,
                "lower bound",
                lb,
                "losses",
                losses if c == "base" else len(losses),
            )


def fixed_panel():
    """Hold the model set constant across both seeds, including the peer runs."""
    peers = ("base", "dense", "highs", "scip")
    runs = [{r["instance"]: r for r in read(f"full{i}")} for i in [0, 1]]
    ref = reference()
    assert runs[0].keys() == runs[1].keys()
    for name in runs[0]:
        assert runs[0][name]["sha256"] == runs[1][name]["sha256"]
        assert [run[name]["seed"] for run in runs] == ["0", "1"]
    names = sorted(
        name
        for name in runs[0]
        if name in ref
        and name not in STRUCTURED
        and all(
            run[name][peer + suffix] and math.isfinite(float(run[name][peer + suffix]))
            for peer in peers
            for run in runs
            for suffix in ["", "_lb"]
        )
    )
    print("Fixed panel with references", len(names), "models × 2 seeds")
    for peer in peers:
        primal, dual, gaps = [], [], []
        for run in runs:
            for name in names:
                row = run[name]
                z = ref[name]
                scale = 100 / max(1, abs(z))
                primal.append((float(row[peer]) - z) * scale)
                dual.append((z - float(row[peer + "_lb"])) * scale)
                gaps.append(gap(row, peer))
        print(
            peer,
            "median primal, dual and gap (%)",
            *(round(stats.median(x), 3) for x in (primal, dual, gaps)),
        )


if __name__ == "__main__":
    for name, build in [
        ("screen", "checked"),
        ("screen", "probe"),
        ("repair", "exchange"),
        ("paired0", "final"),
        ("paired1", "final"),
        ("run0", "candidate"),
        ("run1", "candidate"),
        ("full0", "dense"),
        ("full1", "dense"),
    ]:
        report(name, build)
    fixed_panel()
    losses = pairs(read("full1"), "dense", "base", "")[1]
    for name, expected in [
        ("recheck", losses),
        ("isolate0", ["gen-ip054", "gen-ip002"]),
        ("isolate1", ["gen-ip054", "gen-ip002"]),
        ("certificate", ["gen-ip054", "gen-ip002"]),
    ]:
        rows = read(name)
        assert sorted(r["instance"] for r in rows) == sorted(expected)
        trial = "certificate" if name == "certificate" else "dense"
        validate(rows, trial)
        print(
            name,
            "objective W/T/L and remaining losses",
            pairs(rows, trial, "base", ""),
        )
    for name, build in [
        ("oracle", "candidate"),
        ("verified-oracle", "verified"),
        ("dense-oracle", "dense"),
    ]:
        raw = read(name)
        cases = {r["case"]: (r["sha256"], r["oracle"]) for r in raw}
        assert len(cases) == 120
        assert {r["solver"] for r in raw} == {"base", "sweep", build, "highs", "scip"}
        for solver in sorted({r["solver"] for r in raw}):
            rows = [r for r in raw if r["solver"] == solver]
            assert (
                len(rows) == 120
                and {r["case"]: (r["sha256"], r["oracle"]) for r in rows} == cases
            )
            if solver == build:
                for r in rows:
                    z = float(r["oracle"])
                    assert r["status"] == "Optimal" and r["consistent"] == "True"
                    assert (
                        float(r["violation"]) <= 1e-6
                        and abs(float(r["objective"]) - z) < 1e-6
                    )
                    assert abs(float(r["bound"]) - z) <= 1e-6
            if name == "dense-oracle":
                print(
                    solver,
                    name,
                    len(rows),
                    Counter((r["status"], r["consistent"]) for r in rows),
                )
    for suite, rows in [
        ("sparse", read("sparse")),
        ("restored", read("metal-verified")),
        ("metal", [r for i in range(3) for r in read(f"metal{i}")]),
    ]:
        assert len(rows) == {"sparse": 144, "metal": 78, "restored": 26}[suite]
        for r in rows:
            n = int(r["n"])
            assert float(r["violation"]) <= 1e-6 and r.get("accepted", "True") == "True"
            assert all(
                abs(n + float(r[k])) <= 1e-6 * n for k in ("objective", "lower_bound")
            )
        for n in ["512", "4096"]:
            for solver in sorted({r["solver"] for r in rows}):
                samples = [
                    float(r["seconds"]) * 1000
                    for r in rows
                    if r["solver"] == solver and r["n"] == n and int(r["repeat"]) > 0
                ]
                if samples:
                    print(
                        suite, n, solver, len(samples), round(stats.median(samples), 3)
                    )
