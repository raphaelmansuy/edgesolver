"""Request a portable proof for all new five-second Edge optimum statuses."""

from bench import HERE, source
import csv
import subprocess
import sys
import tempfile
from pathlib import Path

w = csv.writer(sys.stdout, lineterminator="\n")
w.writerow(["instance", "budget", "exit", "verified", "diagnostic"])
for row in csv.DictReader((HERE / "runs.csv").open()):
    if (row["solver"], row["budget"], row["status"]) != ("edge", "5", "Optimal"):
        continue
    n = row["instance"]
    with tempfile.TemporaryDirectory() as td:
        proof = Path(td) / "proof.vipr"
        output = Path(td) / "out.json"
        p = subprocess.run(
            [
                "target/release/edgesolver",
                source(n),
                "hxTimeLimit=5",
                "hxSeed=0",
                "--proof",
                proof,
            ],
            capture_output=True,
            timeout=35,
        )
        verified = False
        if not p.returncode:
            output.write_bytes(p.stdout)
            subprocess.run(
                [
                    sys.executable,
                    "scripts/check_vipr.py",
                    source(n),
                    output,
                    proof,
                    "--checker",
                    "tmp/viprchk",
                ],
                check=True,
                capture_output=True,
            )
            verified = True
        w.writerow([n, 5, p.returncode, verified, p.stderr.decode().strip()])
