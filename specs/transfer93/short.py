"""Separate end-to-end deadline experiment. Wall time stops at process exit."""

import csv
import gzip
import json
import os
import re
import subprocess
import sys
from time import perf_counter
from bench93 import HERE, bench, source, refs, targets

if not __debug__:
    raise RuntimeError("enable assertions")
archive = HERE / "short.json.gz"


def jobs():
    for seed in range(2):
        for sec in (0.25, 0.5, 1):
            for n in targets:
                for label in ("base", "edge") if seed == 0 else ("edge", "base"):
                    yield n, seed, sec, label


def run():
    points = {}
    for i, (n, seed, sec, tag) in enumerate(jobs()):
        path = source(n)
        env = dict(os.environ, EDGESOLVER_TRACE_MIP="1")
        t = perf_counter()
        proc = subprocess.run(
            [f"tmp/93/{tag}", str(path), f"hxTimeLimit={sec}", f"hxSeed={seed}"],
            capture_output=True,
            check=True,
            env=env,
            timeout=30,
        )
        elapsed = perf_counter() - t
        result = json.loads(proc.stdout)
        x = result["decisions"]
        if result["objective"] is not None:
            points[f"short93-{tag}-{n}-{sec}-{seed}-edge"] = {
                j: v for j, v in x.items() if v
            }
        match = re.search(
            r"mip first construction obj=(\S+) elapsed_us=(\d+)", proc.stderr.decode()
        )
        r = dict(
            instance=n,
            sha256=bench.digest(path),
            solver="edge",
            seed=seed,
            budget=sec,
            tag=tag,
            status=result["status"],
            primal=result["objective"],
            dual=result["dual_bound"],
            seconds=round(elapsed, 6),
            first_us=match[2] if match else "",
            first_cost=match[1] if match else "",
        )
        if i == 0:
            w = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
            w.writeheader()
        w.writerow(r)
        sys.stdout.flush()
    archive.write_bytes(
        gzip.compress(
            json.dumps(points, sort_keys=True, separators=(",", ":")).encode(), mtime=0
        )
    )


def verify():
    rows = list(csv.DictReader((HERE / "short.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), float(r["budget"]), r["tag"]) for r in rows
    ] == list(jobs())
    points = json.loads(gzip.decompress(archive.read_bytes()))
    used = set()
    for n in targets:
        group = [r for r in rows if r["instance"] == n]
        used.update(bench.check(source(n), group, refs[n], points, False, "short93"))
        for t in ("base", "edge"):
            part = [r for r in group if r["tag"] == t]
            times = [float(r["seconds"]) / float(r["budget"]) for r in part]
            print(
                n,
                t,
                "plans",
                sum(bool(r["primal"]) for r in part),
                "over budget",
                sum(x > 1 for x in times),
                "over 110%",
                sum(x > 1.1 for x in times),
                "max ratio",
                round(max(times), 3),
            )
    assert used == points.keys()
    print(len(used), "points verified in", len(rows), "calls")


if "--run" in sys.argv:
    run()
else:
    verify()
