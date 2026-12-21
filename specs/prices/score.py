"""Audit the archived campaigns or run both solvers at matched node limits."""

import csv
import json
import math
import statistics
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "general"))
from summary import STRUCTURED, gap, pairs, reference, validate  # noqa: E402

BASE = "quota"
NEW = "forest"
SOLVERS = (BASE, NEW, "highs", "scip")
TARGETS = {
    "k16x240b",
    "mas76",
    "mik-250-20-75-4",
    "50v-10",
    "ic97_potential",
    "neos-1456979",
    "neos-3627168-kasai",
}


def read(stem):
    with (HERE / (stem + ".csv")).open() as f:
        return list(csv.DictReader(f))


def losses(rows, k):
    names = set()
    for suffix in ("", "_lb"):
        names.update(pairs(rows, k, BASE, suffix)[1])
        names.update(
            r["instance"] for r in rows if r[BASE + suffix] and not r[k + suffix]
        )
    return names


def targets(seed):
    return TARGETS.union(*(losses(read(k + seed), k) for k in ("prices", NEW)))


def jobs():
    work = {}
    for seed in "01":
        for r in read(NEW + seed):
            if r["instance"] not in targets(seed):
                continue
            n = max(1, int(r[BASE + "_nodes"]))
            work[r["instance"], seed, n] = r | {
                NEW + "_nodes": str(n),
                BASE + "_nodes": str(n),
            }
    for r in read("../chain/endpoints"):
        n = int(r["limit"])
        work[r["instance"], r["seed"], n] = r | {
            k + "_nodes": str(n) for k in (NEW, BASE)
        }
    return work


def endpoints():
    work = {}
    for seed in "01":
        rows = read("repeat" + seed)
        for row in rows:
            if row["instance"] in losses(rows, NEW):
                for k in (BASE, NEW):
                    n = int(row[k + "_nodes"])
                    work[row["instance"], seed, n] = row | {
                        t + "_nodes": str(n) for t in (BASE, NEW)
                    }
    return work


def matched():
    sys.path.insert(0, str(HERE.parent / "capacity"))
    from matched import solve
    from concurrent.futures import ThreadPoolExecutor

    refs = reference()
    refs["k16x240b"] = json.loads((HERE / "witness.json").read_text())["k16x240b"][
        "minimum"
    ]
    cases = endpoints() if "--endpoints" in sys.argv else jobs()
    with ThreadPoolExecutor(2) as pool:
        for i, r in enumerate(
            pool.map(lambda r: solve(r, BASE, NEW, references=refs), cases.values())
        ):
            if i == 0:
                writer = csv.DictWriter(
                    sys.stdout, fieldnames=list(r), lineterminator="\n"
                )
                writer.writeheader()
            writer.writerow(r)
            sys.stdout.flush()


def summary():
    refs = reference()
    hashes = {r["instance"]: r["sha256"] for r in read("../dual/report0")}
    for f in sorted(HERE.glob("*[01].csv")):
        rows = read(f.stem)
        key = NEW if f.stem.startswith("repeat") else f.stem[:-1]
        if f.stem[:-1] in ("prices", NEW):
            assert {r["instance"] for r in rows} == hashes.keys()
        assert len({r["instance"] for r in rows}) == len(rows)
        for r in rows:
            assert (
                r["sha256"] == hashes[r["instance"]]
                and r["seed"] == f.stem[-1]
                and r["seconds"] == "2"
            )
            assert not any(v.startswith("Rejected") for v in r.values())
        validate(
            [{k.replace(BASE, "base"): v for k, v in r.items()} for r in rows], key
        )
    panels = [
        {r["instance"]: r for r in read(NEW + i) if r["instance"] not in STRUCTURED}
        for i in "01"
    ]
    rows = [r for p in panels for r in p.values()]
    common = [
        p[n]
        for n in panels[0]
        if n in refs
        and all(
            q[n][k + s] and math.isfinite(float(q[n][k + s]))
            for q in panels
            for k in SOLVERS
            for s in ("", "_lb")
        )
        for p in panels
    ]
    for k in SOLVERS:
        print(
            k,
            "incumbents",
            sum(bool(r[k]) for r in rows),
            "closed",
            sum(r[k + "_status"].lower() == "optimal" for r in rows),
            "median gap",
            len(common),
            statistics.median(gap(r, k) for r in common),
            "max wall",
            max(float(r[k + "_s"]) for r in rows),
        )
        if k != NEW:
            for s in ("", "_lb"):
                print("new vs", k, s, pairs(rows, NEW, k, s))
    for i in "01":
        print("losses", i, sorted(losses(read(NEW + i), NEW)))
    for k in (BASE, NEW):
        deficits = [
            (
                100
                * max(0.0, float(r["highs_lb"]) - float(r[k + "_lb"]))
                / max(1, abs(refs[r["instance"]])),
                r["instance"],
                r["seed"],
            )
            for r in rows
            if r["instance"] in refs
            and all(
                r[p + "_lb"] and math.isfinite(float(r[p + "_lb"]))
                for p in (BASE, NEW, "highs")
            )
        ]
        print(
            k,
            "positive shortfall",
            len(deficits),
            statistics.mean(v for v, _, _ in deficits),
            sorted((v, n, i) for v, n, i in deficits if v > 1e-6),
        )
    exact = read("exact")
    for k in SOLVERS:
        cases = [r for r in exact if r["solver"] == k]
        assert len({r["sha256"] for r in cases}) == 120
        flags = [r["case"] for r in cases if r["consistent"] != "True"]
        print(k, "oracle flags", flags)
        if k in (BASE, NEW):
            assert not flags and all(
                r["status"] == "Optimal"
                and float(r["violation"]) <= 1e-6
                and max(
                    abs(float(r[t]) - float(r["oracle"]))
                    for t in ("objective", "bound")
                )
                <= 1e-6
                for r in cases
            )
    assert (
        "[1201500, 1201500]"
        in json.loads((HERE / "proof.json").read_text())["verification"]
    )
    w = json.loads((HERE / "witness.json").read_text())
    assert w["binary"] in (HERE / "binaries.sha256").read_text()
    for n in w.keys() - {"binary"}:
        for panel in panels:
            r = panel[n]
            assert w[n]["sha256"] == r["sha256"] and w[n]["violation"] <= 1e-6
            if n == "mas76":
                assert abs(float(r[NEW]) - w[n]["restricted_minimum"]) < 1e-6
            else:
                assert r[NEW + "_status"] == "Optimal" and all(
                    abs(float(r[NEW + s]) - w[n]["minimum"]) < 1e-6 for s in ("", "_lb")
                )
    relaxed = json.loads((HERE / "relax.json").read_text())
    for n in ("ic97_potential", "50v-10"):
        assert all(
            relaxed[n]["lower"] >= float(p[n][NEW + "_lb"]) - 1e-6 for p in panels
        )
    if "--panel" in sys.argv:
        return
    repeats = read("endpoints")
    assert {
        (r["instance"], r["seed"], int(r["limit"])) for r in repeats
    } == endpoints().keys()
    assert not losses(repeats, NEW)
    for r in repeats:
        assert r["sha256"] == hashes[r["instance"]]
        assert all(
            r[k + "_nodes"] == r["limit"] and float(r[k + "_error"]) <= 1e-6
            for k in (BASE, NEW)
        )
    m = read("matched")
    assert {(r["instance"], r["seed"], int(r["limit"])) for r in m} == jobs().keys()
    for r in m:
        assert r["sha256"] == hashes[r["instance"]]
        for k in (BASE, NEW):
            assert int(r[k + "_nodes"]) <= int(r["limit"])
            if r[k]:
                assert float(r[k + "_error"]) <= 1e-6
    print(
        "fixed limits",
        len(m),
        pairs(m, NEW, BASE, ""),
        pairs(m, NEW, BASE, "_lb"),
        "losses",
        losses(m, NEW),
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    if "--matched" in sys.argv:
        matched()
    else:
        summary()
