"""Compare the Spec 22 portfolio with the frozen Spec 21 run and check root bounds."""

import argparse
import gzip
import json
import subprocess
import tempfile
from pathlib import Path
from concurrent.futures import ThreadPoolExecutor
from bottleneck import replay

from exchanges import ROOT, SEEDS, audit, inputs, ints, read_rows
from relaxation import certify, save, compare

PREVIOUS = ROOT / "specs/relaxation"


def selected(data):
    return {n for n, (j, m, _) in data.items() if j == m and 10 <= j <= 100}


def stages(binary, source, data, path):
    # Use the old schedules to validate the input to the public API.
    # The diagnostic bound search depends only on the input graph.
    names = selected(data)
    assert len(names) == 77
    table = []
    with (
        tempfile.TemporaryDirectory() as folder,
        gzip.open(PREVIOUS / "runs.jsonl.gz", "rt") as g,
    ):
        model, text, orders = (
            Path(folder) / n for n in ("model.hxm", "input", "orders")
        )
        model.write_bytes(source)
        for line in g:
            name, seed, out = json.loads(line)
            if seed != 1 or name not in names:
                continue
            names.remove(name)
            text.write_text(data[name][2])
            orders.write_text(
                json.dumps({"orders": [ints(x) for x in out.splitlines()]})
            )
            result = subprocess.run(
                [binary, model, text, orders, "0", "1", "0"],
                capture_output=True,
                check=True,
                text=True,
                timeout=120,
            )
            values = json.loads(result.stderr)
            assert (
                len(values) == 5
                and max(values) <= json.loads(result.stdout)["makespan"]
            )
            table.append([name, data[name][0], *values])
            if not names:
                break
    assert not names
    save(
        path / "stages.csv",
        "instance size static legacy sweep endpoints shaving",
        sorted(table),
    )


def focus(path, source, data, refs, binaries):
    # Fixed selection from the preceding study. Test both builds
    # without passing a schedule, bound or reference target.
    names = [
        r["instance"]
        for r in read_rows(PREVIOUS / "comparison.csv")
        if r["jobs"] == r["machines"]
        and int(r["proofs"]) < 3
        and 98 * min(int(r[f"ub{s}"]) for s in SEEDS)
        <= 100 * max(int(r[f"lb{s}"]) for s in SEEDS)
    ]
    assert len(names) == 6

    def run(task):
        name, version = task
        binary = binaries[version]
        with tempfile.TemporaryDirectory() as d:
            model, inp, dest = (Path(d) / s for s in ("jobshop.hxm", "input", "orders"))
            model.write_bytes(source)
            inp.write_text(data[name][2])
            result = json.loads(
                subprocess.check_output(
                    [binary, model, inp, "1", "15", dest, "4"], timeout=60
                )
            )
            return [name, version, result, dest.read_text()]

    tasks = [(name, v) for i, name in enumerate(names) for v in (i % 2, 1 - i % 2)]
    if binaries:
        with (path / "focus.jsonl").open("x") as f, ThreadPoolExecutor(3) as pool:
            for result in pool.map(run, tasks):
                print(json.dumps(result, separators=(",", ":")), file=f, flush=True)
    table = []
    with (path / "focus.jsonl").open() as f:
        for task, line in zip(tasks, f, strict=True):
            name, v, result, orders = json.loads(line)
            assert (name, v) == task
            lb, ub = result["lb"], result["ub"]
            assert replay(data[name], [ints(row) for row in orders.splitlines()]) == ub
            assert lb <= min(ub, refs[name][5]) and ub >= refs[name][4]
            assert result["status"] == ("Optimal" if lb == ub else "Feasible")
            table.append(
                [name, 21 + v, 1, 15, 4, lb, ub, result["status"], result["solve_s"]]
            )
    save(
        path / "focus.csv",
        "instance spec seed seconds workers lb ub status solve_s",
        table,
    )


def report(path, data, refs):
    rows = audit(path, data, refs, "runs")
    old = {(r["instance"], int(r["seed"])): r for r in read_rows(PREVIOUS / "runs.csv")}
    names = selected(data)
    stages = read_rows(path / "stages.csv")
    assert len(stages) == len(names)
    static = {r["instance"]: int(r["jobs"]) for r in read_rows(PREVIOUS / "bounds.csv")}
    for row in stages:
        name = row["instance"]
        names.remove(name)
        assert int(row["size"]) == data[name][0] and static[name] == int(row["static"])
        best = min(int(build[name, s]["ub"]) for build in (old, rows) for s in SEEDS)
        for field in ("legacy", "sweep", "endpoints", "shaving"):
            assert (
                static[name]
                <= int(row[field])
                <= min(best, refs[name][5], refs[name][20])
            ), (name, field)
    assert not names
    groups = {
        "square": {n for n, (j, m, _) in data.items() if j == m},
        "eligible": selected(data),
    }
    groups["other"] = set(data) - groups["eligible"]
    compare(path, data, refs, old, rows, PREVIOUS / "bounds.csv", groups)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--focus", nargs=2, type=Path, metavar=("OLD", "NEW"))
    mode.add_argument("--stages", type=Path)
    mode.add_argument("--certify", type=Path)
    args = parser.parse_args()
    source, data, refs = inputs(True)
    if args.focus:
        focus(args.directory, source, data, refs, args.focus)
    elif args.stages:
        args.directory.mkdir(parents=True, exist_ok=True)
        stages(args.stages, source, data, args.directory)
    elif args.certify:
        certify(args.certify, source, data, args.directory)
    else:
        report(args.directory, data, refs)
        if (args.directory / "focus.jsonl").exists():
            focus(args.directory, source, data, refs, None)
