"""Check all original-space assignments, paired cohorts and independent lower bounds."""

import csv
import gzip
import json
import sys
from fractions import Fraction
from run79 import HERE, PANEL, FRESH, NEW, MISSES, jobs, source, setup
from replay import check, score
import bounds79 as bounds
import schedule


def main(pack, build):
    setup()
    archive = HERE / ("points.json.gz" if build == "edge" else "shipping.json.gz")
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    labels = ["edge", "base", "highs", "scip"]
    rows = []
    for file, builds in [(build, [build]), ("peers", labels[1:])]:
        panel = list(csv.DictReader((HERE / (file + ".csv")).open()))
        assert [
            (r["build"], r["instance"], int(r["seed"]), int(r["budget"]), r["layout"])
            for r in panel
        ] == list(jobs(builds))
        for r in panel:
            lab = r["build"]
            assert r["tag"] == lab + r["layout"] and r["solver"] == (
                "edge" if lab in ("base", "shipping") else lab
            )
            if not r["layout"]:
                del r["layout"]
            if (lab, r["instance"]) == ("base", "leo2"):
                assert (
                    r["status"] == "Error/"
                    and "CalledProcessError" in r["detail"]
                    and not r["primal"]
                    and not r["dual"]
                )
                print("Parent parser failure retained", r["instance"])
                r["status"] = "parse-failure"
            if (
                lab == "highs"
                and r["status"] == "Optimal"
                and abs(float(r["primal"]) - float(r["dual"])) > 1e-6
            ):
                assert abs(float(r["primal"]) - float(r["dual"])) <= 1e-4 * abs(
                    float(r["primal"])
                )
                print("HiGHS native gap stop", r["instance"], r["primal"], r["dual"])
                r["status"] = "gap-limit"
            rows.append(dict(r, solver="edge" if lab == build else lab))
    for names, budget in [
        (PANEL, 2),
        (FRESH, 2),
        ({n: v for n, v in NEW.items() if n != "leo2"}, 2),
        ({n: PANEL[n] for n in MISSES}, 10),
    ]:
        group = [
            r
            for r in rows
            if r["instance"] in names
            and r["seed"] == "0"
            and int(r["budget"]) == budget
            and "layout" not in r
        ]
        print("panel", len(names), budget, "seconds")
        score(group, names, labels)
        print(
            "wall within budget",
            [
                (
                    lab,
                    sum(
                        float(r["wall"]) <= budget for r in group if r["solver"] == lab
                    ),
                )
                for lab in labels
            ],
        )
    used = set()
    for n, v in PANEL.items():
        group = [r for r in rows if r["instance"] == n]
        used.update(check(source(n), group, v, points, pack, "transfer79"))
    assert points.keys() == used
    print(len(used), "assignments from", len(rows), "calls")
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    for n, b in [
        ("chromaticindex1024-7", bounds.coloring()),
        ("dws008-01", bounds.energy()),
        ("csched007", schedule.verify()),
    ]:
        group = [r for r in rows if r["instance"] == n and r["solver"] == "edge"]
        assert len(group) == 7 and all(
            r["primal"] and Fraction(r["dual"]) <= b for r in group
        )
        assert max(float(r["dual"]) for r in group) >= float(b) - 1e-6
        print(
            n,
            "primal,dual",
            [(round(float(r["primal"]), 6), round(float(r["dual"]), 6)) for r in group],
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--pack" in sys.argv, "shipping" if "--shipping" in sys.argv else "edge")
