"""Verify recorded endpoints. Use --matched to rerun the fixed-work comparisons."""

import csv
import json
import math
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "general"))
from summary import pairs, reference, validate  # noqa: E402

BASE = "edge63"
NEW = "edge64"
TARGETS = {"binkar10_1", "mad", "tr12-30"}


def read(label):
    with (HERE / (label + ".csv")).open() as f:
        return list(csv.DictReader(f))


def losses(rows):
    return {
        r["instance"]
        for r in rows
        for s in ("", "_lb")
        if r[BASE + s] and (not r[NEW + s] or pairs([r], NEW, BASE, s)[1])
    }


def jobs():
    for seed in "01":
        rows = read(NEW + seed)
        names = TARGETS | losses(rows)
        for r in rows:
            if r["instance"] in names:
                n = str(max(1, int(r[BASE + "_nodes"])))
                yield r | {k + "_nodes": n for k in (BASE, NEW)}


def replay(rows, base, new):
    sys.path.insert(0, str(HERE.parent / "capacity"))
    from matched import solve

    refs = reference()
    refs["k16x240b"] = json.loads((HERE.parent / "prices/witness.json").read_text())[
        "k16x240b"
    ]["minimum"]
    with ThreadPoolExecutor(2) as pool:
        for i, r in enumerate(
            pool.map(lambda row: solve(row, base, new, references=refs), rows)
        ):
            if not i:
                out = csv.DictWriter(
                    sys.stdout, fieldnames=list(r), lineterminator="\n"
                )
                out.writeheader()
            out.writerow(r)
            sys.stdout.flush()


def report(rows, base=BASE, new=NEW):
    for k in (base, "highs", "scip"):
        print(k, "primal", pairs(rows, new, k, ""), "dual", pairs(rows, new, k, "_lb"))
    for k in (base, new, "highs", "scip"):
        print(
            k,
            sum(bool(r[k]) for r in rows),
            "points, max elapsed",
            max(float(r[k + "_s"]) for r in rows),
        )


def check():
    points = json.loads((HERE / "points.json").read_text())
    independent = json.loads((HERE / "independent.json").read_text())
    panel = []
    serial = []
    short = []
    hashes = {r["instance"]: r["sha256"] for r in read("../closure/edge630")}
    assert len(hashes) == 31 and set(points) == TARGETS
    for seed in "01":
        for name, group in (
            (NEW, panel),
            ("serial", serial),
            ("short", short),
            ("before", []),
        ):
            rows = read(name + seed)
            keys = hashes.keys() if name == NEW else TARGETS
            assert len(rows) == len(keys) and {r["instance"] for r in rows} == keys
            assert all(
                r["seconds"] == ("1" if name == "short" else "2")
                and r["seed"] == seed
                and hashes[r["instance"]] == r["sha256"]
                for r in rows
            )
            assert not any(v.startswith("Rejected") for r in rows for v in r.values())
            validate(
                [{k.replace(BASE, "base"): v for k, v in r.items()} for r in rows],
                NEW if name != "before" else "base",
            )
            group.extend(rows)
    for r in serial + panel + short:
        case = r["instance"]
        if case not in TARGETS:
            continue
        p = points[case]
        assert p["sha256"] == r["sha256"]
        if case != "tr12-30" or r["seconds"] == "2":
            assert math.isclose(float(r[NEW]), p["objective"], rel_tol=0, abs_tol=1e-9)
        assert float(r[NEW]) < float(r[BASE])
        if case in independent:
            assert r["sha256"] == independent[case]["sha256"]
            assert float(r[NEW + "_lb"]) <= independent[case]["highs"]["lower"] + 1e-6
        if case == "tr12-30":
            assert (
                max(float(r[k + "_lb"]) for k in ("highs", "scip", BASE))
                < float(r[NEW + "_lb"])
                <= independent[case]["scip"]["lower"]
            )
    print("short")
    report(short)
    print("serial")
    report(serial)
    print("panel")
    report(panel)
    print("timed losses", sorted(losses(panel)))
    rows = read("matched")
    assert {(r["instance"], r["seed"], r["limit"]) for r in rows} == {
        (r["instance"], r["seed"], r[BASE + "_nodes"]) for r in jobs()
    }
    assert not losses(rows)
    for r in rows:
        if r["instance"] in TARGETS:
            assert float(r[NEW]) < float(r[BASE])
            if r["instance"] == "tr12-30":
                assert (
                    float(r[BASE + "_lb"])
                    < float(r[NEW + "_lb"])
                    <= independent["tr12-30"]["highs"]["lower"]
                )
        assert r["sha256"] == hashes[r["instance"]]
        for k in (BASE, NEW):
            assert int(r[k + "_nodes"]) <= int(r["limit"])
            if r[k]:
                assert float(r[k + "_error"]) <= 1e-6
    print(
        "matched", len(rows), pairs(rows, NEW, BASE, ""), pairs(rows, NEW, BASE, "_lb")
    )
    for k in (BASE, NEW, "highs", "scip"):
        cases = [r for r in read("exact") if r["solver"] == k]
        assert len(cases) == len({r["sha256"] for r in cases}) == 120
        flags = [r["case"] for r in cases if r["consistent"] != "True"]
        if k in (BASE, NEW):
            assert not flags and all(
                r["status"] == "Optimal"
                and float(r["violation"]) <= 1e-6
                and all(
                    abs(float(r[q]) - float(r["oracle"])) <= 1e-6
                    for q in ("objective", "bound")
                )
                for r in cases
            )
        print(k, "oracle flags", flags)
    assert (
        "[1201500, 1201500]"
        in json.loads((HERE / "proof.json").read_text())["verification"]
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    if "--matched" in sys.argv:
        replay(jobs(), BASE, NEW)
    else:
        check()
