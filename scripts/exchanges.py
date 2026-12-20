"""Three-seed HXM runs. No reference values are passed to either binary."""

import argparse
import csv
import gzip
import json
import subprocess
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from time import perf_counter

from bottleneck import inputs, replay
from vendor import ROOT, ints
from wide import adapter

SEEDS = (1, 17, 43)
FIELDS = "instance jobs machines seed seconds workers status lb ub setup_s solve_s output_s wall_s probes starts repairs incremental_nodes".split()


def measure(path, source, data, lanes, baseline):
    binary = baseline or adapter("industrial")
    stem = "control" if baseline else "runs"
    names = sorted(data, key=lambda k: (-data[k][0] * data[k][1], k))
    if baseline:
        names = [k for k in names if data[k][:2] == (1000, 1000)]
    tasks = [
        (name, seed) for seed in (SEEDS[:1] if baseline else SEEDS) for name in names
    ]

    def solve(task):
        name, seed = task
        jobs, machines, problem = data[name]
        seconds = 10 if jobs * machines == 1_000_000 else 1
        with tempfile.TemporaryDirectory() as d:
            model, inp, dest = (
                Path(d) / f for f in ("jobshop.hxm", "input.txt", "orders")
            )
            model.write_bytes(source)
            inp.write_text(problem)
            start = perf_counter()
            s = json.loads(
                subprocess.check_output(
                    [binary, model, inp, str(seed), str(seconds), dest, "4"],
                    timeout=120,
                )
            )
            s.update(
                instance=name,
                jobs=jobs,
                machines=machines,
                seed=seed,
                seconds=seconds,
                workers=4,
                wall_s=perf_counter() - start,
            )
            out = dest.read_text()
        return s, out

    path.mkdir(exist_ok=True, parents=True)
    with (
        (path / f"{stem}.csv").open("x") as f,
        gzip.open(path / f"{stem}.jsonl.gz", "xt", compresslevel=2) as g,
        ThreadPoolExecutor(lanes) as pool,
    ):
        writer = csv.DictWriter(f, FIELDS, lineterminator="\n")
        writer.writeheader()
        for row, out in pool.map(solve, tasks):
            writer.writerow(row)
            print(
                json.dumps([row["instance"], row["seed"], out], separators=(",", ":")),
                file=g,
            )
            g.flush()
            f.flush()


def read_rows(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def check_row(row, line, problem, paper):
    name, seed, text = json.loads(line)
    j, m, _ = problem
    assert name == row["instance"] and seed == int(row["seed"])
    assert [int(row[k]) for k in ("jobs", "machines", "seconds", "workers")] == [
        j,
        m,
        10 if j * m == 1_000_000 else 1,
        4,
    ]
    assert 0 < int(row["probes"]) <= 250_000_000 and 0 < int(row["starts"]) <= 10000
    lb, ub = int(row["lb"]), int(row["ub"])
    assert row["status"] == ("Optimal" if lb == ub else "Feasible")
    assert lb <= min(ub, paper[5], paper[20]) and ub >= max(paper[4], paper[19])
    assert all(
        0 <= float(row[k]) <= float(row["wall_s"])
        for k in ("setup_s", "solve_s", "output_s")
    )
    orders = [ints(x) for x in text.splitlines()]
    assert replay(problem, orders) == ub, (name, seed, ub)


def audit(path, data, refs, stem):
    control = stem == "control"
    expected = {
        (name, seed)
        for name, (j, m, _) in data.items()
        if not control or j * m == 1_000_000
        for seed in (SEEDS[:1] if control else SEEDS)
    }
    rows = {}
    with gzip.open(path / f"{stem}.jsonl.gz", "rt") as g:
        for row, line in zip(read_rows(path / f"{stem}.csv"), g, strict=True):
            name = row["instance"]
            key = (name, int(row["seed"]))
            expected.remove(key)
            check_row(row, line, data[name], refs[name])
            rows[key] = row
    assert not expected
    return rows


def generate(path, data, refs):
    rows = audit(path, data, refs, "runs")
    control = audit(path, data, refs, "control")
    published = read_rows(ROOT / "specs/dense/vendor.csv")
    assert len(published) == 11 and published[-1]["instance"] == "mean"
    vendor = {
        r["instance"]: int(r["vendor_hex16"])
        for r in published[:-1]
        if r["published"] == refs[r["instance"]][1]
    }
    assert {n for n, _ in control} == set(vendor)
    before = {r["instance"]: r for r in read_rows(ROOT / "specs/dense/comparison.csv")}
    assert set(before) == set(data)
    import statistics as stats

    def mean(values):
        return round(stats.mean(values), 6)

    table = []
    for n in sorted(data):
        vals = [int(rows[n, s]["ub"]) for s in SEEDS]
        paper = refs[n][20]
        assert (
            before[n]["published"] == refs[n][1]
            and int(before[n]["hexaly14_ub"]) == paper
        )
        h = vendor.get(n)
        table.append(
            [
                n,
                refs[n][1],
                *data[n][:2],
                paper,
                h,
                control[n, 1]["ub"] if h else before[n]["after_ub"],
                *vals,
                min(vals),
                stats.median(vals),
                max(vals),
                sum(rows[n, s]["status"] == "Optimal" for s in SEEDS),
                mean(100 * (v / paper - 1) for v in vals),
                mean(100 * (v / h - 1) for v in vals) if h else None,
            ]
        )
    yield (
        "comparison",
        "instance published jobs machines hex14 hex16 prior_seed1 seed1 seed17 seed43 best median worst proofs mean_vs14_pct mean_vs16_pct",
        table,
    )
    groups = {
        "all": set(data),
        "classic": {n for n in data if not n.startswith("lta")},
        "other_scale": {n for n in data if n.startswith("lta") and n not in vendor},
        "million": set(vendor),
    }
    groups.update(
        {
            f"{j}x{m}": {n for n in data if data[n][:2] == (j, m)}
            for j, m in [(100, 100), (100, 1000), (1000, 100)]
        }
    )
    table = []
    for group, names in groups.items():
        for seed in (*SEEDS, "pooled", "control"):
            if seed == "control" and group != "million":
                continue
            source = control if seed == "control" else rows
            rr = [
                r
                for (n, s), r in source.items()
                if n in names and (seed in ("pooled", "control") or s == seed)
            ]
            gaps = [100 * (int(r["ub"]) / refs[r["instance"]][20] - 1) for r in rr]
            hits = [int(r["ub"]) for r in rr]
            other = (
                [100 * (int(r["ub"]) / vendor[r["instance"]] - 1) for r in rr]
                if group == "million"
                else []
            )
            table.append(
                [
                    group,
                    seed,
                    len(rr),
                    sum(r["status"] == "Optimal" for r in rr),
                    sum(v < 0 for v in gaps),
                    gaps.count(0),
                    sum(v > 0 for v in gaps),
                    mean(gaps),
                    mean(hits),
                    *(
                        mean(float(r[k]) for r in rr)
                        for k in ("setup_s", "solve_s", "output_s", "wall_s")
                    ),
                    sum(x < 0 for x in other) if other else None,
                    mean(other) if other else None,
                    round(max(other), 6) if other else None,
                ]
            )
    yield (
        "summary",
        "group seed runs proofs shorter14 equal14 longer14 vs14_pct mean_ub setup_s solve_s output_s wall_s shorter16 vs16_pct worst_vs16_pct",
        table,
    )


def report(directory, data, refs):
    for name, header, table in generate(directory, data, refs):
        import io

        output = io.StringIO()
        writer = csv.writer(output, lineterminator="\n")
        writer.writerow(header.split())
        writer.writerows(table)
        dest = directory / f"{name}.csv"
        if dest.exists():
            assert dest.read_text() == output.getvalue(), dest
        else:
            dest.write_text(output.getvalue())
        print(name, len(table), "rows verified")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--run", action="store_true")
    parser.add_argument("--before", type=Path)
    parser.add_argument("--lanes", type=int, default=3)
    args = parser.parse_args()
    source, data, refs = inputs(True)
    if args.run:
        measure(args.directory, source, data, args.lanes, args.before)
    else:
        report(args.directory, data, refs)
