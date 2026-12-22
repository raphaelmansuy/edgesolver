"""Recheck the three optima, all incumbents and the paired panel."""

from fractions import Fraction
import csv
import json
import math
import sys

import istanbul
import products
import rococo
import recheck74
import challenge
from budgets import LIMITS, MISSING
from trials import HERE, MODES, REFS, TARGETS, original, setup

sys.path.insert(0, str(HERE.parent / "assessment71"))
from replay import check, score  # noqa: E402

LABELS = ["edge", "base", "highs", "scip"]


def read(label):
    with (HERE / (label + ".csv")).open() as f:
        return list(csv.DictReader(f))


def main(pack):
    setup()
    exact = dict(
        zip(
            TARGETS,
            (istanbul.certify(), rococo.certify(), products.certify()),
            strict=True,
        )
    )
    archive = HERE / "points.json"
    points = {} if pack else json.loads(archive.read_bytes())
    used = set()
    rows = []
    for lab in LABELS:
        panel = read(lab)
        assert len(panel) == 2 * len(REFS)
        for r in panel:
            assert r["budget"] in ("2", "10") and r["solver"] == (
                "edge" if lab == "base" else lab
            )
            rows.append(dict(r, tag=lab, solver=lab))
    for b in ("2", "10"):
        print("panel", b)
        score([r for r in rows if r["budget"] == b], REFS, LABELS)
    shuffled = read("shuffle")
    assert sorted((r["instance"], r["layout"]) for r in shuffled) == sorted(
        (n, m) for n in TARGETS for m in MODES
    )
    for r in shuffled:
        assert r["budget"] == "2" and r["solver"] == "edge"
        rows.append(dict(r, tag=r["layout"]))
    tests = read("limits")
    assert sorted((r["instance"], r["budget"]) for r in tests) == sorted(
        (n, str(t)) for n in MISSING for t in LIMITS
    )
    for r in tests:
        assert r["solver"] == "edge"
        rows.append(dict(r, tag="limits"))
    repeats = read("alternating")
    assert [(r["instance"], r["build"], r["trial"]) for r in repeats] == [
        (n, label, str(i))
        for i, label in enumerate(recheck74.ORDER)
        for n in recheck74.NAMES
    ]
    for r in repeats:
        assert r["solver"] == "edge" and r["budget"] == "10"
        rows.append(dict(r, tag="check" + r["trial"]))
    for name, ref in REFS.items():
        group = [r for r in rows if r["instance"] == name]
        for r in group:
            assert r["seed"] == "0"
            if name in exact:
                if r["dual"]:
                    assert Fraction(r["dual"]) <= exact[name]
                if r["primal"]:
                    assert float(r["primal"]) >= float(exact[name]) - 1e-7
                if r["solver"] == "edge" and r["tag"] != "limits":
                    assert r["status"] == "Optimal"
                if r["status"].lower() == "optimal":
                    for metric in ("primal", "dual"):
                        assert abs(float(r[metric]) - float(exact[name])) <= 1e-7
        used.update(check(original(name), group, ref, points, pack, "circuits74"))
    fresh = read("new")
    assert sorted(r["instance"] for r in fresh) == sorted(challenge.NAMES)
    for r in fresh:
        n = r["instance"]
        opt = challenge.generate(n)
        assert Fraction(r["exact"]) == opt
        assert (
            r["status"] == "Optimal"
            and r["solver"] == "edge"
            and r["budget"] == "1"
            and r["seed"] == "0"
        )
        assert Fraction(r["dual"]) <= opt
        assert math.isclose(float(r["primal"]), float(opt), rel_tol=0, abs_tol=1e-10)
        used.update(
            check(
                challenge.path(n),
                [dict(r, tag="new")],
                float(opt),
                points,
                pack,
                "circuits74",
            )
        )
    assert used == points.keys()
    print(len(used), "assignments checked from", len(rows) + len(fresh), "calls")
    if pack:
        archive.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--pack" in sys.argv)
