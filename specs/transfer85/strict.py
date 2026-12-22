"""External process deadline on the final release, including CLI I/O."""

import csv
import json
import gzip
import subprocess
import sys
from time import perf_counter
from run85 import HERE, PANEL as ALL, TARGETS, emit
from replay import check, digest

from pathlib import Path


def source(n):
    return Path("tmp/85/models") / (n + ".mps")


TARGETS = list(TARGETS)


def jobs():
    for seed in range(2):
        for n in TARGETS[seed:] + TARGETS[:seed]:
            for lab in (
                ["base", "edge"] if TARGETS.index(n) % 2 == seed else ["edge", "base"]
            ):
                yield n, seed, lab


def run(binaries, points):
    for n, seed, lab in jobs():
        binary = binaries[lab]
        path = source(n)
        record = dict(
            instance=n,
            sha256=digest(path),
            seed=seed,
            budget=2,
            solver="edge",
            tag="strict" + lab,
            build=lab,
            status="timeout",
            seconds="",
            primal="",
            dual="",
        )
        start = perf_counter()
        try:
            out = subprocess.run(
                [binary, path, f"hxSeed={seed}", "hxTimeLimit=1.55"],
                check=True,
                capture_output=True,
                timeout=2,
            )
        except subprocess.TimeoutExpired:
            out = None
        elapsed = perf_counter() - start
        record["seconds"] = elapsed
        if out is not None and elapsed <= 2:
            data = json.loads(out.stdout)
            record.update(
                status=data["status"], primal=data["objective"], dual=data["dual_bound"]
            )
            if data["objective"] is not None:
                points[f"transfer85-strict{lab}-{n}-2-{seed}-edge"] = {
                    k: v for k, v in data["decisions"].items() if v
                }
        yield record


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    archive = HERE / "strict.json.gz"
    if len(sys.argv) == 3:
        points = {}
        emit(run(dict(zip(["base", "edge"], sys.argv[1:])), points))
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    else:
        rows = list(csv.DictReader((HERE / "strict.csv").open()))
        assert [(r["instance"], int(r["seed"]), r["build"]) for r in rows] == list(
            jobs()
        )
        for r in rows:
            assert (
                r["budget"] == "2"
                and r["solver"] == "edge"
                and r["tag"] == "strict" + r["build"]
            )
            if r["status"] == "timeout":
                assert not r["primal"] and not r["dual"]
            else:
                assert float(r["seconds"]) <= 2
        for n in TARGETS:
            print(
                n,
                [
                    (
                        lab,
                        [
                            r["primal"] or r["status"]
                            for r in rows
                            if r["instance"] == n and r["build"] == lab
                        ],
                    )
                    for lab in ["base", "edge"]
                ],
            )
        points = json.loads(gzip.decompress(archive.read_bytes()))
        used = set()
        for n in TARGETS:
            used.update(
                check(
                    source(n),
                    [r for r in rows if r["instance"] == n],
                    ALL[n],
                    points,
                    False,
                    "transfer85",
                )
            )
        assert points.keys() == used
        print(len(used), "strict deadline points")
