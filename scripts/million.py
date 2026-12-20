"""Paired million-operation experiment on the two batch policies."""

import argparse
import csv
import gzip
import json
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from statistics import mean

from bottleneck import inputs, replay
from industrial import million
from wide import FIELDS


def measure(path, source, data, seconds, lanes):
    stem = f"million-{seconds}"
    with (path / f"{stem}.csv").open("x") as f, gzip.open(
        path / f"{stem}.jsonl.gz", "xt", compresslevel=2
    ) as g:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(FIELDS + ["output_s"])
        names = [n for n, (j, m, _) in sorted(data.items()) if j * m == 1_000_000]
        with ThreadPoolExecutor(lanes) as pool:
            for [(row, orders)] in pool.map(
                partial(million, source, seconds=seconds),
                names,
                (data[n] for n in names),
            ):
                name = row[0]
                w.writerow(row)
                print(json.dumps([name, orders], separators=(",", ":")), file=g)
                f.flush()
                g.flush()


def audit(path, data, refs, seconds):
    stem = f"million-{seconds}"
    with (path / "scale.csv").open() as f:
        first = {
            r["instance"]: int(r["ub"])
            for r in csv.DictReader(f)
            if int(r["jobs"]) * int(r["machines"]) == 1_000_000
        }
    assert len(first) == 10
    with (path / f"{stem}.csv").open() as f, gzip.open(
        path / f"{stem}.jsonl.gz", "rt"
    ) as g:
        rows = []
        for row, line in zip(csv.DictReader(f), g, strict=True):
            name, orders = json.loads(line)
            assert row["instance"] == name and row["build"] == "after"
            assert [int(row[x]) for x in FIELDS[1:3] + FIELDS[4:7]] == [
                1000,
                1000,
                seconds,
                4,
                1,
            ]
            lb, ub = int(row["lb"]), int(row["ub"])
            assert row["status"] == ("Optimal" if lb == ub else "Feasible")
            assert lb <= min(ub, refs[name][20]) and ub >= refs[name][19]
            assert 0 < int(row["probes"]) <= 250_000_000
            assert replay(data[name], orders) == ub
            rows.append(
                (
                    name,
                    first.pop(name),
                    ub,
                    refs[name][20],
                    float(row["setup_s"]),
                    float(row["solve_s"]),
                    float(row["output_s"]),
                )
            )
        assert not first
        print("instance,first_2s_ub,ub,hexaly14_ub,setup_s,solve_s,output_s")
        for row in rows:
            print(*row, sep=",")
        print("mean", *(round(mean(c), 5) for c in list(zip(*rows))[1:]), sep=",")


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("path", type=Path)
    p.add_argument("--run", action="store_true")
    p.add_argument("--seconds", type=int, default=2)
    p.add_argument("--lanes", type=int, default=1)
    args = p.parse_args()
    source, data, refs = inputs(all_sizes=True)
    if args.run:
        measure(args.path, source, data, args.seconds, args.lanes)
    audit(args.path, data, refs, args.seconds)
