"""Run and replay Da Col–Teppan shops. Use wide.py for the classical 242."""

import argparse
from concurrent.futures import ProcessPoolExecutor
import csv
import gzip
import json
from pathlib import Path
from statistics import mean
import subprocess
import sys
import tempfile

from bottleneck import inputs, replay
from vendor import ints
from wide import FIELDS, adapter, pair


def million(source, name, problem, seconds=2):
    j, m, raw = problem
    with tempfile.TemporaryDirectory() as d:
        path = Path(d)
        (path / "model.hxm").write_bytes(source)
        (path / "input.txt").write_text(raw)
        dest = path / "orders"
        r = json.loads(
            subprocess.check_output(
                [
                    adapter("industrial"),
                    path / "model.hxm",
                    path / "input.txt",
                    "1",
                    str(seconds),
                    dest,
                    "4",
                ],
                timeout=120,
            )
        )
        orders = list(map(ints, dest.read_text().splitlines()))
        row = [
            name,
            j,
            m,
            "after",
            seconds,
            4,
            1,
            *[r.get(k) for k in FIELDS[7:]],
            r["output_s"],
        ]
        return [(row, orders)]


def measure(path, source, problems, before, lanes):
    with (path / "scale.csv").open("x") as f, gzip.open(
        path / "scale.jsonl.gz", "xt", compresslevel=2
    ) as g:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(FIELDS + ["output_s"])

        def store(results):
            for row, orders in results:
                writer.writerow(row)
                print(
                    json.dumps([row[0], row[3], orders], separators=(",", ":")), file=g
                )
            f.flush()
            g.flush()

        with ProcessPoolExecutor(lanes) as pool:
            for results in pool.map(
                pair,
                (
                    (source, n, problems[n], before, i % 2, 1)
                    for i, n in enumerate(sorted(problems))
                    if problems[n][0] * problems[n][1] < 1_000_000
                ),
            ):
                store(results)
        # Limit memory pressure on million-operation runs.
        for name, (j, m, raw) in sorted(problems.items()):
            if j * m == 1_000_000:
                store(million(source, name, (j, m, raw)))


def audit(path, data, refs, join, final):
    rows = {}
    with (path / "scale.csv").open() as f, gzip.open(
        path / "scale.jsonl.gz", "rt"
    ) as g:
        for r, line in zip(csv.DictReader(f), g, strict=True):
            n, tag, orders = json.loads(line)
            assert n.startswith("lta") and (n, tag) == (r["instance"], r["build"])
            j, m, _ = data[n]
            assert (n, tag) not in rows
            assert [int(r[x]) for x in FIELDS[1:3] + FIELDS[4:7]] == [
                j,
                m,
                2 if j * m == 1_000_000 else 1,
                4,
                1,
            ]
            assert replay(data[n], orders) == int(r["ub"]), n
            if j * m == 100_000 and r["status"] == "Optimal":
                # A simple independently checkable lower bound for the
                # three capacity-tight witnesses in this experiment.
                loads = [0] * m
                lines = data[n][2].splitlines()
                for i in range(j):
                    for k, t in zip(
                        ints(lines[4 + j + i]), ints(lines[3 + i]), strict=True
                    ):
                        loads[k - 1] += t
                assert max(loads) <= int(r["ub"])
                if n in ("lta72", "lta75", "lta77"):
                    assert max(loads) == int(r["ub"])
            rows[n, tag] = r
    # The final policy changes the entire >=250,000 operation group.
    # Never select the better of the two runs per instance.
    if final:
        expected = {n for n, (j, m, _) in data.items() if j * m >= 250_000}
        with (path / "million-2.csv").open() as f, gzip.open(
            path / "million-2.jsonl.gz", "rt"
        ) as g:
            for r, line in zip(csv.DictReader(f), g, strict=True):
                n, orders = json.loads(line)
                expected.remove(n)
                assert (n, "after") == (r["instance"], r["build"])
                assert [int(r[x]) for x in FIELDS[1:3] + FIELDS[4:7]] == [
                    1000,
                    1000,
                    2,
                    4,
                    1,
                ]
                assert replay(data[n], orders) == int(r["ub"])
                rows[n, "after"] = r
            assert not expected
    with (path / "runs.csv").open() as f:
        for r in csv.DictReader(f):
            key = r["instance"], r["build"]
            assert key not in rows and not key[0].startswith("lta")
            rows[key] = r
    assert set(rows) == {
        (n, tag)
        for n, (j, m, _) in data.items()
        for tag in (["after"] if j * m == 1_000_000 else ["before", "after"])
    }
    for (n, _), r in rows.items():
        a, b = int(r["lb"]), int(r["ub"])
        assert 0 < int(r["probes"]) <= 250_000_000
        assert r["status"] == ("Optimal" if a == b else "Feasible")
        assert a <= min(b, refs[n][5], refs[n][20]) and b >= max(
            refs[n][4], refs[n][19]
        ), (n, a, b)
    w = csv.writer(sys.stdout, lineterminator="\n")
    if join:
        w.writerow(
            "instance published jobs machines before_lb before_ub after_lb after_ub hexaly14_lb hexaly14_ub hexaly14_seconds excess_hex14_pct".split()
        )
        for n in sorted(data):
            v = refs[n]
            old, new = rows.get((n, "before"), {}), rows[n, "after"]
            w.writerow(
                [
                    n,
                    *v[1:4],
                    old.get("lb"),
                    old.get("ub"),
                    new["lb"],
                    new["ub"],
                    v[19],
                    v[20],
                    v[24],
                    round(100 * (int(new["ub"]) / v[20] - 1), 5),
                ]
            )
        return
    groups = {}
    for n, (j, m, _) in sorted(data.items()):
        keys = ["all"]
        if j * m < 1_000_000:
            keys.append("paired")
        if n.startswith("lta"):
            keys.append(f"{j}x{m}")
            if j * m in [10000, 100000]:
                keys.append("large50")
                if min(j, m) >= 100:
                    keys.append("dense30")
        else:
            keys.append("classical")
        for k in keys:
            groups.setdefault(k, []).append(n)
    w.writerow(
        "group count build proofs setup_ms solve_ms mean_starts mean_probes shorter equal longer hexaly14_proofs vs_hex_shorter vs_hex_equal vs_hex_longer excess_hex14_pct".split()
    )
    for k, names in groups.items():
        for tag in ["before", "after"]:
            if any((n, tag) not in rows for n in names):
                continue
            sample = [rows[n, tag] for n in names]

            def avg(field, scale=1):
                return round(mean(float(r[field]) for r in sample) * scale, 3)

            def counts(ref):
                diff = [int(r["ub"]) - v for r, v in zip(sample, ref)]
                return [
                    sum(x < 0 for x in diff),
                    diff.count(0),
                    sum(x > 0 for x in diff),
                ]

            h = [refs[n][20] for n in names]
            paired = (
                counts([int(rows[n, "before"]["ub"]) for n in names])
                if all((n, "before") in rows for n in names)
                else [None] * 3
            )
            w.writerow(
                [
                    k,
                    len(names),
                    tag,
                    sum(r["status"] == "Optimal" for r in sample),
                    avg("setup_s", 1000),
                    avg("solve_s", 1000),
                    avg("starts"),
                    avg("probes"),
                    *paired,
                    sum(refs[n][19] == refs[n][20] for n in names),
                    *counts(h),
                    round(
                        mean(100 * (int(r["ub"]) / v - 1) for r, v in zip(sample, h)), 5
                    ),
                ]
            )


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("path", type=Path)
    p.add_argument("--lanes", type=int, default=3)
    p.add_argument("--before", type=Path)
    p.add_argument("--join", action="store_true")
    p.add_argument(
        "--final",
        action="store_true",
        help="use the complete second million-operation cohort",
    )
    args = p.parse_args()
    source, problems, ref = inputs(all_sizes=True)
    if args.before:
        measure(
            args.path,
            source,
            {k: v for k, v in problems.items() if k.startswith("lta")},
            args.before.resolve(),
            args.lanes,
        )
    audit(args.path, problems, ref, args.join, args.final)
