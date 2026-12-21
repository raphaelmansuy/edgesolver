"""Replay comparison categories, independent records and node budgets."""

import csv
import json
import math
import statistics
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "general"))
from summary import STRUCTURED, gap, pairs, reference, validate  # noqa: E402

BASE, FINAL = "budget", "edge63"
PRIMAL = {"gmu-35-40", "pg5_34", "neos-3083819-nubu"}


def read(label):
    with (HERE / (label + ".csv")).open() as f:
        return list(csv.DictReader(f))


def general(label):
    return [r for s in "01" for r in read(label + s) if r["instance"] not in STRUCTURED]


def lost(rows, build, peer):
    return set.union(
        *(
            set(pairs(rows, build, peer, s)[1])
            | {r["instance"] for r in rows if r[peer + s] and not r[build + s]}
            for s in ("", "_lb")
        )
    )


def jobs():
    for seed in "01":
        rows = read(FINAL + seed)
        names = lost(rows, FINAL, BASE) | set(bounds)
        for label in ("crown", "plan"):
            names.update(lost(read(label + seed), label, BASE))
        names.update(lost(read("serial" + seed), FINAL, BASE))
        # The pre-change cod105 binary exceeded the 90 second watchdog
        # before finishing two nodes. Use the exact certificate for both seeds.
        names.discard("cod105")
        for r in rows:
            if r["instance"] in names:
                n = max(1, int(r[BASE + "_nodes"]))
                yield r | {k + "_nodes": str(n) for k in (BASE, FINAL)}


def matched():
    sys.path.insert(0, str(HERE.parent / "capacity"))
    from matched import solve

    refs = reference()
    refs["k16x240b"] = json.loads((HERE.parent / "prices/witness.json").read_text())[
        "k16x240b"
    ]["minimum"]
    with ThreadPoolExecutor(2) as pool:
        for i, r in enumerate(
            pool.map(lambda row: solve(row, BASE, FINAL, references=refs), jobs())
        ):
            if not i:
                writer = csv.DictWriter(
                    sys.stdout, fieldnames=list(r), lineterminator="\n"
                )
                writer.writeheader()
            writer.writerow(r)
            sys.stdout.flush()


def compare(label, rows):
    for peer in (BASE, "highs", "scip"):
        print(
            label,
            peer,
            "objective",
            pairs(rows, label, peer, ""),
            "bound",
            pairs(rows, label, peer, "_lb"),
        )


def report():
    historical = general("../residual/isolated")
    hashes = {r["instance"]: r["sha256"] for r in read("../residual/isolated0")}
    old = {
        (r["instance"], r["seed"]): r
        for r in historical
        if pairs([r], "isolated", "scip", "_lb")[1]
    }
    assert len(old) == 10 and set(bounds) == PRIMAL | {k[0] for k in old}
    for label in ("crown", "plan", FINAL):
        for seed in "01":
            rows = read(label + seed)
            assert len(rows) == len(hashes) == 31
            assert {r["instance"]: r["sha256"] for r in rows} == hashes
            assert all(r["seed"] == seed and r["seconds"] == "2" for r in rows)
            assert not any(v.startswith("Rejected") for r in rows for v in r.values())
            validate(
                [{k.replace(BASE, "base"): v for k, v in r.items()} for r in rows],
                label,
            )
        compare(label, general(label))
    rows = general(FINAL)
    for peer in ("highs", "scip"):
        assert pairs(rows, FINAL, peer, "_lb")[0] == "44/12/0"
    for r in rows:
        key = r["instance"], r["seed"]
        if key in old:
            assert float(r[FINAL + "_lb"]) > float(old[key]["scip_lb"]), key
        if key[0] in PRIMAL:
            assert float(r[FINAL]) < float(r["highs"]), key
            print(key, r[FINAL], r["highs"])
        check_bound(r)
    for seed in "01":
        serial = read("serial" + seed)
        assert {r["instance"] for r in serial} == PRIMAL | {
            "mad",
            "binkar10_1",
        } and len(serial) == 5
        validate(
            [{k.replace(BASE, "base"): v for k, v in r.items()} for r in serial], FINAL
        )
        for r in serial:
            assert (
                r["sha256"] == hashes[r["instance"]]
                and r["seed"] == seed
                and r["seconds"] == "2"
            )
            check_bound(r)
            if r["instance"] in PRIMAL:
                assert float(r[FINAL]) < float(r["highs"])
        print("one worker", seed, pairs(serial, FINAL, BASE, ""))
    print("prior bound losses improved", len(old))
    solvers = (BASE, FINAL, "highs", "scip")
    common = [
        r
        for r in rows
        if all(
            r[k + s] and math.isfinite(float(r[k + s]))
            for k in solvers
            for s in ("", "_lb")
        )
    ]
    for k in solvers:
        print(
            k,
            "incumbents",
            sum(bool(r[k]) for r in rows),
            "median gap",
            len(common),
            statistics.median(gap(r, k) for r in common),
            "max seconds",
            max(float(r[k + "_s"]) for r in rows),
        )


def check_bound(r):
    if r["instance"] in bounds:
        v = bounds[r["instance"]]
        assert (
            r["sha256"] == v["sha256"] and float(r[FINAL + "_lb"]) <= v["lower"] + 1e-6
        ), (r["instance"], r[FINAL + "_lb"], v["lower"])


def verify():
    rows = read("matched")
    assert {(r["instance"], r["seed"], r["limit"]) for r in rows} == {
        (r["instance"], r["seed"], r[BASE + "_nodes"]) for r in jobs()
    }
    for r in rows:
        check_bound(r)
        for k in (BASE, FINAL):
            assert int(r[k + "_nodes"]) <= int(r["limit"])
            if r[k]:
                assert float(r[k + "_error"]) <= 1e-6
    print(
        "fixed nodes",
        len(rows),
        pairs(rows, FINAL, BASE, ""),
        pairs(rows, FINAL, BASE, "_lb"),
    )
    for k in (BASE, FINAL, "highs", "scip"):
        cases = [r for r in read("exact") if r["solver"] == k]
        assert len(cases) == len({r["sha256"] for r in cases}) == 120
        flags = [r["case"] for r in cases if r["consistent"] != "True"]
        if k in (BASE, FINAL):
            assert not flags and all(
                r["status"] == "Optimal"
                and float(r["violation"]) <= 1e-6
                and all(
                    abs(float(r[t]) - float(r["oracle"])) <= 1e-6
                    for t in ("objective", "bound")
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
    bounds = json.loads((HERE / "bounds.json").read_text())
    if "--matched" in sys.argv:
        matched()
    else:
        report()
        if "--panel" not in sys.argv:
            verify()
