"""Paired restart stress tests and scale checks. Run after wide.py."""

import argparse
import csv
import gzip
import hashlib
import json
import sys
import zipfile
from concurrent.futures import ProcessPoolExecutor
from functools import partial
from pathlib import Path
from statistics import mean

import openpyxl

from frontier import CACHE, ROOT, shops
from vendor import ints
from wide import FIELDS, pair


def inputs(all_sizes=False):
    source, data, _ = shops()
    book = ROOT / "tmp/market-data/paper.xlsx"
    assert (
        hashlib.sha256(book.read_bytes()).hexdigest()
        == "9f4024f18f11dc510b69e10ae4df02a46d6938225b70f9da153681c1f7252b0c"
    )
    paper = {
        r[1].lower(): r
        for r in list(
            openpyxl.load_workbook(book, read_only=True, data_only=True).active.values
        )[2:]
    }
    assert len(paper) == 332
    refs = {n: paper[n] for n in data}
    with zipfile.ZipFile(CACHE / "jsp.zip") as z:
        prefix = z.namelist()[0]
        for v in json.loads(z.read(prefix + "large.json")):
            name = v["name"]
            if (
                not name.startswith("lta")
                or not all_sizes
                and v["jobs"] * v["machines"]
                not in (
                    10000,
                    100000,
                )
            ):
                continue
            j, m, *body = ints(z.read(prefix + v["path"]))
            assert (j, m) == (v["jobs"], v["machines"]) and len(body) == 2 * j * m
            lines = ["nb_jobs nb_machines", f"{j} {m} 0 0 0 0", "Times"]
            for offset in [1, 0]:
                if not offset:
                    lines.append("Machines")
                for a in range(0, len(body), 2 * m):
                    row = body[a + offset : a + 2 * m : 2]
                    if not offset:
                        assert sorted(row) == list(range(m))
                    else:
                        assert min(row) >= 0
                    lines.append(" ".join(str(x + 1 - offset) for x in row))
            data[name] = (j, m, "\n".join(lines) + "\n")
            refs[name] = paper[v["origin"]]
    assert len(data) == (332 if all_sizes else 292)
    for n, (j, m, _) in data.items():
        assert refs[n][2:4] == (j, m)
    return source, data, refs


def cases(data, longer, ablation):
    # Hold seeds 1-6 out of the repeat study. The exploratory runs used them.
    names = ["ta51", "ta59", "ta64"] + [f"ta{i}" for i in range(71, 81)]
    if longer:
        return [(n, 1) for n in names]
    repeats = [(n, s) for s in range(7, 17) for n in names]
    if ablation:
        return repeats
    return repeats + [(n, 1) for n in sorted(data) if n.startswith("lta")]


def run(path, before, lanes, source, data, longer, ablation):
    prefix = "ablation" if ablation else "ten" if longer else "extra"
    with (path / f"{prefix}.csv").open("x") as f, gzip.open(
        path / f"{prefix}.jsonl.gz", "xt", compresslevel=1
    ) as g, ProcessPoolExecutor(lanes) as pool:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(FIELDS)
        for results in pool.map(
            partial(pair, seconds=10 if longer else 1),
            (
                (source, n, data[n], before, k % 2, s)
                for k, (n, s) in enumerate(cases(data, longer, ablation))
            ),
        ):
            for row, orders in results:
                w.writerow(row)
                print(
                    json.dumps([row[0], row[6], row[3], orders], separators=(",", ":")),
                    file=g,
                )
            f.flush()
            g.flush()


def replay(problem, orders):
    # Number nodes by job and position. Consume each precedence edge once.
    j, m, raw = problem
    lines = raw.splitlines()
    assert len(orders) == m
    n = j * m
    pos = [0] * n
    duration = []
    for job in range(j):
        times = ints(lines[3 + job])
        route = ints(lines[4 + j + job])
        assert len(times) == m and sorted(route) == list(range(1, m + 1))
        duration.extend(times)
        for k, machine in enumerate(route):
            pos[job * m + machine - 1] = job * m + k
    following = [-1] * n
    degree = [int(i % m > 0) for i in range(n)]
    for machine, row in enumerate(orders):
        assert sorted(row) == list(range(j))
        last = -1
        for job in row:
            i = pos[job * m + machine]
            if last >= 0:
                following[last] = i
                degree[i] += 1
            last = i
    ready = [i for i, d in enumerate(degree) if d == 0]
    end = [0] * n
    for i in ready:
        end[i] += duration[i]
        for child in (i + 1 if (i + 1) % m else -1, following[i]):
            if child >= 0:
                end[child] = max(end[child], end[i])
                degree[child] -= 1
                if degree[child] == 0:
                    ready.append(child)
    assert len(ready) == n
    return max(end)


def comparison(rows, refs):
    """One paired seed-1 result per unique input, including the 50 scale cases."""
    table = {(r["instance"], r["build"]): r for r in rows if r["seed"] == "1"}
    assert len(table) == 2 * len(refs)
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        "instance published_name jobs machines before_lb before_ub after_lb after_ub hexaly14_lb hexaly14_ub hexaly14_seconds after_vs_hexaly14_pct".split()
    )
    for name, paper in sorted(refs.items()):
        base = table[name, "before"]
        current = table[name, "after"]
        w.writerow(
            [
                name,
                *paper[1:4],
                base["lb"],
                base["ub"],
                current["lb"],
                current["ub"],
                *paper[19:21],
                paper[24],
                round(100 * (int(current["ub"]) - paper[20]) / paper[20], 6),
            ]
        )


def audit(path, data, refs, longer, ablation, join):
    prefix = "ablation" if ablation else "ten" if longer else "extra"
    with (path / f"{prefix}.csv").open() as f:
        rows = list(csv.DictReader(f))
    pending = {
        (n, s, t) for n, s in cases(data, longer, ablation) for t in ("before", "after")
    }
    with gzip.open(path / f"{prefix}.jsonl.gz", "rt") as g:
        for r, line in zip(rows, g, strict=True):
            n, s, t, orders = json.loads(line)
            pending.remove((n, s, t))
            assert (n, s, t) == (r["instance"], int(r["seed"]), r["build"])
            assert [int(r[k]) for k in ("jobs", "machines", "seconds", "workers")] == [
                *data[n][:2],
                10 if longer else 1,
                4,
            ]
            lb, ub = int(r["lb"]), int(r["ub"])
            assert 0 < int(r["probes"]) <= 250_000_000
            assert lb <= min(ub, refs[n][5], refs[n][20]) and ub >= max(
                refs[n][4], refs[n][19]
            )
            assert r["status"] == ("Optimal" if lb == ub else "Feasible")
            assert replay(data[n], orders) == ub
    assert not pending
    # Independently verify the cut on TA73, using the physical route file.
    jobs, _, raw = data["ta73"]
    lines = raw.splitlines()
    cut = []
    for i in range(jobs):
        k = ints(lines[4 + jobs + i]).index(9)
        p = ints(lines[3 + i])
        if sum(p[k + 1 :]) >= 68:
            cut.append(p[k])
    assert (len(cut), sum(cut)) == (99, 5500)
    with (path / "runs.csv").open() as f:
        main = list(csv.DictReader(f))
    assert len(main) == 484 and {r["instance"] for r in main} == {
        n for n in data if not n.startswith("lta")
    }
    if join:
        return comparison(main + rows, refs)
    groups = {}
    for r in (rows if longer or ablation else main + rows):
        n = r["instance"]
        if longer:
            keys = [n, "ten13"]
            if int(n[2:]) >= 71:
                keys.append("ten10")
        elif n.startswith("lta"):
            keys = [f"large_{r['jobs']}x{r['machines']}"]
        elif int(r["seed"]) > 1:
            keys = [n, "repeat13"]
            if int(n[2:]) >= 71:
                keys.append("repeat10")
        else:
            keys = ["classical"]
            if int(r["jobs"]) > 32:
                keys.append("wide")
            if int(r["jobs"]) == 100:
                keys.append("largest10")
        for k in keys:
            groups.setdefault(k, {})[n, r["seed"], r["build"]] = r
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        "group n build proofs mean_ub worst_ub mean_s shorter equal longer hex14_proofs vs_hex14_shorter equal_hex14 longer_hex14 excess_hex14_pct".split()
    )
    for group, items in groups.items():
        for tag in ("before", "after"):
            selected = [r for (n, s, t), r in items.items() if tag == t]
            cost = [int(r["ub"]) for r in selected]
            old = [
                int(items[r["instance"], r["seed"], "before"]["ub"]) for r in selected
            ]
            hexaly = [refs[r["instance"]] for r in selected]

            def counts(other):
                return [
                    sum(x < y for x, y in zip(cost, other)),
                    sum(x == y for x, y in zip(cost, other)),
                    sum(x > y for x, y in zip(cost, other)),
                ]

            w.writerow(
                [
                    group,
                    len(selected),
                    tag,
                    sum(r["status"] == "Optimal" for r in selected),
                    round(mean(cost), 3),
                    max(cost),
                    round(mean(float(r["solve_s"]) for r in selected), 5),
                    *counts(old),
                    sum(r[19] == r[20] for r in hexaly),
                    *counts([r[20] for r in hexaly]),
                    round(
                        mean(100 * (x - r[20]) / r[20] for x, r in zip(cost, hexaly)), 5
                    ),
                ]
            )


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--before", type=Path)
    parser.add_argument("--lanes", type=int, default=3)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument(
        "--join",
        action="store_true",
        help="export the seed-1 comparison against the workbook",
    )
    mode.add_argument(
        "--ablation",
        action="store_true",
        help="repeat study with endpoint ordering disabled in control",
    )
    mode.add_argument(
        "--ten", action="store_true", help="separate 10-second run at seed 1"
    )
    args = parser.parse_args()
    model, data, refs = inputs()
    if args.join and args.before:
        parser.error("--join is for replay only")
    if args.before:
        run(
            args.directory,
            args.before.resolve(),
            args.lanes,
            model,
            data,
            args.ten,
            args.ablation,
        )
    audit(args.directory, data, refs, args.ten, args.ablation, args.join)
