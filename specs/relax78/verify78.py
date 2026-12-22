"""Verify paired evidence and all original-space points."""

import csv
import json
from fractions import Fraction
from statistics import median
import sys
from run78 import HERE, LABELS, TARGETS, ALL, FRESH, CONTROLS, REFS, jobs, setup, source
from replay import check, score
import median as facility
import truss


def main(pack):
    setup()
    archive = HERE / "points.json"
    points = {} if pack else json.loads(archive.read_text())
    rows = []
    for lab in LABELS:
        panel = list(csv.DictReader((HERE / (lab + ".csv")).open()))
        assert [
            (r["instance"], int(r["seed"]), int(r["budget"]), r["layout"])
            for r in panel
        ] == list(jobs(lab))
        for r in panel:
            assert r["build"] == lab and r["tag"] == lab + r["layout"]
            assert r["solver"] == ("edge" if lab == "base" else lab)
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
            rows.append(dict(r, solver=lab))
    for names in [CONTROLS, REFS, FRESH, ALL]:
        print("panel", len(names))
        score(
            [
                r
                for r in rows
                if r["seed"] == "0"
                and r["budget"] == "2"
                and "layout" not in r
                and r["instance"] in names
            ],
            names,
            LABELS,
        )
    for lab in LABELS:
        g = [
            r
            for r in rows
            if r["solver"] == lab
            and r["budget"] == "2"
            and r["seed"] == "0"
            and "layout" not in r
        ]
        print(lab, "full calls within 2 seconds", sum(float(r["wall"]) <= 2 for r in g))
    used = set()
    for name, v in ALL.items():
        group = [r for r in rows if r["instance"] == name]
        used.update(check(source(name), group, v, points, pack, "relax78"))
    assert points.keys() == used
    print(len(used), "checked assignments from", len(rows), "calls")
    if pack:
        archive.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )
    work = list(csv.DictReader((HERE / "work.csv").open()))
    for name, limit in [("csched007", 96), ("dws008-01", 208)]:
        group = [r for r in work if r["instance"] == name]
        assert [r["build"] for r in group] == list("pccp")
        assert all(int(r["limit"]) == int(r["nodes"]) == limit for r in group)
        assert (
            len({(r["lp_iters"], r["fj_moves"], r["status"], r["dual"]) for r in group})
            == 1
        )
    assert len(work) == 8
    limits = [
        truss.verify(),
        facility.verify(points[f"relax78-edge-{TARGETS[1]}-2-0-edge"]),
    ]
    for name, limit in zip(TARGETS, limits):
        group = [r for r in rows if r["instance"] == name and r["solver"] == "edge"]
        assert all(
            r["status"] == "Optimal" and Fraction(r["dual"]) <= limit for r in group
        )
        for key in ("seconds", "wall"):
            times = [float(r[key]) for r in group]
            print(name, key, len(times), min(times), median(times), max(times))
    truss.witness(points[f"relax78-edge-{TARGETS[0]}-2-0-edge"], limits[0])


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--pack" in sys.argv)
