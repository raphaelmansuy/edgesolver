"""Audit archived runs without native dependencies, or repeat fixed node tests."""

import csv
import json
import math
import statistics
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "general"))
from summary import STRUCTURED, gap, pairs, reference, validate

BASE, NEW = "paths", "quota"
SOLVERS = (BASE, NEW, "highs", "scip")


def read(name):
    with (HERE / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def panel(i):
    return read(NEW + str(i))


def losses(rows, k=NEW):
    alerts = set()
    for s in ("", "_lb"):
        alerts.update(pairs(rows, k, BASE, s)[1])
        alerts.update(r["instance"] for r in rows if r[BASE + s] and not r[k + s])
    return sorted(alerts)


def targets(i):
    return sorted(
        set(losses(panel(i)))
        | set(losses(read("chain" + str(i)), "chain"))
        | set(losses(read("refined" + str(i)), "refined"))
    )


def matched(endpoints=False):
    sys.path.insert(0, str(HERE.parent / "capacity"))
    from matched import solve
    from concurrent.futures import ThreadPoolExecutor

    work = [r for i in (0, 1) for r in panel(i) if r["instance"] in targets(i)]
    if endpoints:
        work = []
        for i in (0, 1):
            rows = read("repeat" + str(i))
            for row in rows:
                if row["instance"] not in losses(rows):
                    continue
                for k in (BASE, NEW):
                    n = row[k + "_nodes"]
                    work.append(row | {BASE + "_nodes": n, NEW + "_nodes": n})
    with ThreadPoolExecutor(max_workers=2) as pool:
        for i, row in enumerate(pool.map(lambda r: solve(r, BASE, NEW), work)):
            if not i:
                writer = csv.DictWriter(
                    sys.stdout, fieldnames=list(row), lineterminator="\n"
                )
                writer.writeheader()
            writer.writerow(row)
            sys.stdout.flush()


def metrics():
    refs = reference()
    hashes = {r["instance"]: r["sha256"] for r in read("../dual/report0")}
    assert len(hashes) == 31
    for f in sorted(HERE.glob("*[01].csv")):
        rows = read(f.stem)
        assert rows and len({r["instance"] for r in rows}) == len(rows)
        label = next(
            k[:-7]
            for k in rows[0]
            if k.endswith("_status") and k[:-7] not in (BASE, "highs", "scip")
        )
        if f.stem[:-1] in ("lu", "chain", "refined", NEW):
            assert {r["instance"] for r in rows} == hashes.keys()
        for r in rows:
            assert r["sha256"] == hashes[r["instance"]]
            assert r["seed"] == f.stem[-1] and r["seconds"] == "2"
            assert all(not v.startswith("Rejected") for v in r.values())
        validate(
            [
                {
                    ("base" + k[len(BASE) :] if k.startswith(BASE) else k): v
                    for k, v in r.items()
                }
                for r in rows
            ],
            label,
        )
    runs = []
    for i in (0, 1):
        raw = panel(i)
        assert len(raw) == 31
        rows = [r for r in raw if r["instance"] not in STRUCTURED]
        runs.append({r["instance"]: r for r in rows})
        print("seed", i, "losses", losses(raw), "repeat", targets(i))
        for k in SOLVERS:
            print(
                k,
                "coverage",
                sum(bool(r[k]) for r in rows),
                "new vs peer objective / bound",
                *(pairs(rows, NEW, k, s)[0] for s in ("", "_lb")),
            )
        print("base vs highs", pairs(rows, BASE, "highs", "_lb")[0])
    common = [
        run[n]
        for n in runs[0]
        if n in refs
        and all(
            r[n][k + s] and math.isfinite(float(r[n][k + s]))
            for r in runs
            for k in SOLVERS
            for s in ("", "_lb")
        )
        for run in runs
    ]
    for k in SOLVERS:
        print(
            k,
            "common",
            len(common),
            "median gap",
            statistics.median(gap(r, k) for r in common),
            "wall max",
            max(float(r[k + "_s"]) for i in (0, 1) for r in panel(i)),
        )
    for k in (BASE, NEW):
        shortfall = [
            (
                100
                * max(0, float(r["highs_lb"]) - float(r[k + "_lb"]))
                / max(1, abs(refs[n])),
                n,
            )
            for run in runs
            for n, r in run.items()
            if n in refs
            and all(
                r[q + "_lb"] and math.isfinite(float(r[q + "_lb"]))
                for q in (BASE, NEW, "highs")
            )
        ]
        print(
            k,
            "shortfall",
            len(shortfall),
            statistics.mean(v for v, _ in shortfall),
            sorted(shortfall, reverse=True)[:6],
        )


def verification():
    exact = read("exact")
    assert len(exact) == 480
    for k in SOLVERS:
        sub = [r for r in exact if r["solver"] == k]
        assert len({r["sha256"] for r in sub}) == 120
        print(k, "oracle flags", [r["case"] for r in sub if r["consistent"] != "True"])
        if k in (BASE, NEW):
            assert all(
                r["consistent"] == "True"
                and r["status"] == "Optimal"
                and float(r["violation"]) <= 1e-6
                and all(
                    abs(float(r[m]) - float(r["oracle"])) <= 1e-6
                    for m in ("objective", "bound")
                )
                for r in sub
            )
    witness = json.loads((HERE / "witness.json").read_text())
    assert witness["binary"] in (HERE / "binaries.sha256").read_text()
    assert witness["qap10"]["minimum"] == 340 and witness["qap10"][
        "permutations"
    ] == math.factorial(10)
    inv = witness["neos-3024952-loue"]
    assert -(-inv["numerator"] // inv["denominator"]) == inv["integer_bound"] == 26128
    for name in ("qap10", "neos-3024952-loue"):
        for i in (0, 1):
            r = next(r for r in panel(i) if r["instance"] == name)
            assert r["sha256"] == witness[name]["sha256"]
            sol = witness[name]["runs"][i]
            assert (
                float(r[NEW]) == sol["objective"]
                and float(r[NEW + "_lb"]) == sol["bound"]
            )
    assert (
        "[1201500, 1201500]"
        in json.loads((HERE / "proof.json").read_text())["verification"]
    )
    dense = json.loads((HERE / "dense.json").read_text())
    assert dense["binary"] == witness["binary"]
    for name, detail in dense["models"].items():
        for i in (0, 1):
            r = next(r for r in panel(i) if r["instance"] == name)
            assert r["sha256"] == detail["sha256"]
            assert abs(float(r[NEW]) - detail["assignments"][i]["objective"]) <= 1e-6
    expected = {
        (r["instance"], r["seed"], r[k + "_nodes"])
        for i in (0, 1)
        for rows in [read("repeat" + str(i))]
        for r in rows
        if r["instance"] in losses(rows)
        for k in (BASE, NEW)
    }
    for r in read("endpoints"):
        expected.remove((r["instance"], r["seed"], r["limit"]))
        for k in (BASE, NEW):
            assert r[k + "_nodes"] == r["limit"] and float(r[k + "_error"]) <= 1e-6
        assert all(r[BASE + s] == r[NEW + s] for s in ("", "_lb"))
    assert not expected
    for prefix in ("repeat", "matched"):
        rows = (
            read("final-matched")
            if prefix == "matched"
            else read(prefix + "0") + read(prefix + "1")
        )
        expected = {(n, str(i)) for i in (0, 1) for n in targets(i)}
        assert len(expected) == len(rows)
        for r in rows:
            expected.remove((r["instance"], r["seed"]))
            for k in (BASE, NEW):
                assert not r[k] or float(r[k + "_error"]) <= 1e-6
                if prefix == "matched":
                    assert int(r[k + "_nodes"]) <= int(r["limit"])
                    assert float(r[k + "_lb"]) <= reference()[r["instance"]] + 1e-6
        print(prefix, *(pairs(rows, NEW, BASE, s) for s in ("", "_lb")))


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    if "--matched" in sys.argv:
        matched("--endpoints" in sys.argv)
    elif "--targets" in sys.argv:
        print(*targets(int(sys.argv[-1])))
    else:
        metrics()
        if "--panel" not in sys.argv:
            verification()
