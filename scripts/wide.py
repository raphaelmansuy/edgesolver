"""Paired job-shop runs, with independent replay from archived orders."""

import argparse
from concurrent.futures import ProcessPoolExecutor
import csv
import json
import os
from pathlib import Path
from statistics import mean, median
import subprocess
import sys
import tempfile

from frontier import RECONSTRUCT, ROOT, shops
from vendor import check, ints

FIELDS = "instance jobs machines build seconds workers seed status lb ub setup_s solve_s probes incremental_nodes starts proof_nodes learned_conflicts repairs".split()


def adapter(name):
    return (
        Path(os.environ.get("ZZ_EXAMPLES_DIR", ROOT / "target/release/examples")) / name
    )


def pair(args, seconds=1):
    source, name, (jobs, machines, raw), before, reverse, seed = args
    results = []
    with tempfile.TemporaryDirectory() as d:
        src, data = Path(d) / "jobshop.hxm", Path(d) / "input.txt"
        src.write_bytes(source)
        data.write_text(raw)
        builds = [
            ("before", before),
            ("after", adapter("market")),
        ]
        for tag, binary in builds[::-1] if reverse else builds:
            dest = Path(d) / tag
            result = json.loads(
                subprocess.check_output(
                    [binary, src, data, str(seed), str(seconds), dest, "4"],
                    timeout=seconds + 34,
                )
            )
            s = result["solution"]
            assert s["method"] == "critical-path" and s["violation"] == 0
            check("jobshop", raw, dest.read_text(), s)
            orders = list(map(ints, dest.read_text().splitlines()))
            results.append(
                (
                    [
                        name,
                        jobs,
                        machines,
                        tag,
                        seconds,
                        4,
                        seed,
                        s["status"],
                        s["lower_bound"],
                        int(s["objectives"][0]),
                        result["setup"],
                        result["elapsed"],
                        *(s[k] for k in FIELDS[12:]),
                    ],
                    orders,
                )
            )
    return results


def run(path, before, lanes, seed, wide_only):
    source, data, _ = shops()
    if wide_only:
        data = {k: v for k, v in data.items() if v[0] > 32}
    path.mkdir(exist_ok=True)
    with (
        (path / "runs.csv").open("x") as f,
        (path / "orders.jsonl").open("x") as g,
        ProcessPoolExecutor(lanes) as pool,
    ):
        w = csv.writer(f, lineterminator="\n")
        w.writerow(FIELDS)
        for results in pool.map(
            pair,
            (
                (source, name, data[name], before, (k + seed - 1) % 2, seed)
                for k, name in enumerate(sorted(data))
            ),
        ):
            for row, orders in results:
                w.writerow(row)
                print(
                    json.dumps([row[0], row[3], orders], separators=(",", ":")), file=g
                )
            f.flush()
            g.flush()


def audit(path, seed, wide_only):
    _, data, shared = shops()
    with (ROOT / "specs/frontier/joined.csv").open() as f:
        refs = {r["instance"]: r for r in csv.DictReader(f)}
    assert data.keys() == refs.keys()
    wide = {k for k, (j, _, _) in data.items() if j > 32}
    groups = {
        "all": set(data),
        "shared": shared,
        "additional": data.keys() - shared,
        "narrow": data.keys() - shared - wide,
        "wide": wide,
        "open": {k for k, r in refs.items() if r["ref_lb"] != r["ref_ub"]},
    }
    for family in ["dmu", "swv", "ta"]:
        groups[family + "_wide"] = {k for k in wide if k.startswith(family)}
    if wide_only:
        groups = {k: v for k, v in groups.items() if "wide" in k}
        data = {k: data[k] for k in wide}
    orders = {}
    for line in (path / "orders.jsonl").read_text().splitlines():
        name, tag, order = json.loads(line)
        assert (name, tag) not in orders
        orders[name, tag] = order
    rows = {}
    with (path / "runs.csv").open() as f:
        for r in csv.DictReader(f):
            k = r["instance"]
            key = k, r["build"]
            assert key not in rows
            j, m, raw = data[k]
            assert [int(r[x]) for x in FIELDS[4:7]] == [1, 4, seed]
            assert (int(r["jobs"]), int(r["machines"])) == (j, m)
            assert 0 < int(r["probes"]) <= 250_000_000
            a, b, static = (int(refs[k][x]) for x in ["ref_lb", "ref_ub", "static_lb"])
            lb, ub = int(r["lb"]), int(r["ub"])
            assert static <= lb <= min(b, ub) and ub >= a, (key, lb, ub)
            assert r["status"] == ("Optimal" if lb == ub else "Feasible")
            assert RECONSTRUCT(raw, orders.pop(key)) == ub, key
            rows[key] = dict(
                ub=ub,
                lb=lb,
                proof=int(lb == ub),
                hit=int(ub == b),
                gap=100 * (ub - b) / b,
                setup=1000 * float(r["setup_s"]),
                solve=float(r["solve_s"]),
                lift=int(lb > static),
                repaired=int(int(r["repairs"]) > 0),
                proved_nodes=int(int(r["proof_nodes"]) > 0),
            )
    assert not orders and set(rows) == {
        (k, t) for k in data for t in ["before", "after"]
    }
    if wide_only:
        assert not any(rows[k, "before"]["repaired"] for k in wide)
        assert any(rows[k, "after"]["repaired"] for k in wide)
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        "group n build proofs hits excess_pct median_setup_ms setup_sum_s solve_sum_s repair_cases search_cases above_static shorter equal longer".split()
    )
    for group, names in groups.items():
        for tag, peer in [("before", "after"), ("after", "before")]:
            items = [rows[k, tag] for k in sorted(names)]
            diff = [rows[k, tag]["ub"] - rows[k, peer]["ub"] for k in names]

            def total(field):
                return sum(i[field] for i in items)

            w.writerow(
                [
                    group,
                    len(names),
                    tag,
                    total("proof"),
                    total("hit"),
                    round(mean(i["gap"] for i in items), 5),
                    round(median(i["setup"] for i in items), 5),
                    round(total("setup") / 1000, 5),
                    round(total("solve"), 4),
                    total("repaired"),
                    total("proved_nodes"),
                    total("lift"),
                    sum(d < 0 for d in diff),
                    diff.count(0),
                    sum(d > 0 for d in diff),
                ]
            )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--before", type=Path, help="run both versions before replay")
    parser.add_argument("--lanes", type=int, default=3)
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--wide-only", action="store_true")
    args = parser.parse_args()
    if args.before:
        run(
            args.directory, args.before.resolve(), args.lanes, args.seed, args.wide_only
        )
    audit(args.directory, args.seed, args.wide_only)
