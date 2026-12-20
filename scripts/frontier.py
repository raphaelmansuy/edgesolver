"""Matched classical job-shop comparison, independent of reference scores."""

import argparse
from concurrent.futures import ProcessPoolExecutor
import csv
import hashlib
import json
from pathlib import Path
import runpy
import subprocess
import sys
import tempfile
import zipfile

from vendor import ROOT, check, ints

CACHE = ROOT / "tmp/frontier"
DATA = ROOT / "specs/frontier"
RECONSTRUCT = runpy.run_path(str(ROOT / "scripts/shop-check.py"))["reconstruct"]
FIELDS = "instance jobs machines solver seconds workers seed status lb ub setup_s solve_s conflicts attempts".split()


def shops():
    archive = CACHE / "jsp.zip"
    original = ROOT / "tmp/vendor/jobshop.zip"
    assert (
        hashlib.sha256(archive.read_bytes()).hexdigest()
        == "7d3bfd0b68a54594421d61f556559cde21ced2fa35afb382777e02825ddfe618"
    )
    assert (
        hashlib.sha256(original.read_bytes()).hexdigest()
        == "9fe3edcaa05ee14eb456210e88f846de172e0ae6d634f27795b5cb7aa3030e01"
    )
    result = {}
    with zipfile.ZipFile(archive) as z, zipfile.ZipFile(original) as vendor:
        prefix = z.namelist()[0]
        script = vendor.read("jobshop/jobshop.hxm")
        shared = {Path(f).stem for f in vendor.namelist() if f.endswith(".txt")}
        for spec in json.loads(z.read(prefix + "classical.json")):
            name = spec["name"]
            assert name.isalnum() and name not in result
            j, m, *body = ints(z.read(prefix + spec["path"]))
            assert (j, m) == (spec["jobs"], spec["machines"]) and len(body) == 2 * j * m
            durations = [
                body[i + 1 : i + 2 * m : 2] for i in range(0, len(body), 2 * m)
            ]
            routes = [
                [x + 1 for x in body[i : i + 2 * m : 2]]
                for i in range(0, len(body), 2 * m)
            ]
            assert all(sorted(r) == list(range(1, m + 1)) for r in routes)
            assert min(body[1::2]) >= 0
            if name in shared:
                raw = vendor.read(f"jobshop/instances/{name}.txt").decode()
                lines = raw.splitlines()
                assert ints(lines[1])[:2] == [j, m]
                assert list(map(ints, lines[3 : 3 + j])) == durations
                assert list(map(ints, lines[4 + j : 4 + 2 * j])) == routes
            else:
                lines = ["nb_jobs nb_machines", f"{j} {m} 0 0 0 0", "Times"]
                for rows in (durations, routes):
                    if rows is routes:
                        lines.append("Machines")
                    lines.extend(" ".join(map(str, row)) for row in rows)
                raw = "\n".join(lines) + "\n"
            result[name] = (j, m, raw)
    assert len(result) == 242 and len(shared) == 53 and shared <= result.keys()
    return script, result, shared


def solve_pair(args):
    from market import schedule

    script, name, (j, m, raw), seconds, workers, seed, reverse = args
    out = []
    with tempfile.TemporaryDirectory() as td:
        path = Path(td) / "input.txt"
        path.write_text(raw)
        src = Path(td) / "jobshop.hxm"
        src.write_bytes(script)
        dest = Path(td) / "witness"
        for solver in ["cp", "zz"] if reverse else ["zz", "cp"]:
            if solver == "cp":
                captured = []
                setup, elapsed, status, cost, bound, _, _ = schedule(
                    path, seed, seconds, workers, captured
                )
                orders = captured or None
                conflicts = repairs = None
            else:
                result = json.loads(
                    subprocess.check_output(
                        [
                            ROOT / "target/release/examples/market",
                            src,
                            path,
                            str(seed),
                            str(seconds),
                            dest,
                            str(workers),
                        ],
                        timeout=seconds + 30,
                    )
                )
                setup, elapsed = result["setup"], result["elapsed"]
                s = result["solution"]
                assert s["method"] == "critical-path"
                check("jobshop", raw, dest.read_text(), s)
                orders = list(map(ints, dest.read_text().splitlines()))
                status, cost, bound = (
                    s["status"],
                    int(s["objectives"][0]),
                    s["lower_bound"],
                )
                conflicts, repairs = s["learned_conflicts"], s["repairs"]
            if cost is not None:
                assert RECONSTRUCT(raw, orders) <= cost
                assert bound <= cost and (status == "Optimal") == (bound == cost)
            out.append(
                (
                    [
                        name,
                        j,
                        m,
                        solver,
                        seconds,
                        workers,
                        seed,
                        status,
                        bound,
                        cost,
                        round(setup, 6),
                        round(elapsed, 6),
                        conflicts,
                        repairs,
                    ],
                    orders,
                )
            )
    return out


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--seconds", type=int, default=1)
    p.add_argument("--workers", type=int, default=4)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument("--lanes", type=int, default=3)
    p.add_argument(
        "--subset",
        choices=["shared", "additional", "all", "open", "sample"],
        default="all",
    )
    p.add_argument("--orders", type=Path, required=True)
    a = p.parse_args()
    script, data, shared = shops()
    names = sorted(
        n for n in data if a.subset == "all" or (n in shared) == (a.subset == "shared")
    )
    if a.subset == "sample":
        names = sorted(data)[::10]
    if a.subset == "open":
        bks = CACHE / "bks.json"
        assert (
            hashlib.sha256(bks.read_bytes()).hexdigest()
            == "e5a561734eb352b37a42ef1ca82b36a14b83fed135d874ea58bdda70298782f0"
        )
        names = sorted(
            {
                r["instance"].lower().removesuffix("js")
                for r in json.loads(bks.read_bytes())
                if r["lower_bound"] != r["upper_bound"]
            }
            & data.keys()
        )
        assert len(names) == 60
    jobs = [
        (script, n, data[n], a.seconds, a.workers, a.seed, i % 2)
        for i, n in enumerate(names)
    ]
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(FIELDS)
    with a.orders.open("x") as f, ProcessPoolExecutor(a.lanes) as pool:
        for pair in pool.map(solve_pair, jobs):
            for row, orders in pair:
                w.writerow(row)
                print(
                    json.dumps([row[0], row[3], orders], separators=(",", ":")), file=f
                )
            sys.stdout.flush()
            f.flush()


if __name__ == "__main__":
    main()
