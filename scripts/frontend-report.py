"""Audit paired outputs and summarize frontend.py CSVs. Exclude timing trial zero."""

from collections import defaultdict
import csv
from pathlib import Path
from statistics import median
import sys

from frontend import CASES, STRESS

root = Path(sys.argv[1] if len(sys.argv) > 1 else "specs/frontend")
fields = ["prepare", "solve", "render", "json"]


def read(stem):
    with (root / (stem + ".csv")).open() as f:
        groups = defaultdict(list)
        for row in csv.DictReader(f):
            groups[(row["model"], row["instance"], int(row["limit"]))].append(row)
        return groups


writer = csv.writer(sys.stdout, lineterminator="\n")
writer.writerow(
    [
        "model",
        "instance",
        "limit",
        "objective",
        "before_ms",
        "after_ms",
        "ratio",
        "paired_min",
        "paired_max",
        *[
            f"{key}_{v}"
            for v in ("before", "after")
            for key in ["nodes", "calls", "bytes", *(f"{phase}_us" for phase in fields)]
        ],
    ]
)
for stem, cases in [("vendor", CASES), ("stress", STRESS)]:
    rows = read(stem)
    phases = read(stem + "-phases")
    assert set(rows) == set(phases) == set(cases)
    for key, group in rows.items():
        assert (
            len(
                {
                    tuple(
                        r[k]
                        for k in (
                            "status",
                            "objective",
                            "probes",
                            "decisions",
                            "json_sha256",
                            "file_sha256",
                        )
                    )
                    for r in group
                }
            )
            == 1
        )
        times = []
        details = []
        for v in ("before", "after"):
            pair = {
                int(row["trial"]): int(row["elapsed_ns"])
                for row in group
                if row["version"] == v
            }
            assert set(pair) == set(range(len(pair))) and len(pair) * 2 == len(group)
            times.append([pair[i] / 1e6 for i in range(1, len(pair))])
            data = [r for r in phases[key] if r["version"] == v]
            alloc = [r for r in data if r["mode"] == "alloc"]
            assert sorted(r["phase"] for r in alloc) == sorted(fields)
            assert len({r["nodes"] for r in data}) == 1
            details.extend(
                [
                    alloc[0]["nodes"],
                    sum(int(r["calls"]) for r in alloc),
                    sum(int(r["bytes"]) for r in alloc),
                ]
            )
            for phase in fields:
                sample = [
                    int(r["ns"])
                    for r in data
                    if r["phase"] == phase and r["trial"] != "0" and r["mode"] == "time"
                ]
                assert len(sample) == (len(pair) - 1 if stem == "vendor" else 0)
                details.append(round(median(sample) / 1000, 2) if sample else "")
        a, b = map(median, times)
        ratios = [x / y for x, y in zip(*times)]
        writer.writerow(
            [
                *key,
                group[0]["objective"],
                *[round(x, 3) for x in (a, b, a / b, min(ratios), max(ratios))],
                *details,
            ]
        )
