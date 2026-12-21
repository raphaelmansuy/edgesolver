"""Audit pinned timed panels and replay work limits without wall deadlines."""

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

BASE, NEW, FINAL = "forest", "isolated", "budget"
TARGETS = {"gmu-35-40", "pg5_34", "neos-3083819-nubu", "ran14x18-disj-8"}


def read(name):
    with (HERE / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def losses(rows):
    return set.union(
        *(
            set(pairs(rows, NEW, BASE, s)[1])
            | {r["instance"] for r in rows if r[BASE + s] and not r[NEW + s]}
            for s in ("", "_lb")
        )
    )


def jobs():
    for seed in "01":
        panel = read(NEW + seed)
        work = losses(panel) | TARGETS
        for r in panel:
            if r["instance"] in work:
                limits = {max(1, int(r[BASE + "_nodes"]))}
                if r["instance"] == "ran14x18-disj-8" and seed == "0":
                    limits.update((71, 75))
                for n in sorted(limits):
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


def report():
    hashes = {r["instance"]: r["sha256"] for r in read("../prices/forest0")}
    refs = reference()
    solvers = (BASE, NEW, "highs", "scip")
    for path in sorted(HERE.glob("*[01].csv")):
        rows = read(path.stem)
        label = path.stem[:-1]
        if label == "warm":
            label = FINAL
        if label in ("residual", NEW):
            assert len(rows) == len(hashes) == len({r["instance"] for r in rows})
        for r in rows:
            assert (
                r["sha256"] == hashes[r["instance"]]
                and r["seed"] == path.stem[-1]
                and r["seconds"] == "2"
            )
            assert not any(v.startswith("Rejected") for v in r.values())
        validate(
            [{k.replace(BASE, "base"): v for k, v in r.items()} for r in rows], label
        )
    rows = [
        r for seed in "01" for r in read(NEW + seed) if r["instance"] not in STRUCTURED
    ]
    common = [
        r
        for r in rows
        if r["instance"] in refs
        and all(
            r[k + s] and math.isfinite(float(r[k + s]))
            for k in solvers
            for s in ("", "_lb")
        )
    ]
    both = {r["instance"] for r in common if r["seed"] == "0"} & {
        r["instance"] for r in common if r["seed"] == "1"
    }
    common = [r for r in common if r["instance"] in both]
    for peer in solvers:
        print(
            peer,
            "incumbents",
            sum(bool(r[peer]) for r in rows),
            "median gap",
            len(common),
            statistics.median(gap(r, peer) for r in common),
            "max wall",
            max(float(r[peer + "_s"]) for r in rows),
        )
        if peer != NEW:
            print(
                "objective",
                pairs(rows, NEW, peer, ""),
                "dual",
                pairs(rows, NEW, peer, "_lb"),
            )
    for k in (BASE, NEW):
        shortfall = [
            100
            * max(0.0, float(r["highs_lb"]) - float(r[k + "_lb"]))
            / max(1.0, abs(refs[r["instance"]]))
            for r in rows
            if r["instance"] in refs
            and all(
                r[p + "_lb"] and math.isfinite(float(r[p + "_lb"]))
                for p in (BASE, NEW, "highs")
            )
        ]
        print(k, "positive shortfall", len(shortfall), statistics.mean(shortfall))
    for seed in "01":
        print(seed, sorted(losses(read(NEW + seed))))
    return hashes


def check(hashes):
    bounds = json.loads((HERE / "bounds.json").read_text())
    assert bounds.keys() == TARGETS
    for seed in "01":
        final = read(FINAL + seed)
        assert {r["instance"] for r in final} == TARGETS
        for k in (NEW, FINAL):
            for r in read(k + seed):
                if r["instance"] in bounds:
                    item = bounds[r["instance"]]
                    assert (
                        item["sha256"] == r["sha256"]
                        and item["lower"] >= float(r[k + "_lb"]) - 1e-6
                    )
        print(
            "final targets",
            seed,
            pairs(final, FINAL, "highs", "_lb"),
            pairs(final, FINAL, BASE, ""),
        )
    warm = read("warm0")
    assert {r["instance"] for r in warm} == {"gmu-35-40", "neos-3083819-nubu"}
    for r in warm:
        assert (
            float(r["highs_lb"])
            < float(r[FINAL + "_lb"])
            <= bounds[r["instance"]]["lower"] + 1e-6
        )
    rows = read("matched")
    assert {(r["instance"], r["seed"], r["limit"]) for r in rows} == {
        (r["instance"], r["seed"], r[BASE + "_nodes"]) for r in jobs()
    }
    for r in rows:
        assert r["sha256"] == hashes[r["instance"]]
        if r["instance"] in TARGETS:
            assert float(r[FINAL + "_lb"]) <= bounds[r["instance"]]["lower"] + 1e-6
        for k in (BASE, FINAL):
            assert int(r[k + "_nodes"]) <= int(r["limit"])
            if r[k]:
                assert float(r[k + "_error"]) <= 1e-6
    print(
        "work limits",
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
    if "--matched" in sys.argv:
        matched()
    else:
        hashes = report()
        if "--panel" not in sys.argv:
            check(hashes)
