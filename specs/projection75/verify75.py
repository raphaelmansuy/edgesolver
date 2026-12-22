"""Replay all assignments, authenticate layouts and check the new bounds."""

import csv
from fractions import Fraction
import json
from statistics import median
import sys

import lecture
from run75 import HERE, REFS, FOCUS, MODES, repeat_jobs, setup, source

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
            (n, b) for b in ["2", "10"] for n in [*REFS, "deleted"]
        ]
        for r in panel:
            assert r["build"] == r["tag"] == lab and r["solver"] == (
                "edge" if lab == "base" else lab
            )
            rows.append(dict(r, solver=lab))
    for b in ("2", "10"):
        print("budget", b)
        score(
            [r for r in rows if r["budget"] == b and r["instance"] != "deleted"],
            REFS,
            LABELS,
        )
    shuffled = read("shuffle")
    assert [(r["instance"], r["layout"]) for r in shuffled] == [
        (n, m) for n in FOCUS for m in MODES
    ]
    for r in shuffled:
        assert (
            r["solver"] == r["build"] == "edge"
            and r["budget"] == "2"
            and r["layout"] == r["tag"]
        )
    rows.extend(shuffled)
    repeats = read("repeat")
    assert [(r["build"], r["instance"], r["budget"], r["tag"]) for r in repeats] == [
        (tag, n, str(b), tag + t) for tag, _, n, b, _, t in repeat_jobs("", "")
    ]
    for b in ["2", "10"]:
        g = [r for r in repeats if r["budget"] == b]
        for lab in ("base", "edge"):
            z = [float(r["dual"]) for r in g if r["build"] == lab]
            print(b, lab, "bound min/median/max", min(z), median(z), max(z))
        gains = [
            float(next(r["dual"] for r in g if r["tag"] == "edge" + str(k)))
            - float(next(r["dual"] for r in g if r["tag"] == "base" + str(k)))
            for k in range(10)
        ]
        print("paired wins", sum(d > 0 for d in gains), "median gain", median(gains))
    rows.extend(repeats)
    short = read("short")
    for i, r in enumerate(short):
        assert (r["instance"], r["solver"], r["budget"], r["tag"]) == (
            "comp21-2idx",
            "edge",
            "2",
            r["build"] + str(i),
        )
    assert [r["build"] for r in short] == ["base", "edge", "edge", "base"] * 2
    rows.extend(short)
    exact = {
        "istanbul-no-cutoff": istanbul.certify(),
        "rococoC11-011100": rococo.certify(),
        "fastxgemm-n2r6s0t2": products.certify(),
    }
    used = set()
    for name, value in dict(REFS, deleted=REFS["trento1"]).items():
        group = [r for r in rows if r["instance"] == name]
        for r in group:
            assert r["seed"] == "0"
            if r["build"] == "edge":
                assert r["primal"] and r["dual"]
                if name in exact:
                    assert (
                        r["status"] == "Optimal" and Fraction(r["dual"]) <= exact[name]
                    )
                    assert abs(float(r["primal"]) - float(exact[name])) <= 1e-7
                if name == "lectsched-5-obj":
                    assert Fraction(r["dual"]) <= lecture_bound
                if name in ("trento1", "deleted"):
                    assert Fraction(r["dual"]) <= trento
                if name == "academictimetablesmall":
                    assert Fraction(r["dual"]) <= 0
        used.update(check(source(name), group, value, points, pack, "projection75"))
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
