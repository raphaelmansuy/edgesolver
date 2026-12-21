"""Reconstruct previous losses and compare the two revisions and peers."""

import csv
import json
import math
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "joint"))
from audit import pairs, report, replay, validate  # noqa: E402

BASE = "edge64"
FIRST = "edge65"
NEW = "final65"
LOT = "tr12-30"


def read(name):
    with (HERE / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def key(r):
    return r["instance"], r["seed"]


previous = {key(r): r for s in "01" for r in read("../joint/edge64" + s)}
lost = {
    k: {i for i, r in previous.items() if pairs([r], BASE, k, "")[1]}
    for k in ("highs", "scip")
}
targets = {LOT} | {n for cases in lost.values() for n, _ in cases}


def work(extra=False):
    selected = {(name, seed) for name in targets for seed in "01"}
    if extra:
        selected = set()
        for s in "01":
            for r in read(NEW + s):
                if r["instance"] not in targets and any(
                    r[BASE + t] and (not r[NEW + t] or pairs([r], NEW, BASE, t)[1])
                    for t in ("", "_lb")
                ):
                    selected.add(key(r))
    for i in sorted(selected):
        r = previous[i]
        n = str(max(1, int(r[BASE + "_nodes"])))
        yield r | {k + "_nodes": n for k in (BASE, NEW)}


def verify(label, build, small, seconds="2"):
    records = [r for seed in "01" for r in read(label + seed)]
    assert len(records) == (14 if small else 62)
    run = {key(r): r for r in records}
    assert len(run) == len(records)
    assert set(run) == {i for i in previous if not small or i[0] in targets}
    for i, r in run.items():
        assert r["seconds"] == seconds and r["sha256"] == previous[i]["sha256"]
        assert not any(v.startswith("Rejected") for v in r.values())
        if i[0] == LOT:
            assert r[build + "_status"] == "Optimal"
            assert float(r[build]) == float(r[build + "_lb"]) == 130596
    validate(
        [{k.replace(BASE, "base"): v for k, v in r.items()} for r in records], build
    )
    print(label)
    report(records, BASE, build)
    for peer, old in lost.items():
        historical = [run[i] | {"archive": previous[i][peer]} for i in sorted(old)]
        score, loss = pairs(historical, build, "archive", "")
        print(peer, "prior losses", len(old), score, loss)
        if build == NEW:
            assert all(r[build] for r in historical) and not loss


def verify_work(extra=False):
    requested = list(work(extra))
    if not requested:
        return
    rows = read("extra" if extra else "matched")
    assert len(rows) == len(requested)
    for r, old in zip(rows, requested, strict=True):
        assert (
            key(r) == key(old)
            and r["sha256"] == old["sha256"]
            and r["limit"] == old[BASE + "_nodes"]
        )
        for k in (BASE, NEW):
            assert int(r[k + "_nodes"]) <= int(r["limit"])
            if r[k]:
                assert float(r[k + "_error"]) <= 1e-6
        if r["instance"] == LOT:
            assert float(r[NEW]) == float(r[NEW + "_lb"]) == 130596
    print(
        "fixed nodes",
        len(rows),
        pairs(rows, NEW, BASE, ""),
        pairs(rows, NEW, BASE, "_lb"),
    )


def check():
    assert len(previous) == 62 and [len(s) for s in lost.values()] == [9, 8]
    for label, build, small in (
        ("serial", FIRST, True),
        (FIRST, FIRST, False),
        ("recheck", NEW, True),
        (NEW, NEW, False),
    ):
        verify(label, build, small)
    verify("short", NEW, True, "1")
    verify_work()
    verify_work(True)
    points = json.loads((HERE / "points.json").read_text())
    assert set(points) == targets
    for label in ("short", "recheck", NEW):
        for seed in "01":
            for r in read(label + seed):
                if r["instance"] in points:
                    point = points[r["instance"]]
                    assert point["sha256"] == r["sha256"]
                    assert math.isclose(
                        float(r[NEW]), point["objective"], rel_tol=0, abs_tol=1e-6
                    )
    proof = json.loads((HERE / "lot-proof.json").read_text())
    assert (
        proof["sha256"] == points[LOT]["sha256"]
        and proof["objective"] == points[LOT]["objective"] == 130596
    )
    assert proof["states_below_objective"][-1] == 0
    for k in (BASE, NEW, "highs", "scip"):
        tests = [r for r in read("exact") if r["solver"] == k]
        assert len(tests) == len({r["sha256"] for r in tests}) == 120
        flags = [r["case"] for r in tests if r["consistent"] != "True"]
        print(k, "oracle flags", flags)
        if k in (BASE, NEW):
            assert not flags and all(
                r["status"] == "Optimal"
                and float(r["violation"]) <= 1e-6
                and all(
                    math.isclose(
                        float(r[f]), float(r["oracle"]), rel_tol=0, abs_tol=1e-6
                    )
                    for f in ("objective", "bound")
                )
                for r in tests
            )
    assert (
        "[1201500, 1201500]"
        in json.loads((HERE / "proof.json").read_text())["verification"]
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    if "--matched" in sys.argv or "--extra" in sys.argv:
        replay(work("--extra" in sys.argv), BASE, NEW)
    else:
        check()
