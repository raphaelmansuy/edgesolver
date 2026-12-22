"""External process deadline on the final release, including CLI I/O."""

import csv
from fractions import Fraction
import json
import gzip
import subprocess
import sys
from time import perf_counter
from run80 import HERE, PANEL as ALL, source, emit
from replay import check, digest
from bounds80 import PRODUCTION, price

TARGETS = ["bnatt400", "graph20-20-1rand", "cbs-cta", "30n20b8", "cmflsp50-24-8-8"]


def jobs():
    for seed in range(5):
        for n in TARGETS[seed:] + TARGETS[:seed]:
            yield n, seed


def run(binary, points):
    for n, seed in jobs():
        path = source(n)
        record = dict(
            instance=n,
            sha256=digest(path),
            seed=seed,
            budget=2,
            solver="edge",
            tag="strict",
            status="timeout",
            seconds="",
            primal="",
            dual="",
        )
        start = perf_counter()
        try:
            out = subprocess.run(
                [binary, path, f"hxSeed={seed}", "hxTimeLimit=1.65"],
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
                points[f"transfer80-strict-{n}-2-{seed}-edge"] = {
                    k: v for k, v in data["decisions"].items() if v
                }
        yield record


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    archive = HERE / "strict.json.gz"
    if len(sys.argv) == 2:
        points = {}
        emit(run(sys.argv[1], points))
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    else:
        rows = list(csv.DictReader((HERE / "strict.csv").open()))
        assert [(r["instance"], int(r["seed"])) for r in rows] == list(jobs())
        b = price(json.loads(gzip.decompress((HERE / "prices.json.gz").read_bytes())))
        for r in rows:
            assert float(r["seconds"]) <= 2 and r["primal"] and r["dual"]
            assert r["budget"] == "2" and r["solver"] == "edge" and r["tag"] == "strict"
            if r["instance"] == PRODUCTION:
                assert Fraction(r["dual"]) <= b
            else:
                assert r["status"] == "Optimal" and Fraction(r["dual"]) == Fraction(
                    ALL[r["instance"]]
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
                    "transfer80",
                )
            )
        assert points.keys() == used
        print(len(used), "strict deadline points")
