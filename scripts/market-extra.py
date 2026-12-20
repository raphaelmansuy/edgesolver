"""Optional HGS and routing diagnostic passes."""

import argparse
import csv
import hashlib
import subprocess
import sys
import tempfile
from pathlib import Path
from time import perf_counter

import market
from market import ROOT, INPUTS, check, prepare, ints


def build_hgs(fetch):
    archive = ROOT / "tmp/market-data/hgs-2.tar.gz"
    market.fetch_file(
        archive,
        "https://codeload.github.com/vidalt/HGS-CVRP/tar.gz/refs/tags/v2.0.0",
        fetch,
    )
    assert (
        hashlib.sha256(archive.read_bytes()).hexdigest()
        == "9f099d2813dfb6d2ccdeaf7f91475d70341e884e155f974916b56b887a68090a"
    )
    folder = ROOT / "tmp/market-data"
    subprocess.run(
        ["tar", "-xzf", archive, "-C", folder, "HGS-CVRP-2.0.0/Program"], check=True
    )
    cpp = sorted((folder / "HGS-CVRP-2.0.0/Program").glob("*.cpp"))
    exe = folder / "hgs"
    subprocess.run(
        ["clang++", "-std=c++17", "-O3", "-DNDEBUG", *cpp, "-o", exe], check=True
    )
    return exe


def hgs(exe, work, path, seed, seconds):
    out = work / f"{path.stem}-{seed}.sol"
    n = int(
        next(
            line.split(":")[1]
            for line in path.read_text().splitlines()
            if line.startswith("DIMENSION")
        )
    )
    start = perf_counter()
    subprocess.run(
        [
            exe,
            path,
            out,
            "-t",
            str(seconds),
            "-seed",
            str(seed),
            "-veh",
            str(n - 1),
            "-log",
            "0",
            "-round",
            "1",
        ],
        check=True,
        timeout=seconds + 10,
        stdout=sys.stderr,
    )
    elapsed = perf_counter() - start
    *routes, total = out.read_text().strip().splitlines()
    score = int(total.split()[1])
    ids = [[i + 1 for i in ints(row.split(":")[1])] for row in routes]
    text = f"{len(ids)} {score}\n" + "\n".join(" ".join(map(str, r)) for r in ids)
    check(
        "cvrp",
        path.read_text(),
        text,
        dict(
            decisions={}, status="Feasible", violation=0, objectives=[len(ids), score]
        ),
    )
    return None, elapsed, "Feasible", score, None, len(ids), "HGS"


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--fetch", action="store_true")
    p.add_argument("--build-hgs", action="store_true")
    p.add_argument(
        "--adapter", type=Path, help="isolated diagnostic Rust benchmark adapter"
    )
    p.add_argument("--seconds", type=int, default=1)
    p.add_argument("--seeds", type=int, default=3)
    p.add_argument("--only")
    args = p.parse_args()
    engine = "ZZ-distance" if args.adapter else "HGS"
    if args.adapter:
        market.ADAPTER = args.adapter
    elif args.build_hgs:
        exe = build_hgs(args.fetch)
    else:
        exe = ROOT / "tmp/market-data/hgs"
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(
        "family,instance,engine,seed,limit_s,setup_ms,solve_ms,status,objective,bound,vehicles,method".split(
            ","
        )
    )
    with tempfile.TemporaryDirectory() as folder:
        work = Path(folder)
        prepare(work, args.fetch)
        for member in INPUTS["X"]:
            if args.only and args.only != member:
                continue
            for seed in range(1, args.seeds + 1):
                if args.adapter:
                    result = market.zz(work, "cvrp", work / member, seed, args.seconds)
                else:
                    result = hgs(exe, work, work / member, seed, args.seconds)
                setup, elapsed, *metrics = result
                writer.writerow(
                    [
                        "cvrp",
                        member,
                        engine,
                        seed,
                        args.seconds,
                        round(setup * 1000, 5) if setup else "",
                        round(elapsed * 1000, 5),
                        *metrics,
                    ]
                )
                sys.stdout.flush()


if __name__ == "__main__":
    main()
