"""Reproduce the stage bounds, check the two short proofs and replay Spec 21."""

import argparse
import csv
import gzip
import io
import json
import subprocess
import tempfile
from itertools import product
from pathlib import Path
from statistics import mean

from exchanges import ROOT, SEEDS, audit, inputs, ints, read_rows


def save(path, header, rows):
    out = io.StringIO()
    writer = csv.writer(out, lineterminator="\n")
    writer.writerow(header.split())
    writer.writerows(rows)
    if path.exists():
        assert path.read_text() == out.getvalue(), path
    else:
        path.write_text(out.getvalue())
    print(path, len(rows), "verified")


def stages(binary, source, data, path):
    table = []
    with tempfile.TemporaryDirectory() as folder:
        model, text = (Path(folder) / f for f in ("jobshop.hxm", "input"))
        model.write_bytes(source)
        for name, (_, _, problem) in sorted(data.items()):
            text.write_text(problem)
            result = subprocess.run(
                [binary, model, text, "1", "0", Path(folder) / name, "1"],
                check=True,
                capture_output=True,
                text=True,
                timeout=120,
            )
            tag, load, machine, jobs = result.stderr.split()
            assert tag == "bounds" and int(load) <= int(machine) <= int(jobs)
            table.append([name, load, machine, jobs])
    save(path / "bounds.csv", "instance load machine jobs", table)


def witnesses(data, rows, path):
    # Each selected machine occurs exactly once per job. The two jobs
    # visit the selected machines in the same order. Dropping the rest
    # leaves at most four orientations, all checked directly.
    proof = []
    for name, ids, machines in [
        ("lta23", (9, 7), (276,)),
        ("lta29", (4, 2), (145, 99)),
    ]:
        j, m, text = data[name]
        cap = min(int(rows[name, seed]["ub"]) for seed in SEEDS) - 1
        lines = text.splitlines()
        windows = []
        slack = []
        for job in ids:
            t = 0
            w = {}
            for p, k in zip(
                ints(lines[2 + job]), ints(lines[3 + j + job]), strict=True
            ):
                w[k] = (t, t + p)
                t += p
            assert len(w) == m and list(machines) == [k for k in w if k in machines]
            windows.append(w)
            slack.append(cap - t)
            for k in machines:
                proof.append([name, cap, job, t, cap - t, k, *w[k]])
        for order in product([0, 1], repeat=len(machines)):
            delay = [0, 0]
            for k, u in zip(machines, order, strict=True):
                v = 1 - u
                delay[v] = max(delay[v], windows[u][k][1] + delay[u] - windows[v][k][0])
            assert any(delay[i] > slack[i] for i in range(2)), (name, order)
    save(
        path / "proofs.csv",
        "instance cap job work slack machine earliest_start earliest_finish",
        proof,
    )


def certify(binary, source, data, path):
    """Round-trip the archived seed-1 orders through the public API."""
    checks = []
    rows = {r["instance"]: r for r in read_rows(path / "runs.csv") if r["seed"] == "1"}
    names = {"lta23", "lta29"} | {f"lta{i}" for i in range(41, 51)}
    with (
        tempfile.TemporaryDirectory() as folder,
        gzip.open(path / "runs.jsonl.gz", "rt") as orders,
    ):
        model, text, solution = (
            Path(folder) / f for f in ("jobshop.hxm", "input", "solution.json")
        )
        model.write_bytes(source)
        for line in orders:
            name, seed, out = json.loads(line)
            if seed != 1 or name not in names:
                continue
            names.remove(name)
            text.write_text(data[name][2])
            solution.write_text(
                json.dumps({"orders": [ints(row) for row in out.splitlines()]})
            )
            result = json.loads(
                subprocess.check_output(
                    [binary, model, text, solution, "10", "1", "0"], timeout=30
                )
            )
            row = rows[name]
            assert result["makespan"] == int(row["ub"])
            assert int(row["lb"]) <= result["lower_bound"] <= result["makespan"]
            assert (result["status"] == "Optimal") == (
                result["makespan"] == result["lower_bound"]
            )
            checks.append(
                [
                    name,
                    seed,
                    result["makespan"],
                    result["lower_bound"],
                    result["status"],
                    result["nodes"],
                ]
            )
            if not names:
                break
    assert not names
    save(
        path / "certificates.csv",
        "instance seed makespan lower_bound status nodes",
        checks,
    )


def report(path, data, refs):
    old = {
        (r["instance"], int(r["seed"])): r
        for r in read_rows(ROOT / "specs/exchanges/runs.csv")
    }
    rows = audit(path, data, refs, "runs")
    compare(path, data, refs, old, rows, path / "bounds.csv", {})


def compare(path, data, refs, old, rows, bounds_path, extra_groups):
    assert len(old) == len(rows) == 996 and old.keys() == rows.keys()
    bounds = {
        r["instance"]: tuple(int(r[k]) for k in ("load", "machine", "jobs"))
        for r in read_rows(bounds_path)
    }
    assert bounds.keys() == data.keys()
    vendor = {
        r["instance"]: int(r["vendor_hex16"])
        for r in read_rows(ROOT / "specs/dense/vendor.csv")
        if r["instance"] != "mean"
    }
    assert len(vendor) == 10
    assert {
        r["instance"]: r["published"]
        for r in read_rows(ROOT / "specs/dense/vendor.csv")
        if r["instance"] != "mean"
    } == {n: refs[n][1] for n in vendor}
    witnesses(data, rows, path)
    table = []
    for n in sorted(data):
        keys = [(n, s) for s in SEEDS]
        old_and_new = [build[k] for build in (old, rows) for k in keys]
        load, mach, job = bounds[n]
        lo = [int(r["lb"]) for r in old_and_new]
        hi = [int(r["ub"]) for r in old_and_new]
        assert load <= mach <= job <= min(lo[3:]) and max(lo) <= min(hi), n
        assert all(
            old[k][f] == rows[k][f]
            for k in keys
            for f in ("jobs", "machines", "seconds", "workers")
        )
        table.append(
            [
                n,
                refs[n][1],
                *data[n][:2],
                load,
                mach,
                job,
                *lo,
                *hi,
                *[
                    sum(build[k]["status"] == "Optimal" for k in keys)
                    for build in (old, rows)
                ],
                refs[n][19],
                refs[n][20],
                vendor.get(n, ""),
            ]
        )
    save(
        path / "comparison.csv",
        "instance published jobs machines load machine_bound job_bound old_lb1 old_lb17 old_lb43 lb1 lb17 lb43 old_ub1 old_ub17 old_ub43 ub1 ub17 ub43 old_proofs proofs hexaly14_lb hexaly14 hexaly16",
        table,
    )

    def avg(values):
        return round(mean(values), 6)

    groups = {
        "all": set(data),
        "classical": {n for n in data if not n.startswith("lta")},
        "lta": {n for n in data if n.startswith("lta")},
    }
    groups.update(extra_groups)
    for n, (j, m, _) in data.items():
        groups.setdefault(f"{j}x{m}", set()).add(n)
    summary = []
    for group, names in groups.items():
        for seed in ("all", *SEEDS):
            keys = [(n, s) for n in sorted(names) for s in SEEDS if seed in ("all", s)]
            line = [
                group,
                seed,
                len(keys),
                sum(refs[n][19] == refs[n][20] for n in names),
            ]
            for build in (old, rows):
                proved = [n for n, s in keys if build[n, s]["status"] == "Optimal"]
                line.extend(
                    [
                        len(proved),
                        len(set(proved)),
                        sum(proved.count(n) == len(keys) // len(names) for n in names),
                        *[
                            avg(float(build[k][field]) for k in keys)
                            for field in ("lb", "ub", "wall_s")
                        ],
                        avg(
                            100 * (1 - int(build[k]["lb"]) / int(build[k]["ub"]))
                            for k in keys
                        ),
                    ]
                )
            for field, sign in [("lb", 1), ("ub", -1)]:
                delta = [
                    sign * (int(rows[k][field]) - int(old[k][field])) for k in keys
                ]
                line.extend(
                    [
                        sum(v > 0 for v in delta),
                        delta.count(0),
                        sum(v < 0 for v in delta),
                    ]
                )
            line.extend(
                [
                    avg(
                        100 * (int(rows[k]["ub"]) / int(old[k]["ub"]) - 1) for k in keys
                    ),
                    avg(
                        100 * (int(rows[n, s]["ub"]) / refs[n][20] - 1) for n, s in keys
                    ),
                    avg(100 * (int(rows[n, s]["ub"]) / vendor[n] - 1) for n, s in keys)
                    if names == vendor.keys()
                    else "",
                ]
            )
            summary.append(line)
    save(
        path / "summary.csv",
        "group seed runs hexaly14_proved_instances old_proofs old_any old_all old_lb old_ub old_wall_s old_gap_pct proofs any all lb ub wall_s gap_pct stronger same_lb weaker shorter same_ub longer vs_old_pct vs_hex14_pct vs_hex16_pct",
        summary,
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument(
        "--bounds", type=Path, help="industrial binary with bounds.patch"
    )
    parser.add_argument("--certify", type=Path, help="certify example binary")
    args = parser.parse_args()
    source, data, refs = inputs(True)
    if args.certify:
        certify(args.certify, source, data, args.directory)
    elif args.bounds:
        args.directory.mkdir(parents=True, exist_ok=True)
        stages(args.bounds, source, data, args.directory)
    else:
        report(args.directory, data, refs)
