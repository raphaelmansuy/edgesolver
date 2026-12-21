"""Audit recorded scores, including missing points and intermediate builds."""

import csv
import json
import math
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "joint"))
from audit import pairs, replay, validate  # noqa: E402

BASE = "final65"
NEW = "priced66"
FINAL = "swap66"


def read(name):
    with (HERE / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def both(name):
    return read(name + "0") + read(name + "1")


def key(r):
    return r["instance"], r["seed"]


def extra(panel, build):
    for r in both(panel):
        if any(
            r[BASE + t] and (not r[build + t] or pairs([r], build, BASE, t)[1])
            for t in ("", "_lb")
        ):
            yield r


def check():
    ref = {
        "markshare2": 1,
        "assign1-5-8": 212,
        "neos5": 15,
        "timtab1": 764772,
        "ns1208400": 2,
    }
    points = json.loads((HERE / "points.json").read_text())
    assert set(points) == ref.keys()
    witnesses = json.loads((HERE / "repeat.json").read_text())
    old = {key(r): r["sha256"] for r in both("../covers/final65")}
    assert len(old) == 62
    fresh = {n for n in points if n != "ns1208400"}
    assert not fresh.intersection(n for n, _ in old)
    competitors = ("highs", "scip")
    records = {}
    for label, build in [
        ("before", BASE),
        ("edge66", "edge66"),
        ("final66", "final66"),
        (NEW, NEW),
        ("panel", NEW),
        ("short", NEW),
        ("check1", FINAL),
        ("check2", FINAL),
        ("all", FINAL),
    ]:
        rows = both(label)
        if label in ("panel", "all"):
            expected = old
        else:
            names = set(fresh)
            if label in ("edge66", "final66", NEW):
                rows += both("ns" + label)
                names.add("ns1208400")
            expected = {(n, s): points[n]["sha256"] for n in names for s in "01"}
        assert (
            len(rows) == len(expected)
            and {key(r): r["sha256"] for r in rows} == expected
        )
        for r in rows:
            assert r["seconds"] == (
                "1" if label in ("short", "check1") else "2"
            ) and not any(str(v).startswith("Rejected") for v in r.values())
            n = r["instance"]
            if n in ref:
                for k in (build, BASE, *competitors):
                    if r[k]:
                        assert (
                            float(r[k]) >= ref[n] - 1e-5
                            and float(r[k + "_error"]) <= 1e-6
                        )
                    if r[k + "_lb"]:
                        assert float(r[k + "_lb"]) <= ref[n] + 1e-5
            if build == FINAL and n in ref and label != "check1":
                name = n + "-" + r["seed"] if n == "timtab1" else n
                assert r["sha256"] == witnesses[name]["sha256"]
                assert abs(float(r[build]) - witnesses[name]["objective"]) < 1e-6
            if build in (NEW, FINAL) and label != "short":
                assert r[build] and math.isfinite(float(r[build + "_lb"]))
                if n == "ns1208400":
                    assert (
                        r[build + "_status"] == "Optimal"
                        and float(r[build]) == float(r[build + "_lb"]) == 2
                    )
        if label != "before":
            validate(
                [{k.replace(BASE, "base"): v for k, v in r.items()} for r in rows],
                build,
            )
        dataset = [
            r for r in rows if label in ("panel", "all") or r["instance"] in fresh
        ]
        records[label] = {key(r): r for r in dataset}
        print(
            label,
            "points",
            sum(bool(r[build]) for r in dataset),
            "max time",
            max(float(r[build + "_s"]) for r in dataset),
        )
        for p in competitors:
            results = [pairs(dataset, build, p, t) for t in ("", "_lb")]
            print(p, results)
            if build in (NEW, FINAL) and label != "short":
                assert all(not loss for _, loss in results)
    # Keep each stronger historical peer endpoint in play after tuning.
    for p in competitors:
        for field, fn in [("", min), ("_lb", max)]:
            for i, r in records["check2"].items():
                target = fn(
                    float(records[label][i][p + field])
                    for label in ("before", "edge66", "final66", NEW, "check2")
                    if records[label][i][p + field]
                )
                assert not pairs(
                    [r | {"strong" + field: str(target)}], FINAL, "strong", field
                )[1]
    for t in "12":
        for r in both("swap" + t):
            assert r["seconds"] == t and r["sha256"] == points["assign1-5-8"]["sha256"]
            assert float(r[FINAL]) == 212 and float(r[FINAL + "_lb"]) == 210
            assert float(r[FINAL + "_error"]) <= 1e-6
    for panel, build, matched, exact in (
        ("panel", NEW, "matched", "exact"),
        ("all", FINAL, "repeat_nodes", "oracle"),
    ):
        audit_work(panel, build, matched, exact, competitors)
    assert (
        "[1201500, 1201500]"
        in json.loads((HERE / "proof.json").read_text())["verification"]
    )


def audit_work(panel, build, matched, exact, competitors):
    fixes = read(matched)
    assert len(fixes) == len(list(extra(panel, build)))
    for a, b in zip(fixes, extra(panel, build), strict=True):
        assert key(a) == key(b) and a["sha256"] == b["sha256"]
        assert int(a["limit"]) == min(int(b[k + "_nodes"]) for k in (BASE, build))
        for k in (BASE, build):
            assert (
                int(a[k + "_nodes"]) <= int(a["limit"])
                and float(a[k + "_error"]) <= 1e-6
            )
        for t in ("", "_lb"):
            assert math.isclose(
                float(a[BASE + t]), float(a[build + t]), rel_tol=1e-6, abs_tol=1e-6
            )
    print("matched work", list(map(key, fixes)))
    for k in (BASE, build, *competitors):
        tests = [r for r in read(exact) if r["solver"] == k]
        assert len(tests) == len({r["sha256"] for r in tests}) == 120
        flags = [r["case"] for r in tests if r["consistent"] != "True"]
        print(k, "oracle flags", flags)
        if k in (BASE, build):
            assert not flags and all(
                r["status"] == "Optimal"
                and float(r["violation"]) <= 1e-6
                and abs(float(r["bound"]) - float(r["oracle"])) <= 1e-6
                for r in tests
            )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    if "--matched" in sys.argv:
        replay(extra("panel", NEW), BASE, NEW)
    elif "--repeat" in sys.argv:
        replay(extra("all", FINAL), BASE, FINAL)
    else:
        check()
