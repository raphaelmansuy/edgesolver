"""Check additional unchanged fleet-first and scheduling instances."""

import hashlib
import csv
from pathlib import Path
import tempfile
import zipfile
import sys
from vendor import ROOT, run, unpack

from cache_inputs import files

writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow("instance,threads,method,status,objectives,probes".split(","))
with tempfile.TemporaryDirectory() as td:
    work = Path(td)
    unpack(ROOT / "tmp/vendor", work)
    for name, digest in files.items():
        kind = "cvrp" if name.endswith(".vrp") else "jobshop"
        with zipfile.ZipFile(ROOT / "tmp/vendor" / (kind + ".zip")) as z:
            raw = z.read(f"{kind}/instances/{name}")
        assert hashlib.sha256(raw).hexdigest() == digest
        (work / name).write_bytes(raw)
        for threads in (1, 4):
            sol = run(
                work,
                ROOT / "target/release/edgesolver",
                kind,
                name,
                [f"hxNbThreads={threads}"],
                work / f"{name}.{threads}.sol",
            )
            assert sol["probes"] <= 100000
            writer.writerow(
                [
                    name,
                    threads,
                    sol["method"],
                    sol["status"],
                    " ".join(map(str, sol["objectives"])),
                    sol["probes"],
                ]
            )
