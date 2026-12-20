"""Audit the local schedules and compare to two pinned reference snapshots."""

import argparse
import csv
import hashlib
import json
from pathlib import Path
import re
from statistics import mean
import sys

import openpyxl
from vendor import ints
from frontier import CACHE, DATA, RECONSTRUCT, ROOT, shops

PEERS = {"CPO": 7, "ORT9.14": 13, "Hexaly": 19, "OptalCP": 25}


def baseline(raw):
    rows = raw.splitlines()
    j, m = ints(rows[1])[:2]
    slots = [[] for _ in range(m)]
    length = 0
    for k in range(j):
        p = ints(rows[3 + k])
        left = sum(p)
        length = max(length, left)
        r = 0
        for d, i in zip(p, ints(rows[4 + j + k])):
            left -= d
            slots[i - 1].append((r, d, left))
            r += d
    load = max(sum(t[1] for t in row) for row in slots)
    simple = max(length, load)
    bound = simple
    for row in slots:
        row.sort(reverse=True)
        for q in {t[2] for t in row}:
            total = 0
            for r, p, tail in row:
                if tail >= q:
                    total += p
                    bound = max(bound, r + total + q)
    return simple, bound


def references(data):
    xlsx = ROOT / "tmp/market-data/paper.xlsx"
    bks = CACHE / "bks.json"
    assert (
        hashlib.sha256(xlsx.read_bytes()).hexdigest()
        == "9f4024f18f11dc510b69e10ae4df02a46d6938225b70f9da153681c1f7252b0c"
    )
    assert (
        hashlib.sha256(bks.read_bytes()).hexdigest()
        == "e5a561734eb352b37a42ef1ca82b36a14b83fed135d874ea58bdda70298782f0"
    )
    rows = list(
        openpyxl.load_workbook(xlsx, read_only=True, data_only=True).active.values
    )[2:]
    assert len(rows) == 332
    paper = {r[1].lower(): r for r in rows if r[0] != "DaCol & Teppan"}
    current = {
        r["instance"].lower().removesuffix("js"): r
        for r in json.loads(bks.read_bytes())
    }
    assert data.keys() == paper.keys() and data.keys() <= current.keys()
    refs = {}
    for n, (j, m, _) in data.items():
        r, v = paper[n], current[n]
        assert (j, m) == r[2:4] == tuple(map(int, v["size"].split(" x ")))
        lb, ub = v["lower_bound"], v["upper_bound"]
        assert r[4] == lb <= ub <= r[5]
        refs[n] = (lb, ub, r[5], {s: r[i : i + 2] for s, i in PEERS.items()})
    return refs


def read_local(directory, tag, names, data, seconds, workers=4, seed=1):
    table = {}
    with (directory / f"{tag}.jsonl").open() as f:
        orders = {}
        for line in f:
            n, s, o = json.loads(line)
            assert (n, s) not in orders
            orders[n, s] = o
    with (directory / f"{tag}.csv").open() as f:
        for r in csv.DictReader(f):
            n, s = r["instance"], r["solver"]
            j, m, raw = data[n]
            assert (n, s) not in table
            assert [
                int(r[k]) for k in ["jobs", "machines", "seconds", "workers", "seed"]
            ] == [j, m, seconds, workers, seed]
            lb = float(r["lb"])
            assert lb.is_integer()
            o = orders.pop((n, s))
            if not r["ub"]:
                assert r["status"] == "UNKNOWN" and o is None
                table[n, s] = (int(lb), None, None)
                continue
            ub = int(r["ub"])
            v = RECONSTRUCT(raw, o)
            assert lb <= v <= ub and (r["status"] == "Optimal") == (lb == ub)
            assert s != "zz" or v == ub
            table[n, s] = (int(lb), ub, v)
    assert not orders and table.keys() == {(n, s) for n in names for s in ["cp", "zz"]}
    return table


def stats(writer, label, group, solver, table, ref):
    names = sorted(group)
    valid = [n for n in names if table[n, solver][1] is not None]

    def avg(fn):
        return round(mean(fn(n, *table[n, solver][:2]) for n in valid), 5)

    for n in valid:
        lb, ub = table[n, solver][:2]
        assert lb <= ref[n][1] and ub >= ref[n][0], (n, solver, lb, ub, ref[n][:2])
    writer.writerow(
        [
            label,
            solver,
            len(names),
            len(valid),
            sum(table[n, solver][0] == table[n, solver][1] for n in valid),
            sum(table[n, solver][1] <= ref[n][1] for n in valid),
            sum(table[n, solver][0] >= ref[n][0] for n in valid),
            avg(lambda n, lb, ub: 100 * (ub / ref[n][1] - 1)),
            avg(lambda n, lb, ub: 100 * (1 - lb / ref[n][0])),
            avg(lambda n, lb, ub: 100 * (ub - lb) / ub),
        ]
    )


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("directory", nargs="?", type=Path, default=DATA)
    directory = p.parse_args().directory
    _, data, shared = shops()
    ref = references(data)
    more = data.keys() - shared
    wide = {n for n in more if data[n][0] > 32}
    opened = {n for n in data if ref[n][0] < ref[n][1]}
    parts = {
        "all": set(data),
        "shared": shared,
        "additional": more,
        "narrow": more - wide,
        "wide": wide,
        "known": data.keys() - opened,
        "open": opened,
    }
    for family in sorted({re.sub("[0-9]", "", n) for n in data}):
        parts[family] = {n for n in data if n.startswith(family)}
    table = read_local(directory, "one", data, data, 1)
    for n in data:
        for s, pair in ref[n][3].items():
            table[n, s] = pair
    bounds = {n: baseline(raw) for n, (_, _, raw) in data.items()}
    for n, (simple, static) in bounds.items():
        assert simple <= static <= table[n, "zz"][0]
    with (directory / "joined.csv").open("w") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(
            [
                "instance",
                "jobs",
                "machines",
                "cohort",
                "ref_lb",
                "ref_ub",
                "paper_ub",
                *[s + "_" + k for s in ["zz", "cp", *PEERS] for k in ("lb", "ub")],
                "cp_earliest",
                "load_lb",
                "static_lb",
            ]
        )
        for n, (j, m, _) in sorted(data.items()):
            w.writerow(
                [
                    n,
                    j,
                    m,
                    "shared" if n in shared else "additional",
                    *ref[n][:3],
                    *[v for s in ["zz", "cp", *PEERS] for v in table[n, s][:2]],
                    table[n, "cp"][2],
                    *bounds[n],
                ]
            )
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        "group solver n feasible proofs ub_hits lb_hits excess_pct lb_shortfall_pct gap_pct".split()
    )

    def compare(label, g, t, solvers):
        for s in solvers:
            stats(w, label, g, s, t, ref)
        paired = [n for n in g if all(t[n, s][1] is not None for s in ["zz", "cp"])]

        def wins(k):
            diffs = [
                (t[n, "zz"][k] - t[n, "cp"][k]) * (-1 if k == 0 else 1) for n in paired
            ]
            return [
                sum(x < 0 for x in diffs),
                diffs.count(0),
                sum(x > 0 for x in diffs),
            ]

        print(
            label,
            len(paired),
            "objective",
            wins(1),
            "earliest",
            wins(2),
            "bound",
            wins(0),
            file=sys.stderr,
        )

    with (directory / "diagnosis.csv").open("w") as f:
        out = csv.writer(f, lineterminator="\n")
        out.writerow(
            "group n proved only_ub_hit only_lb_hit neither primal_pct reference_pct dual_pct load_closures static_closures improved_static".split()
        )
        for label, g in parts.items():
            counts = [0] * 4
            terms = []
            for n in g:
                lb, ub, _ = table[n, "zz"]
                low, high = ref[n][:2]
                assert lb <= low <= high <= ub and (lb != low or ub != high or lb == ub)
                counts[2 * int(ub > high) + int(lb < low)] += 1
                terms.append(
                    ((ub - high) / high, (high - low) / high, (low - lb) / high)
                )
            out.writerow(
                [
                    label,
                    len(g),
                    *counts,
                    *[round(100 * mean(col), 5) for col in zip(*terms)],
                    *[
                        sum(bounds[n][k] == table[n, "zz"][1] for n in g)
                        for k in (0, 1)
                    ],
                    sum(bounds[n][1] < table[n, "zz"][0] for n in g),
                ]
            )
    for label, g in parts.items():
        compare(label, g, table, ["zz", "cp", *PEERS])
    for tag, group, seconds, workers in [
        ("five", shared, 5, 4),
        ("hard", opened, 5, 4),
        ("open8", opened, 1, 8),
        ("shared8", shared, 1, 8),
        ("serial", set(sorted(data)[::10]), 1, 8),
    ]:
        compare(
            tag,
            group,
            read_local(directory, tag, group, data, seconds, workers),
            ["zz", "cp"],
        )


if __name__ == "__main__":
    main()
