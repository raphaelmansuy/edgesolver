"""Paired CLI and allocation benchmarks. Run with the preserved source tree."""

import argparse
import csv
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from time import perf_counter_ns
import zipfile

from cache_inputs import files
from vendor import ROOT, check, unpack

# Extend the compatibility corpus without changing the historical cases.
MORE = {
    ("jobshop", "la11.txt"): files["la11.txt"],
    (
        "tsp",
        "rbg443.atsp",
    ): "f4ccd0adbb36f2a495601458fff0005856fa4c618aa68ff09b9913cc26f081cc",
    (
        "qap",
        "tai50a.dat",
    ): "3ff7b0cc5cbc28d0cafbc37fea4ac61d490db81bb20453757fad557ec468bf9c",
}
CASES = [
    ("knapsack", "kp_10000_1.in", 100000),
    ("knapsack", "kp_100000_1.in", 100000),
    ("tsp", "rbg443.atsp", 1000),
    ("tsp", "rbg443.atsp", 100000),
    ("qap", "tai50a.dat", 10000),
    ("qap", "esc32a.dat", 100000),
    ("jobshop", "la01.txt", 100000),
    ("jobshop", "la11.txt", 100000),
    ("flowshop", "tai20_5.txt", 100000),
    ("facility_location", "pmed1.in", 100000),
    ("kmeans", "iris.dat", 100000),
    ("cvrp", "A-n32-k5.vrp", 100000),
]
STRESS = [("cumulative", "kp_100000_1.in", 100000), ("rate_card", "", 100000)]


def digest(data):
    return hashlib.sha256(data).hexdigest()


def verify(name, data, result, text):
    if name == "rate_card":
        assert result["status"] == "Optimal" and result["violation"] == 0
        bill = 0
        for i in range(12000):
            mb = (7919 * i + 137) % 2000000
            bill += 4000 + next(
                price
                for bound, price in zip(
                    [100000, 500000, 1000000, 1500000, 1999999],
                    [6000, 10000, 18000, 32000, 48000],
                )
                if mb <= bound
            )
        fixed = 12000 * 30000
        bit = int(bill < fixed)
        assert result["decisions"] == {"metered": bit}
        assert result["objectives"] == [min(bill, fixed)]
        assert text == f"{bit} {min(bill, fixed)}\n"
        return
    if name in ["knapsack", "cumulative"]:
        n, *items, cap = map(int, data.split())
        prefix = "take" if name == "cumulative" else "x"
        x = result["decisions"]
        assert len(x) == n and set(x.values()) <= {0, 1}
        picked = [i for i in range(n) if x[f"{prefix}[{i}]"]]
        if name == "cumulative":
            mass = value = 0
            rows = ["order weight revenue"]
            for i in picked:
                mass += items[i]
                value += items[n + i]
                rows.append(f"{i} {mass} {value}")
            assert text == "\n".join(rows) + "\n" and mass <= cap
            text = f"{value}\n" + " ".join(map(str, picked))
            name = "knapsack"
        assert picked == list(map(int, text.splitlines()[1].split()))
    check(name, data, text, result)


def build(src, dst, legacy, profile):
    (dst / "examples").mkdir(parents=True)
    shutil.copytree(src / "src", dst / "src")
    for f in ["Cargo.toml", "Cargo.lock"]:
        shutil.copy2(src / f, dst / f)
    signature = hashlib.sha256()
    for f in sorted(
        [dst / "Cargo.toml", dst / "Cargo.lock", *(dst / "src").rglob("*.rs")]
    ):
        signature.update(
            f.relative_to(dst).as_posix().encode() + b"\0" + f.read_bytes()
        )
    print(dst.name, signature.hexdigest(), flush=True)
    flags = ["--release", "--offline", "--locked", "--target-dir", dst / "target"]
    subprocess.run(
        ["cargo", "build", *flags, "--bin", "edgesolver"], cwd=dst, check=True
    )
    if profile:
        shutil.copy2(ROOT / "scripts/frontend.rs", dst / "examples")
        subprocess.run(
            [
                "cargo",
                "rustc",
                *flags,
                "--example",
                "frontend",
                "--",
                "--check-cfg=cfg(legacy)",
                *(["--cfg", "legacy"] if legacy else []),
            ],
            cwd=dst,
            check=True,
        )
    return dst / "target/release"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("baseline", type=Path)
    parser.add_argument("directory", type=Path)
    parser.add_argument(
        "--after", type=Path, default=ROOT, help="source of the frontend under test"
    )
    parser.add_argument("--trials", type=int, default=7)
    parser.add_argument("--stress", action="store_true")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--cli-only", action="store_true")
    mode.add_argument("--phases-only", action="store_true")
    args = parser.parse_args()
    if args.trials < 1:
        parser.error("expected positive trial count")
    args.directory.mkdir(parents=True, exist_ok=True)
    stem = "stress" if args.stress else "vendor"
    with (
        tempfile.TemporaryDirectory() as td,
        open(
            os.devnull if args.phases_only else args.directory / f"{stem}.csv", "w"
        ) as out,
    ):
        work = Path(td)
        archives = ROOT / "tmp/vendor"
        unpack(archives, work)
        for (family, file), expected in MORE.items():
            with zipfile.ZipFile(archives / (family + ".zip")) as z:
                raw = z.read(f"{family}/instances/{file}")
                assert digest(raw) == expected
                (work / file).write_bytes(raw)
        bins = {
            v: build(path, work / v, v == "before", not args.cli_only)
            for v, path in [("before", args.baseline), ("after", args.after)]
        }
        rows = csv.writer(out, lineterminator="\n")
        rows.writerow(
            "model instance limit version trial elapsed_ns status objective probes decisions json_bytes file_bytes json_sha256 file_sha256".split()
        )
        cases = STRESS if args.stress else CASES
        for name, file, cap in [] if args.phases_only else cases:
            print(name, file, cap, flush=True)
            model = (ROOT / "examples" if args.stress else work) / (name + ".hxm")
            options = [
                model,
                f"hxIterationLimit={cap}",
                "hxTimeLimit=3600",
                "hxSeed=0",
                "hxNbThreads=1",
            ]
            if file:
                options.append(f"inFileName={work / file}")
            if name == "kmeans":
                options.append("k=3")
            if name == "jobshop":
                key = "outFileName"
            else:
                key = "solFileName"
            expected = None
            data = (work / file).read_text() if file else ""
            for trial in range(args.trials + 1):
                for version in list(bins) if trial % 2 == 0 else list(reversed(bins)):
                    dest = work / f"{name}-{file}-{cap}-{trial}-{version}.sol"
                    cmd = [bins[version] / "edgesolver", *options, f"{key}={dest}"]
                    t = perf_counter_ns()
                    process = subprocess.run(
                        cmd, capture_output=True, timeout=120, check=True
                    )
                    elapsed = perf_counter_ns() - t
                    raw = process.stdout
                    solution = dest.read_bytes()
                    result = json.loads(raw)
                    assert result["probes"] <= cap
                    # A path printed by the model varies with the create-new destination.
                    item = (
                        raw,
                        solution,
                        process.stderr.replace(os.fsencode(dest), b"<path>"),
                    )
                    if expected is None:
                        verify(name, data, result, solution.decode())
                        expected = item
                    assert item == expected, (name, file, cap, trial, version)
                    rows.writerow(
                        [
                            name,
                            file,
                            cap,
                            version,
                            trial,
                            elapsed,
                            result["status"],
                            " ".join(map(str, result["objectives"])),
                            result["probes"],
                            len(result["decisions"]),
                            len(raw),
                            len(solution),
                            digest(raw),
                            digest(solution),
                        ]
                    )
                    out.flush()
        if args.cli_only:
            return
        with (args.directory / f"{stem}-phases.csv").open("w") as phases:
            writer = csv.writer(phases, lineterminator="\n")
            writer.writerow(
                "model instance limit version mode trial nodes phase ns calls bytes".split()
            )
            for name, file, cap in cases:
                model = (ROOT / "examples" if args.stress else work) / (name + ".hxm")
                for version, folder in bins.items():
                    for mode in ["alloc"] if args.stress else ["time", "alloc"]:
                        cmd = [
                            folder / "examples/frontend",
                            model,
                            work / file if file else "-",
                            str(cap),
                            mode,
                            str(args.trials),
                        ]
                        output = subprocess.check_output(cmd, text=True, timeout=150)
                        for row in csv.reader(output.splitlines()):
                            writer.writerow([name, file, cap, version, mode, *row])
                        phases.flush()


if __name__ == "__main__":
    main()
