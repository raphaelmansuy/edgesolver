"""One process at a time, with an external two-second cutoff including CLI overhead."""

from pathlib import Path
import gzip
import json
import subprocess
import sys
from time import perf_counter

from run77 import NAMES, emit, source
from run import digest


def task(binary, name, seed):
    path = source(name)
    record = dict(
        instance=name,
        sha256=digest(path),
        seed=seed,
        budget=2,
        solver="edge",
        status="timeout",
        seconds="",
        primal="",
        dual="",
        build="edge",
        tag="strict",
    )
    start = perf_counter()
    try:
        data = subprocess.run(
            [binary, str(path), f"hxSeed={seed}", "hxTimeLimit=1.75"],
            check=True,
            capture_output=True,
            timeout=2,
        )
    except subprocess.TimeoutExpired:
        return dict(record, seconds=perf_counter() - start)
    elapsed = perf_counter() - start
    if elapsed > 2:
        return dict(record, seconds=elapsed)
    d = json.loads(data.stdout)
    record.update(
        seconds=elapsed, status=d["status"], primal=d["objective"], dual=d["dual_bound"]
    )
    if d["objective"] is not None:
        key = f"assignment77-strict-{name}-2-{seed}-edge.json.gz"
        with gzip.open(Path("tmp/audit67") / key, "wt") as f:
            json.dump({j: v for j, v in d["decisions"].items() if v}, f)
    return record


if __name__ == "__main__":
    emit(task(sys.argv[1], n, k) for n in NAMES for k in range(3))
