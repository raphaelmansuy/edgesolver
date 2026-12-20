"""Replay every paired job shop, checking each witness outside the solve clock."""

import argparse
import csv
import hashlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

from vendor import ROOT, check, ints


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--threads", type=int, nargs="+", default=[1, 4])
    p.add_argument("--seconds", type=int, default=1)
    p.add_argument("--seed", type=int, default=1)
    p.add_argument(
        "--orders", type=Path, help="save verified machine orders to a new JSON file"
    )
    p.add_argument(
        "--only", nargs="+", help="run a focused subset of the pinned instances"
    )
    args = p.parse_args()
    orders = {}
    if args.orders and args.orders.exists():
        p.error("orders file already exists")
    archive = ROOT / "tmp/vendor/jobshop.zip"
    assert (
        hashlib.sha256(archive.read_bytes()).hexdigest()
        == "9fe3edcaa05ee14eb456210e88f846de172e0ae6d634f27795b5cb7aa3030e01"
    )
    with (ROOT / "specs/published/comparison.csv").open() as f:
        rows = [row for row in csv.DictReader(f) if row["family"] == "jobshop"]
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(
        "instance threads seed seconds optimum hexaly hexaly_lb prior prior_status makespan lower_bound status proof_nodes probes incremental_nodes starts setup_s solve_s learned_conflicts repairs".split()
    )
    with tempfile.TemporaryDirectory() as td, zipfile.ZipFile(archive) as z:
        root = Path(td)
        model = root / "jobshop.hxm"
        model.write_bytes(z.read("jobshop/jobshop.hxm"))
        assert len(rows) == 53 and {row["instance"] for row in rows} == {
            Path(name).stem for name in z.namelist() if name.endswith(".txt")
        }
        if args.only:
            assert set(args.only) <= {r["instance"] for r in rows}
            rows = [r for r in rows if r["instance"] in args.only]
        for workers in args.threads:
            for row in rows:
                name = row["instance"]
                data = root / (name + ".txt")
                data.write_bytes(z.read(f"jobshop/instances/{name}.txt"))
                out = root / f"{workers}-{name}.out"
                res = json.loads(
                    subprocess.check_output(
                        [
                            ROOT / "target/release/examples/market",
                            model,
                            data,
                            str(args.seed),
                            str(args.seconds),
                            out,
                            str(workers),
                        ],
                        timeout=args.seconds + 10,
                    )
                )
                s = res["solution"]
                output = out.read_text()
                check("jobshop", data.read_text(), output, s)
                for m, line in enumerate(output.splitlines()):
                    for k, j in enumerate(ints(line)):
                        assert s["decisions"][f"jobsOrder[{m}][{k}]"] == j
                opt = int(row["reference"])
                (cost,) = s["objectives"]
                lb = s["lower_bound"]
                assert s["method"] == "critical-path" and lb <= opt <= cost
                assert (s["status"] == "Optimal") == (lb == cost)
                assert s["starts"] <= 10000 and s["probes"] <= 250000000
                if args.orders:
                    orders.setdefault(str(workers), {})[name] = [
                        ints(line) for line in output.splitlines()
                    ]
                writer.writerow(
                    [
                        name,
                        workers,
                        args.seed,
                        args.seconds,
                        opt,
                        row["published"],
                        row["published_lb"],
                        int(float(row["zz"])),
                        row["zz_status"],
                        int(cost),
                        lb,
                        s["status"],
                        s["proof_nodes"],
                        s["probes"],
                        s["incremental_nodes"],
                        s["starts"],
                        round(res["setup"], 6),
                        round(res["elapsed"], 6),
                        s["learned_conflicts"],
                        s["repairs"],
                    ]
                )
                sys.stdout.flush()
    if args.orders:
        with args.orders.open("x") as f:
            json.dump(orders, f, separators=(",", ":"))
            f.write("\n")


if __name__ == "__main__":
    main()
