"""Independently reconstruct earliest starts from stored machine orders."""

import argparse
import csv
import hashlib
import json
from pathlib import Path
import zipfile

from vendor import ROOT, ints


def reconstruct(data, orders):
    lines = data.strip().splitlines()
    jobs, machines = ints(lines[1])[:2]
    assert len(orders) == machines
    duration = {}
    parents = {}
    for j in range(jobs):
        prev = None
        times = ints(lines[3 + j])
        route = ints(lines[4 + jobs + j])
        assert len(times) == machines and sorted(route) == list(range(1, machines + 1))
        for m, p in zip(route, times):
            node = (j, m - 1)
            duration[node] = p
            parents[node] = [] if prev is None else [prev]
            prev = node
    for m, row in enumerate(orders):
        assert sorted(row) == list(range(jobs))
        for a, b in zip(row, row[1:]):
            parents[b, m].append((a, m))
    end = {}
    pending = set(parents)
    while pending:
        ready = [n for n in pending if all(k in end for k in parents[n])]
        assert ready, "cyclic order"
        for n in ready:
            end[n] = duration[n] + max((end[k] for k in parents[n]), default=0)
            pending.remove(n)
    return max(end.values())


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("results", type=Path)
    p.add_argument("orders", type=Path)
    args = p.parse_args()
    archive = ROOT / "tmp/vendor/jobshop.zip"
    assert (
        hashlib.sha256(archive.read_bytes()).hexdigest()
        == "9fe3edcaa05ee14eb456210e88f846de172e0ae6d634f27795b5cb7aa3030e01"
    )
    orders = json.loads(args.orders.read_text())
    count = 0
    with args.results.open() as f, zipfile.ZipFile(archive) as z:
        names = {Path(name).stem for name in z.namelist() if name.endswith(".txt")}
        assert len(names) == 53 and all(
            set(group) == names for group in orders.values()
        )
        for r in csv.DictReader(f):
            name = r["instance"]
            raw = z.read(f"jobshop/instances/{name}.txt").decode()
            cost = reconstruct(raw, orders[r["threads"]].pop(name))
            assert cost == int(r["makespan"]), name
            count += 1
    assert count and all(not group for group in orders.values())
    print(f"Reconstructed {count} schedules")


if __name__ == "__main__":
    main()
