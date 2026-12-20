"""Recalculate per-instance and family metrics. No solver dependencies."""

from collections import defaultdict
from csv import DictReader, writer
from pathlib import Path
from statistics import median, mean
import argparse
from math import isfinite

RUNS = {
    "local": {
        "jobshop": ["ZZ", "CP-SAT"],
        "cvrp": ["ZZ", "PyVRP"],
        "knapsack": ["ZZ", "HiGHS", "OR-KP"],
    },
    "hgs": {"cvrp": ["HGS"]},
    "probe": {"cvrp": ["ZZ-distance"]},
    "controls": {"knapsack": ["HiGHS-raw", "OR-KP-raw"]},
    "record": {"knapsack": ["RECORD"]},
    "long": {"jobshop": ["ZZ", "CP-SAT"], "cvrp": ["ZZ", "PyVRP"]},
}
LONG = {"ft10.txt", "la40.txt", "X-n101-k25.vrp", "X-n115-k10.vrp"}


def read(path):
    with path.open() as f:
        return list(DictReader(f))


def main():
    if not __debug__:
        raise RuntimeError("Audit requires Python assertions")
    p = argparse.ArgumentParser()
    p.add_argument(
        "directory",
        type=Path,
        default=Path(__file__).resolve().parents[1] / "specs/market",
        nargs="?",
    )
    args = p.parse_args()
    path = args.directory
    refs = read(path / "references.csv")
    ref = {r["instance"]: int(r["reference"]) for r in refs}
    assert len(ref) == len(refs) == 23
    cases = defaultdict(list)
    families = defaultdict(list)
    for name, engines in RUNS.items():
        expected = {
            (r["family"], r["instance"], engine, trial)
            for r in refs
            if name != "long" or r["instance"] in LONG
            for engine in engines.get(r["family"], [])
            for trial in ([1] if name == "long" else [1, 2, 3])
        }
        for row in read(path / (name + ".csv")):
            group, ins, solver = row["family"], row["instance"], row["engine"]
            expected.remove((group, ins, solver, int(row["seed"])))
            score = float(row["objective"]) if row["objective"] else None
            assert row["limit_s"] == {"record": "", "long": "10"}.get(name, "1")
            assert row["status"] in {"Optimal", "Feasible", "Unknown"}
            assert (score is None) == (row["status"] == "Unknown")
            if row["bound"]:
                sign = -1 if group == "knapsack" else 1
                assert sign * (float(row["bound"]) - ref[ins]) <= 1e-5
            if row["status"] == "Optimal":
                assert score == ref[ins] and abs(float(row["bound"]) - score) < 1e-5
            if score is not None:
                gap = (
                    100
                    * (score - ref[ins])
                    / ref[ins]
                    * (-1 if group == "knapsack" else 1)
                )
                assert isfinite(gap) and gap >= 0
                row["gap"] = abs(gap)
            row["total"] = float(row["setup_ms"] or 0) + float(row["solve_ms"])
            assert isfinite(row["total"]) and 0 < float(row["solve_ms"]) <= row["total"]
            row["score"] = score
            if name == "long":
                continue
            cases[group, solver, ins].append(row)
            families[group, solver].append(row)
        assert not expected, expected
    with (path / "summary.csv").open("w", newline="") as f:
        out = writer(f, lineterminator="\n")
        out.writerow(
            "family,engine,instance,reference,valid,hits,proofs,median_objective,mean_gap_pct,median_solve_ms,median_setup_plus_solve_ms".split(
                ","
            )
        )
        for (group, solver, ins), rows in sorted(cases.items()):
            assert sorted(int(r["seed"]) for r in rows) == [1, 2, 3]
            valid = [r for r in rows if r["score"] is not None]
            out.writerow(
                [
                    group,
                    solver,
                    ins,
                    ref[ins],
                    len(valid),
                    sum(r["score"] == ref[ins] for r in rows),
                    sum(r["status"] == "Optimal" for r in rows),
                    median(r["score"] for r in valid) if valid else "",
                    round(mean(r["gap"] for r in valid), 8) if valid else "",
                    round(median(float(r["solve_ms"]) for r in rows), 5),
                    round(median(r["total"] for r in rows), 5),
                ]
            )
    for (group, solver), rows in sorted(families.items()):
        valid = [r for r in rows if r["score"] is not None]
        gaps = [r["gap"] for r in valid]
        print(
            group,
            solver,
            len(valid),
            "/",
            len(rows),
            "hits",
            sum(r["gap"] == 0 for r in valid),
            "proofs",
            sum(r["status"] == "Optimal" for r in rows),
            "mean gap among returned solutions",
            round(mean(gaps), 8) if gaps else "n/a",
            "max gap",
            round(max(gaps), 5) if gaps else "n/a",
            "median elapsed ms",
            round(median(r["total"] for r in rows), 4),
        )
        if solver in {"CP-SAT", "HGS", "PyVRP"}:
            zz = {(r["instance"], r["seed"]): r["score"] for r in families[group, "ZZ"]}
            ratios = [
                100 * (zz[r["instance"], r["seed"]] / r["score"] - 1)
                for r in valid
                if zz[r["instance"], r["seed"]] is not None
            ]
            print(
                "Paired ZZ excess (%)",
                round(mean(ratios), 4) if ratios else "n/a",
                "peer wins",
                sum(x > 0 for x in ratios),
                "ties",
                ratios.count(0),
                "of",
                len(ratios),
            )


if __name__ == "__main__":
    main()
