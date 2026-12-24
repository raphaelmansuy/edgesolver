"""Compare current Kortral with published objectives. See specs/12-published.md."""

import csv
import hashlib
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile
import openpyxl
from vendor import ROOT, check, unpack


def pin(path, expected):
    assert hashlib.sha256(path.read_bytes()).hexdigest() == expected


def jobs(work, writer):
    book = ROOT / "tmp/market-data/paper.xlsx"
    pin(book, "9f4024f18f11dc510b69e10ae4df02a46d6938225b70f9da153681c1f7252b0c")
    archive = ROOT / "tmp/vendor/jobshop.zip"
    pin(archive, "9fe3edcaa05ee14eb456210e88f846de172e0ae6d634f27795b5cb7aa3030e01")
    sheet = openpyxl.load_workbook(book, data_only=True, read_only=True).active
    results = {row[1]: row for row in sheet.values if row[1]}
    with zipfile.ZipFile(archive) as z:
        files = sorted(f for f in z.namelist() if f.endswith(".txt"))
        assert len(files) == 53
        for file in files:
            name = Path(file).stem
            row = results[name]
            data = z.read(file)
            assert row[4] == row[5]
            assert list(map(int, data.splitlines()[1].split()[:2])) == list(row[2:4])
            src = work / Path(file).name
            src.write_bytes(data)
            dest = work / (name + ".out")
            report = json.loads(
                subprocess.check_output(
                    [
                        ROOT / "target/release/examples/market",
                        work / "jobshop.hxm",
                        src,
                        "1",
                        "1",
                        dest,
                    ],
                    timeout=30,
                )
            )
            sol = report["solution"]
            check("jobshop", src.read_text(), dest.read_text(), sol)
            score = sol["objectives"][0]
            assert score >= row[5] and (sol["status"] != "Optimal" or score == row[5])
            writer.writerow(
                [
                    "jobshop",
                    name,
                    row[5],
                    row[20],
                    row[19],
                    score,
                    sol["status"],
                    round(report["elapsed"], 6),
                ]
            )
            sys.stdout.flush()


def clusters(work, writer):
    # EUROPT 2014, slide table on PDF page 18, k=2...10.
    rows = {
        "iris": (
            [
                152.348,
                78.8514,
                57.2285,
                46.4462,
                39.04,
                34.2982,
                29.9889,
                27.7861,
                25.834,
            ],
            [
                152.369,
                78.9412,
                57.3556,
                46.5363,
                41.7964,
                34.6489,
                30.3029,
                28.0667,
                26.0521,
            ],
        ),
        "ruspini": (
            [
                89337,
                51063.4,
                12881,
                10126.7,
                8575.41,
                7126.2,
                6149.64,
                5181.64,
                4446.28,
            ],
            [
                89337.9,
                51063.5,
                12881.1,
                10126.8,
                8670.86,
                7159.13,
                6158.26,
                5277.11,
                4856.98,
            ],
        ),
    }
    for name, (ref, ls) in rows.items():
        path = work / (name + ".dat")
        head, *lines = path.read_text().strip().splitlines()
        n, d = map(int, head.split())
        points = [list(map(float, row.split()[:d])) for row in lines]
        assert len(points) == n
        for k in range(2, 11):
            dest = work / f"{name}-{k}.out"
            sol = json.loads(
                subprocess.check_output(
                    [
                        ROOT / "target/release/kortral",
                        work / "kmeans.hxm",
                        f"inFileName={path}",
                        f"solFileName={dest}",
                        f"k={k}",
                        "hxSeed=0",
                        "--starts",
                        "12",
                    ],
                    timeout=30,
                )
            )
            total, count, *groups = dest.read_text().splitlines()
            groups = [list(map(int, row.split())) for row in groups]
            assert len(groups) == k == int(count) and all(groups)
            assert sorted(i for row in groups for i in row) == list(range(n))
            score = 0
            for row in groups:
                for values in zip(*(points[i] for i in row)):
                    avg = math.fsum(values) / len(row)
                    score += math.fsum((a - avg) ** 2 for a in values)
            assert (
                math.isclose(score, float(total))
                and math.isclose(score, sol["objectives"][0])
                and sol["violation"] == 0
            )
            writer.writerow(
                [
                    "kmeans",
                    f"{name}-{k}",
                    ref[k - 2],
                    ls[k - 2],
                    "",
                    round(score, 8),
                    sol["status"],
                    "",
                ]
            )


with tempfile.TemporaryDirectory() as folder:
    work = Path(folder)
    unpack(ROOT / "tmp/vendor", work)
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(
        "family instance reference published published_lb zz zz_status zz_solve_s".split()
    )
    clusters(work, writer)
    jobs(work, writer)
