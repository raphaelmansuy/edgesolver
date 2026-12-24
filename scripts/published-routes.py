"""Extract published checkpoints and run the distance-only Kortral model, seed 1."""

import csv
from pathlib import Path
import re
import sys
import tempfile
import market

with tempfile.TemporaryDirectory() as td:
    tmp = Path(td)
    market.prepare(tmp, False)
    replay = (
        Path(sys.argv[1])
        if len(sys.argv) > 1
        else market.ROOT / "specs/published/replay.csv"
    )
    records = list(csv.DictReader(replay.open()))
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(
        "instance,bks,hexaly_1s,zz_1s,hexaly_10s,zz_10s,hexaly_final,hexaly_bound,hexaly_duration_s,zz_1s_elapsed,zz_10s_elapsed,zz_10s_vehicles".split(
            ","
        )
    )
    for row in csv.DictReader((market.HERE / "references.csv").open()):
        if row["family"] != "cvrp":
            continue
        name = row["instance"]
        stem = Path(name).stem
        log = (market.ROOT / f"tmp/front-{stem}.hxl").read_text()
        assert "15.0.20260724" in log and "objectives = 1" in log

        def checkpoint(seconds):
            return int(
                re.search(r"\[\s*" + str(seconds) + r" sec,\s*\d+ itr\]:\s*(\d+)", log)[
                    1
                ]
            )

        final, bound = [
            int(re.search(r"\b" + key + r"\s*=\s*(\d+)", log)[1])
            for key in ("obj", "bounds")
        ]
        duration = int(re.search(r"iterations performed in (\d+) seconds", log)[1])
        one = next(r for r in records if r["instance"] == name and r["seed"] == "1")
        _, elapsed, status, score, _, vehicles, method = market.zz(
            tmp, "cvrp", tmp / name, 1, 10
        )
        assert status == "Feasible" and score >= float(row["reference"])
        writer.writerow(
            [
                stem,
                row["reference"],
                checkpoint(1),
                int(float(one["objective"])),
                checkpoint(10),
                int(score),
                final,
                bound,
                duration,
                float(one["solve_ms"]) / 1000,
                round(elapsed, 6),
                vehicles,
            ]
        )
        sys.stdout.flush()
