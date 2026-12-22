"""Replay vectors, reference comparisons, matrix controls and three dual witnesses."""

import csv
from fractions import Fraction
import json
from pathlib import Path
import sys

from compare_paths import HERE
from permute import MODES, SOURCES, setup
from replay import check, score
from proofs import bounds
from repeat_paths import NAME, ORDER


def read(name):
    with (HERE / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def main(pack):
    setup()
    archive = HERE / "points.json"
    points = {} if pack else json.loads(archive.read_text())
    used = set()
    refs = {r["instance"]: r["reference"] for r in read("../assessment71/panel")}
    models = set(refs) | {"deleted"}
    ablations = {
        "dag": {"tbfp-network"},
        "projection": set(SOURCES),
        "cooled": {"trento1", "deleted"},
    }
    rows = []
    for tag in ["base", "highs", "scip", "edge", "final", *ablations]:
        data = read(tag)
        names = ablations.get(tag, models)
        assert len(data) == 2 * len(names)
        assert {(r["instance"], r["budget"]) for r in data} == {
            (n, b) for n in names for b in ("2", "10")
        }
        for r in data:
            assert r["solver"] == tag and r["seed"] == "0"
            rows.append(
                dict(
                    r,
                    tag=tag,
                    solver=tag if tag in ["base", "highs", "scip"] else "edge",
                )
            )
    for b in ("2", "10"):
        print("panel", b)
        score(
            [
                r
                for r in rows
                if r["instance"] in refs
                and r["budget"] == b
                and r["tag"] in ("final", "base", "highs", "scip")
            ],
            refs,
            ["edge", "base", "highs", "scip"],
        )
    extra = read("repeat")
    assert len(extra) == len(ORDER)
    for i, r in enumerate(extra):
        assert (
            r["instance"] == NAME
            and r["budget"] == "10"
            and r["solver"] == f"repeat{i}"
            and r["seed"] == "0"
        )
        rows.append(dict(r, tag=r["solver"], solver="edge"))
    shuffled = read("shuffled")
    assert len(shuffled) == len(MODES) * len(SOURCES)
    assert {(r["instance"], r["layout"]) for r in shuffled} == {
        (n, m) for n in SOURCES for m in MODES
    }
    for r in shuffled:
        assert r["seed"] == "0" and r["budget"] == "2" and r["solver"] == "edge"
        rows.append(dict(r, tag=r["layout"]))
    witnesses = bounds()
    for name in sorted(models):
        group = [r for r in rows if r["instance"] == name]
        source = SOURCES.get(name, Path("tmp/71") / (name + ".mps"))
        ref = refs["trento1" if name == "deleted" else name]
        used.update(check(source, group, ref, points, pack, "paths73"))
        if name in witnesses:
            for r in group:
                if r["solver"] == "edge":
                    assert Fraction(r["dual"]) <= witnesses[name], r
                if r["tag"] == "final" or "layout" in r:
                    assert r["primal"]
                    print(name, r["budget"], r["tag"], r["primal"], r["dual"])
    assert used == points.keys()
    print(len(used), "assignments checked from", len(rows), "runs")
    if pack:
        archive.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--pack" in sys.argv)
