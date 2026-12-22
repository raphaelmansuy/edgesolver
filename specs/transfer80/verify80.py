"""Check all original-space assignments, paired cohorts and independent lower bounds."""

import csv
import gzip
import json
import sys
from fractions import Fraction
from run80 import HERE, PANEL, NEW, TARGETS, jobs, source, setup
from replay import check, score
import bounds80 as bounds


def main(pack):
    build = "edge"
    setup()
    archive = HERE / "points.json.gz"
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
                "edge" if lab == "base" else lab
            )
            if not r["layout"]:
                del r["layout"]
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
        (NEW, 2),
        ({n: PANEL[n] for n in TARGETS}, 2),
        ({n: PANEL[n] for n in TARGETS}, 10),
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
        used.update(check(source(n), group, v, points, pack, "transfer80"))
    assert points.keys() == used
    print(len(used), "assignments from", len(rows), "calls")
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    for name, b in bounds.verify().items():
        g = [r for r in rows if r["instance"] == name and r["solver"] == "edge"]
        assert len(g) == 7 and all(r["primal"] and Fraction(r["dual"]) <= b for r in g)
        if name != bounds.PRODUCTION:
            assert all(r["status"] == "Optimal" and float(r["primal"]) == b for r in g)
        print(
            name,
            "primal,dual",
            [(round(float(r["primal"]), 5), round(float(r["dual"]), 5)) for r in g],
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--pack" in sys.argv)
