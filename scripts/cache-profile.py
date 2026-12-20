"""Compare a preserved source snapshot with this checkout using one adapter."""

import argparse
import csv
import zipfile
import hashlib
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from vendor import ROOT, unpack

p = argparse.ArgumentParser()
p.add_argument("baseline", type=Path)
p.add_argument("--additional", action="store_true")
p.add_argument("--targets", action="store_true")
args = p.parse_args()
writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(
    "case,iterations,threads,version,mode,trial,setup_ns,solve_ns,probes,status,objective,requests,requested_bytes".split(
        ","
    )
)
with tempfile.TemporaryDirectory() as tmp:
    work = Path(tmp)
    unpack(ROOT / "tmp/vendor", work, False)
    old = work / "baseline"
    shutil.copytree(args.baseline / "src", old / "src")
    for file in ["Cargo.toml", "Cargo.lock"]:
        source = args.baseline / file
        if file == "Cargo.toml" and (args.baseline / "Cargo.toml.orig").exists():
            source = args.baseline / "Cargo.toml.orig"
        shutil.copy2(source, old / file)
    (old / "examples").mkdir()
    shutil.copy2(ROOT / "examples/profile.rs", old / "examples")
    for folder in (old, ROOT):
        subprocess.run(
            [
                "cargo",
                "build",
                "--offline",
                "--locked",
                "--release",
                "--example",
                "profile",
                "--target-dir",
                folder / "target",
            ],
            cwd=folder,
            check=True,
        )
    cases = [
        ("jobshop", "la01.txt", 100000),
        ("jobshop", "ft06.txt", 100000),
        ("knapsack", "kp_10000_1.in", 100000),
        ("knapsack", "kp_100000_1.in", 100000),
        ("cvrp", "A-n33-k5.vrp", 100000),
    ]
    if args.additional:
        cases = []
        from cache_inputs import files

        with zipfile.ZipFile(ROOT / "tmp/vendor/jobshop.zip") as z:
            for f, digest in files.items():
                if not f.endswith(".txt"):
                    continue
                raw = z.read("jobshop/instances/" + f)
                assert hashlib.sha256(raw).hexdigest() == digest
                (work / f).write_bytes(raw)
                cases.append(("jobshop", f, 100000))
    targets = {"la01.txt": 666, "la06.txt": 926, "la11.txt": 1222, "ft06.txt": 55}
    for case, f, it in cases:
        if args.targets and f not in targets:
            continue
        for version, folder, threads in [("previous", old, 1), ("current", ROOT, 1)] + (
            [("current", ROOT, 4)] if case == "cvrp" else []
        ):
            for mode, reps in [("timing", 5), ("allocation", 0)]:
                env = os.environ.copy()
                env.pop("PROFILE_ALLOC", None)
                env.pop("PROFILE_TARGET", None)
                if args.targets:
                    if mode == "allocation":
                        continue
                    env["PROFILE_TARGET"] = str(targets[f])
                if mode == "allocation":
                    env["PROFILE_ALLOC"] = "1"
                out = subprocess.check_output(
                    [
                        folder / "target/release/examples/profile",
                        work / (case + ".hxm"),
                        work / f,
                        str(it),
                        str(threads),
                        str(reps),
                    ],
                    text=True,
                    env=env,
                )
                for row in csv.reader(out.splitlines()):
                    if args.targets:
                        assert float(row[5]) == targets[f]
                    writer.writerow(
                        [
                            f,
                            it,
                            threads,
                            version,
                            "target" if args.targets else mode,
                            *row,
                        ]
                    )
                sys.stdout.flush()
