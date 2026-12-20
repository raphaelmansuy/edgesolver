"""Validate complete replay tables and summarize by seed and worker count."""

import argparse
import csv
from pathlib import Path
from statistics import mean
import sys

if not __debug__:
    raise RuntimeError("validation requires Python assertions")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("files", nargs="+", type=Path)
    args = parser.parse_args()
    source = Path(__file__).resolve().parents[1] / "specs/published/comparison.csv"
    with source.open() as f:
        ref = {r["instance"]: r for r in csv.DictReader(f) if r["family"] == "jobshop"}
    assert len(ref) == 53
    groups = {}
    for path in args.files:
        with path.open() as f:
            for r in csv.DictReader(f):
                name = r["instance"]
                old = ref[name]
                key = tuple(int(r[k]) for k in ("seconds", "threads", "seed"))
                group = groups.setdefault(key, {})
                assert name not in group
                assert r["prior_status"] == old["zz_status"]
                assert int(r["prior"]) == float(old["zz"])
                assert (r["optimum"], r["hexaly"], r["hexaly_lb"]) == (
                    old["reference"],
                    old["published"],
                    old["published_lb"],
                )
                cost, opt, lb = map(
                    int, (r["makespan"], r["optimum"], r["lower_bound"])
                )
                assert lb <= opt <= cost and r["status"] == (
                    "Optimal" if lb == cost else "Feasible"
                )
                assert 0 <= int(r["proof_nodes"]) <= int(r["probes"]) <= 250000000
                group[name] = r
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(
        "seconds threads seed instances gap_pct lb_shortfall_pct hits proofs prior_better prior_equal prior_worse hexaly_better hexaly_equal hexaly_worse proof_nodes total_solve_s max_solve_s".split()
    )
    for key, group in sorted(groups.items()):
        assert group.keys() == ref.keys()
        rows = list(group.values())

        def compare(field):
            delta = [int(r[field]) - int(r["makespan"]) for r in rows]
            return sum(d < 0 for d in delta), delta.count(0), sum(d > 0 for d in delta)

        def gap(field):
            return mean(100 * (int(r[field]) / int(r["optimum"]) - 1) for r in rows)

        times = [float(r["solve_s"]) for r in rows]
        writer.writerow(
            [
                *key,
                len(rows),
                round(gap("makespan"), 6),
                round(-gap("lower_bound"), 6),
                compare("optimum")[1],
                sum(r["status"] == "Optimal" for r in rows),
                *compare("prior"),
                *compare("hexaly"),
                sum(int(r["proof_nodes"]) for r in rows),
                round(sum(times), 6),
                max(times),
            ]
        )


if __name__ == "__main__":
    main()
