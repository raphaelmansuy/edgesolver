"""Replay all assignments, authenticate layouts and check the new bounds."""

import csv
from fractions import Fraction
import json
from statistics import median
import sys

from run76 import HERE, REFS, NAMES, MODES, setup, source
import lecture
import counts

from replay import check, score
from box import lower_bound
from proofs import model

sys.path.insert(0, str(HERE.parent / "circuits74"))
import istanbul  # noqa: E402
import products  # noqa: E402
import rococo  # noqa: E402

LABELS = ["edge", "base", "highs", "scip"]


def read(name):
    with (HERE / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def main(pack):
    setup()
    floor = counts.verify()
    assert floor == 45
    lecture_bound = lecture.verify()
    assert lecture_bound == 19
    ref = json.loads((HERE.parent / "assessment71/prices.json").read_text())["trento1"]
    trento = lower_bound(model("trento1").getLp(), ref)
    print("trento rational lower bound", float(trento))
    archive = HERE / "points.json"
    points = {} if pack else json.loads(archive.read_text())
    rows = []
    for lab in LABELS:
        panel = read(lab)
        assert [(r["instance"], r["budget"]) for r in panel] == [
            (n, b) for b in ["2", "10"] for n in REFS
        ]
        for r in panel:
            assert r["build"] == r["tag"] == lab and r["solver"] == (
                "edge" if lab == "base" else lab
            )
            rows.append(dict(r, solver=lab))
    for b in ("2", "10"):
        print("budget", b)
        score(
            [r for r in rows if r["budget"] == b],
            REFS,
            LABELS,
        )
    for label in ("base", "cache", "edge"):
        shuffled = read(label + "-order")
        assert [(r["instance"], r["layout"]) for r in shuffled] == [
            (n, m) for n in NAMES for m in MODES
        ]
        for r in shuffled:
            assert (
                r["solver"] == "edge"
                and r["build"] == label
                and r["tag"] == label + r["layout"]
                and r["budget"] == "2"
            )
        for name in NAMES:
            z = [
                float(r["primal"])
                for r in shuffled
                if r["instance"] == name and r["primal"]
            ]
            print(name, label, len(z), min(z), median(z), max(z))
        rows.extend(shuffled)
    direct = read("direct")
    assert [
        (r["instance"], r["budget"], r["tag"], r["build"], r["solver"]) for r in direct
    ] == [(NAMES[1], b, "direct", "direct", "edge") for b in ("2", "10")]
    rows.extend(direct)
    assert all(r["seed"] == "0" for r in rows)
    seeds = read("seeds")
    assert [(r["seed"], r["instance"], r["budget"], r["build"]) for r in seeds] == [
        (k, n, b, s)
        for k in ("1", "2")
        for n in NAMES
        for b in ("2", "10")
        for s in ("base", "edge", "highs", "scip")
    ]
    for r in seeds:
        assert r["tag"] == r["build"] and r["solver"] == (
            "edge" if r["build"] == "base" else r["build"]
        )
    rows.extend(seeds)
    exact = {
        "istanbul-no-cutoff": istanbul.certify(),
        "rococoC11-011100": rococo.certify(),
        "fastxgemm-n2r6s0t2": products.certify(),
    }
    used = set()
    for name, value in REFS.items():
        group = [r for r in rows if r["instance"] == name]
        for r in group:
            if name == NAMES[1] and r["solver"] in ("base", "edge") and r["dual"]:
                assert Fraction(r["dual"]) <= floor
            if r["build"] == "edge":
                assert r["primal"] and r["dual"]
                if name in exact:
                    assert (
                        r["status"] == "Optimal" and Fraction(r["dual"]) <= exact[name]
                    )
                    assert abs(float(r["primal"]) - float(exact[name])) <= 1e-7
                if name == "lectsched-5-obj":
                    assert Fraction(r["dual"]) <= lecture_bound
                if name == "trento1":
                    assert Fraction(r["dual"]) <= trento
                if name == "academictimetablesmall":
                    assert Fraction(r["dual"]) <= 0
        used.update(check(source(name), group, value, points, pack, "calendars76"))
    assert used == points.keys()
    print(len(used), "assignments checked from", len(rows), "calls")
    if pack:
        archive.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--pack" in sys.argv)
