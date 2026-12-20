"""Replay measured scores, bound consistency and the targeted regression list."""

import csv
import json
import math
from pathlib import Path
import statistics
import sys

ROOT = Path(__file__).resolve().parent
sys.path.insert(0, str(ROOT.parent / "general"))
from summary import STRUCTURED, gap, pairs, reference, validate  # noqa: E402

BASE = "portfolio"
NEW = "capacity"
SOLVERS = [BASE, NEW, "highs", "scip"]


def read(name):
    with (ROOT / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def audit(rows, label, seed, hashes):
    assert rows
    for r in rows:
        assert r["sha256"] == hashes[r["instance"]]
        assert int(r["seed"]) == seed and int(r["seconds"]) == 2
        for k in (BASE, label, "highs", "scip"):
            assert not r[k + "_status"].startswith("Rejected")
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


def losses(rows):
    names = set()
    for suffix in ("", "_lb"):
        names.update(pairs(rows, NEW, BASE, suffix)[1])
        names.update(
            r["instance"] for r in rows if r[BASE + suffix] and not r[NEW + suffix]
        )
    return sorted(names)


def repeat_names(seed):
    return sorted(
        set(losses(read(f"initial-panel{seed}"))) | set(losses(read(f"panel{seed}")))
    )


def common(r):
    return all(
        r[k + s] and math.isfinite(float(r[k + s]))
        for k in SOLVERS
        for s in ("", "_lb")
    )


def check_oracle(prefix=""):
    data = read(prefix + "exact")
    for row in data:
        if row["solver"] == "paths":
            row["solver"] = NEW
    assert len(data) == 480
    hashes = set()
    for k in SOLVERS:
        rows = [r for r in data if r["solver"] == k]
        assert {int(r["case"]) for r in rows} == set(range(120))
        hashes.update((r["case"], r["sha256"], r["oracle"]) for r in rows)
        if k in (BASE, NEW):
            assert all(
                r["status"] == "Optimal"
                and r["consistent"] == "True"
                and float(r["violation"]) <= 1e-6
                and all(
                    abs(float(r[m]) - float(r["oracle"])) < 1e-6
                    for m in ("objective", "bound")
                )
                for r in rows
            )
        print(k, "oracle flags", [r["case"] for r in rows if r["consistent"] != "True"])
    assert len(hashes) == 120


def delivered(seed, prefix="final"):
    return [
        {
            ("capacity" + k[len("paths") :] if k.startswith("paths") else k): v
            for k, v in r.items()
        }
        for r in read(f"{prefix}{seed}")
    ]


def fixed_work(final, hashes):
    rows = read("final-matched" if final else "matched")
    expected = set()
    for seed in (0, 1):
        names = set(repeat_names(seed))
        if final:
            names.update(losses(delivered(seed)))
        expected.update((n, str(seed)) for n in names)
    assert len(rows) == len(expected)
    for r in rows:
        expected.remove((r["instance"], r["seed"]))
        assert r["sha256"] == hashes[r["instance"]]
        assert int(r["revised_nodes_at_limit"]) <= int(r["limit"])
        assert int(r[NEW + "_nodes"]) <= max(int(r["limit"]), int(r[BASE + "_nodes"]))
        for k in (NEW, BASE):
            if r[k]:
                assert float(r[k + "_error"]) <= 1e-6
                assert float(r[k + "_lb"]) <= float(r[k]) + 1e-6
            assert float(r[k + "_lb"]) <= reference()[r["instance"]] + 1e-6
    print("fixed work", len(rows), *(pairs(rows, NEW, BASE, s) for s in ("", "_lb")))
    print(
        "different node counts",
        [r["instance"] for r in rows if r[BASE + "_nodes"] != r[NEW + "_nodes"]],
    )


def main(final=False):
    if not __debug__:
        raise RuntimeError("Enable assertions")
    if final:
        perturb = read("jitter")
        assert len(perturb) == 4
        audit(
            perturb,
            "paths",
            2,
            {r["instance"]: r["sha256"] for r in read("../dual/sensitivity")},
        )
        for build in (BASE, "dense"):
            print(
                "jitter vs",
                build,
                *(pairs(perturb, "paths", build, s) for s in ("", "_lb")),
            )
        check_oracle("final-")
    else:
        check_oracle("initial-")
        check_oracle()
    refs = reference()
    ext = json.loads((ROOT / "expanded.json").read_text())
    exact = json.loads(
        (ROOT / ("final-witness.json" if final else "witness.json")).read_text()
    )
    assert exact["binary"] in (ROOT / "binaries.sha256").read_text()
    runs = []
    hashes = {r["instance"]: r["sha256"] for r in read("../dual/report0")}
    assert len(hashes) == 31
    fixed_work(final, hashes)
    network = json.loads((ROOT / "network.json").read_text())
    assert network["sha256"] == hashes["n5-3"]
    proof = json.loads(
        (ROOT / ("final-proof.json" if final else "proof.json")).read_text()
    )
    assert (
        proof["objective"] == 1201500 and "[1201500, 1201500]" in proof["verification"]
    )
    for seed in [0, 1]:
        audit(read(f"initial-panel{seed}"), NEW, seed, hashes)
        for name in ["projected", "shared", "early", "routed", "panel"]:
            raw = read(name + str(seed))
            audit(raw, NEW if name == "panel" else name, seed, hashes)
        if final:
            raw = delivered(seed)
            audit(raw, NEW, seed, hashes)
        assert len(raw) == 31 and {r["instance"] for r in raw} == hashes.keys()
        rows = [r for r in raw if r["instance"] not in STRUCTURED]
        runs.append({r["instance"]: r for r in rows})
        for r in raw:
            name = r["instance"]
            if final and name == "n5-3":
                assert float(r[NEW]) == network["objective"]
            if name in ext:
                check = ext[name]
                if "projected" in check:
                    assert check["projected"]["residual"] < 1e-6
                    assert (
                        float(r[NEW + "_lb"]) <= check["projected"]["objective"] + 1e-6
                    )
                assert check["sha256"] == r["sha256"] and check["residual"] < 1e-6
                assert (
                    float(r[BASE + "_lb"])
                    < float(r[NEW + "_lb"])
                    <= check["objective"] + 1e-6
                )
            if name in exact["models"]:
                m = exact["models"][name]
                w = m["assignments"][seed]
                assert w["seed"] == seed and m["sha256"] == r["sha256"]
                assert abs(w["objective"] - float(r[NEW])) < 1e-6
        shared = [r for r in rows if common(r)]
        print("seed", seed, "shared", len(shared), "coverage and median gaps")
        for k in SOLVERS:
            print(
                k,
                sum(bool(r[k]) for r in rows),
                round(statistics.median(gap(r, k) for r in shared), 4),
            )
            if k != NEW:
                print("  vs", k, *(pairs(rows, NEW, k, s)[0] for s in ("", "_lb")))
        print("losses", losses(raw))
        for prefix in (["standalone"] if final else ["reverse", "forward"]):
            repeated = delivered(seed, prefix) if final else read(prefix + str(seed))
            expected = (
                sorted(set(losses(raw)) | {"n5-3"}) if final else repeat_names(seed)
            )
            assert sorted(r["instance"] for r in repeated) == expected
            audit(repeated, NEW, seed, hashes)
            print(prefix, *(pairs(repeated, NEW, BASE, s) for s in ("", "_lb")))
    fixed = [
        r[n]
        for n in runs[0]
        if n in refs and all(common(run[n]) for run in runs)
        for r in runs
    ]
    for k in SOLVERS:
        print(
            k,
            "fixed",
            len(fixed),
            "median gap",
            round(statistics.median(gap(r, k) for r in fixed), 4),
            "median distance",
            round(
                statistics.median(
                    100
                    * (refs[r["instance"]] - float(r[k + "_lb"]))
                    / max(1, abs(refs[r["instance"]]))
                    for r in fixed
                ),
                4,
            ),
        )
    for k in [BASE, NEW]:
        pos = [
            (
                n,
                100
                * max(0, float(r["highs_lb"]) - float(r[k + "_lb"]))
                / max(1, abs(refs[n])),
            )
            for run in runs
            for n, r in run.items()
            if n in refs
            and all(
                r[q + "_lb"] and math.isfinite(float(r[q + "_lb"]))
                for q in [BASE, NEW, "highs"]
            )
        ]
        print(
            k,
            "shortfall",
            len(pos),
            statistics.mean(x for _, x in pos),
            "without n5-3",
            statistics.mean(x for n, x in pos if n != "n5-3"),
        )
        print("largest", sorted(pos, key=lambda p: -p[1])[:6])


if __name__ == "__main__":
    for final in (False, True):
        print("Final build" if final else "Before route reconstruction")
        main(final)
