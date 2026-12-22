"""Replay all assignments, authenticate layouts and check the new bounds."""

import csv
from fractions import Fraction
import json
from statistics import median
import sys

from run77 import HERE, REFS, NAMES, LABELS, jobs, setup, source
import bounds
import control77

sys.path.insert(0, str(HERE.parent / "calendars76"))
import lecture  # noqa: E402
import counts  # noqa: E402

from replay import check, score  # noqa: E402
from box import lower_bound  # noqa: E402
from proofs import model  # noqa: E402

sys.path.insert(0, str(HERE.parent / "circuits74"))
import istanbul  # noqa: E402
import products  # noqa: E402
import rococo  # noqa: E402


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
    for label in LABELS:
        panel = read(label)
        assert [
            (r["instance"], int(r["seed"]), int(r["budget"]), r["layout"])
            for r in panel
        ] == list(jobs(label))
        for r in panel:
            assert r["build"] == label and r["tag"] == label + r["layout"]
            assert r["solver"] == ("edge" if label == "base" else label)
            if not r["layout"]:
                del r["layout"]
            rows.append(dict(r, solver=label))
    for b in ("2", "10"):
        print("budget", b)
        score(
            [
                r
                for r in rows
                if r["seed"] == "0" and r["budget"] == b and "layout" not in r
            ],
            REFS,
            LABELS,
        )
        for name in NAMES:
            for lab in LABELS:
                group = [
                    r
                    for r in rows
                    if r["instance"] == name
                    and r["budget"] == b
                    and r["build"] == lab
                    and "layout" not in r
                ]
                print(b, name, lab, [(r["primal"], r["dual"]) for r in group])
    for name in NAMES:
        shuffled = [r for r in rows if r["instance"] == name and "layout" in r]
        print(name, "shuffled primal and dual ranges")
        for key in ("primal", "dual"):
            vals = [float(r[key]) for r in shuffled]
            print(key, min(vals), median(vals), max(vals))
    strict = read("strict")
    assert [(r["instance"], r["seed"]) for r in strict] == [
        (n, str(k)) for n in NAMES for k in range(3)
    ]
    for r in strict:
        assert (
            r["tag"] == "strict"
            and r["solver"] == r["build"] == "edge"
            and r["budget"] == "2"
        )
        assert float(r["seconds"]) <= 2 or r["status"] == "timeout"
    print("strict deadlines met", sum(bool(r["primal"]) for r in strict))
    rows.extend(strict)
    network = bounds.tree()
    timetable = bounds.patterns()
    assert network == 754 and timetable == 274
    exact = {
        "istanbul-no-cutoff": istanbul.certify(),
        "rococoC11-011100": rococo.certify(),
        "fastxgemm-n2r6s0t2": products.certify(),
    }
    exact[NAMES[0]] = network
    used = set()
    for name, value in REFS.items():
        group = [r for r in rows if r["instance"] == name]
        for r in group:
            if name == "comp21-2idx" and r["solver"] in ("base", "edge") and r["dual"]:
                assert Fraction(r["dual"]) <= floor
            if r["build"] == "edge":
                if r["tag"] == "strict" and r["status"] == "timeout":
                    assert not r["primal"] and not r["dual"]
                    continue
                assert r["primal"] and r["dual"]
                if name == NAMES[1]:
                    assert Fraction(r["dual"]) <= timetable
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
        used.update(check(source(name), group, value, points, pack, "assignment77"))
    print(
        len(used),
        "assignments checked from",
        len(rows),
        "development and robustness calls",
    )
    other, calls = control77.replay(points, pack)
    assert used.isdisjoint(other)
    used.update(other)
    assert used == points.keys()
    print(len(used), "assignments checked from", len(rows) + calls, "calls")
    if pack:
        archive.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--pack" in sys.argv)
