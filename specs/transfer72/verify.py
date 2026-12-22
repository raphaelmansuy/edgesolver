"""Replay every saved vector, input permutation and reference consistency check."""

import csv
import json
from pathlib import Path
from statistics import median
import sys

from trial import HERE, MODES, NAMES, original

sys.path.insert(0, str(HERE.parent / "assessment71"))
from replay import check, score  # noqa: E402

LABELS = ["edge", "base", "highs", "scip"]


def read(file):
    with (HERE / file).open() as f:
        return list(csv.DictReader(f))


def main(pack):
    file = HERE / "points.json"
    points = {} if pack else json.loads(file.read_bytes())
    used = set()
    count = 0
    for name, ref in NAMES.items():
        group = []
        for label in LABELS:
            rows = [r for r in read(label + ".csv") if r["instance"] == name]
            assert sorted(r["layout"] for r in rows) == sorted(MODES)
            for r in rows:
                assert r["seed"] == "0" and r["budget"] == "2" and r["solver"] == label
                r["tag"] = label + "-" + r["layout"]
            group.extend(rows)
            joint = [r for r in rows if r["layout"].startswith("joint")]
            for subset, lab in [(rows, "all"), (joint, "joint")]:
                print(
                    name,
                    label,
                    lab,
                    "points,optimal,median,max",
                    sum(bool(r["primal"]) for r in subset),
                    sum(r["status"].lower() == "optimal" for r in subset),
                    median(float(r["seconds"]) for r in subset),
                    max(float(r["seconds"]) for r in subset),
                )
        count += len(group)
        used.update(check(original(name), group, ref, points, pack, "transfer72"))
    refs = {r["instance"]: r["reference"] for r in read("../assessment71/panel.csv")}
    panel = []
    for label in LABELS:
        data = read("panel-" + label + ".csv")
        assert all(r["solver"] == label and r["budget"] in ["2", "10"] for r in data)
        panel.extend(dict(r, tag=label) for r in data)
    for budget in ["2", "10"]:
        print("panel", budget)
        score([r for r in panel if r["budget"] == budget], refs, LABELS)
    for label in ["deadline", "p1", "p2", "p3", "p4", "p5"]:
        data = read("panel-" + label + ".csv")
        assert [r["budget"] for r in data] == ["2", "10"]
        assert all(r["solver"] == label and r["instance"] == "trento1" for r in data)
        panel.extend(dict(r, solver="edge", tag=label) for r in data)
    for name, ref in refs.items():
        rows = [r for r in panel if r["instance"] == name]
        used.update(
            check(
                Path("tmp/71") / (name + ".mps"), rows, ref, points, pack, "transfer72"
            )
        )
    assert used == points.keys()
    print(len(used), "assignments from", count + len(panel), "runs")
    if pack:
        file.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--pack" in sys.argv)
