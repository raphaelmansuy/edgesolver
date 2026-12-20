"""Hold operation count fixed while changing the number of jobs per machine."""

import argparse
import csv
import os
import random
import shutil
from statistics import median
import subprocess
import sys
import tempfile
from pathlib import Path

from frontier import ROOT, shops


def shape(jobs, machines):
    rng = random.Random(7)
    rows = ["nb_jobs nb_machines", f"{jobs} {machines} 0 0 0 0", "Times"]
    for _ in range(jobs):
        rows.append(" ".join(str(rng.randint(1, 99)) for _ in range(machines)))
    rows.append("Machines")
    for _ in range(jobs):
        rows.append(" ".join(map(str, rng.sample(range(1, machines + 1), machines))))
    return "\n".join(rows) + "\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source", type=Path, default=ROOT)
    parser.add_argument(
        "--detail",
        action="store_true",
        help="report graph edges and one-pass process peak RSS",
    )
    args = parser.parse_args()
    script, _, _ = shops()
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow(
        "jobs machines operations nodes phase median_ms requests requested_bytes".split()
        + (["operands", "peak_bytes"] if args.detail else [])
    )
    with tempfile.TemporaryDirectory(dir=ROOT / "tmp") as d:
        work = Path(d)
        shutil.copytree(args.source / "src", work / "src")
        for f in ["Cargo.lock", "Cargo.toml"]:
            shutil.copy2(args.source / f, work / f)
        (work / "examples").mkdir()
        shutil.copy2(ROOT / "scripts/frontend.rs", work / "examples")
        if args.detail:
            # Instrument only this disposable build. Traverse the graph outside
            # the timed allocator windows. The same code works on both builds.
            model_rs = work / "src/model.rs"
            with model_rs.open("a") as f:
                f.write(
                    "\nimpl Model { pub fn operand_count(&self)->usize { self.nodes.iter().map(|n|n.args.len()).sum() } }\n"
                )
            driver = work / "examples/frontend.rs"
            driver.write_text(
                driver.read_text().replace(
                    "let nodes = script.model().node_count();",
                    'let nodes = format!("{},{}",script.model().node_count(),script.model().operand_count());',
                )
            )
        subprocess.run(
            [
                "cargo",
                "rustc",
                "--release",
                "--locked",
                "--offline",
                "--target-dir",
                work / "target",
                "--example",
                "frontend",
                "--",
                "--check-cfg=cfg(legacy)",
            ],
            cwd=work,
            check=True,
        )
        model = work / "jobshop.hxm"
        model.write_bytes(script)
        data = work / "input.txt"
        for j in (10, 20, 40, 50, 100, 200, 400):
            m = 2000 // j
            data.write_text(shape(j, m))
            passes = {}
            binary = work / "target/release/examples/frontend"
            prefix = [binary, model, data, "1"]
            if args.detail:
                # ru_maxrss belongs to this specific child. Never take a
                # cumulative maximum over previous shapes or the compiler.
                with subprocess.Popen(
                    [*prefix, "time", "0"], stdout=subprocess.DEVNULL
                ) as proc:
                    _, status, usage = os.wait4(proc.pid, 0)
                    proc.returncode = os.waitstatus_to_exitcode(status)
                    assert proc.returncode == 0
                rss = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
            for mode in ("time", "alloc"):
                result = subprocess.check_output(
                    [*prefix, mode, "3"],
                    text=True,
                    timeout=45,
                )
                passes[mode] = list(csv.reader(result.splitlines()))
            for entry in passes["alloc"]:
                _, nodes, *additional, phase, _, requests, size = entry
                times = [
                    int(r[-3])
                    for r in passes["time"]
                    if r[-4] == phase and int(r[0]) > 0
                ]
                assert len(times) == 3
                w.writerow(
                    [
                        j,
                        m,
                        j * m,
                        nodes,
                        phase,
                        round(median(times) / 1e6, 5),
                        requests,
                        size,
                        *additional,
                        *([rss] if args.detail else []),
                    ]
                )
            sys.stdout.flush()


if __name__ == "__main__":
    main()
