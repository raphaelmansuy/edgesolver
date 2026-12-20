"""Audit all development runs and summarize the matched MILP campaign."""

import csv
import json
import math
import statistics as stats
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "general"))
from summary import STRUCTURED, gap, pairs, reference

ROOT = Path(__file__).resolve().parent


def read(name):
    with (ROOT / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def load(name):
    return json.loads((ROOT / (name + ".json")).read_text())


def audit(rows, build, seed):
    refs = reference()
    for r in rows:
        assert int(r["seed"]) == seed and int(r["seconds"]) == 2
        assert len(r["sha256"]) == 64
        scores = []
        if r["instance"] in refs:
            scores.append(refs[r["instance"]])
        for k in ("dense", build, "highs", "scip"):
            if r[k]:
                assert math.isfinite(float(r[k])) and float(r[k + "_error"]) <= 1e-6
                scores.append(float(r[k]))
        if not scores:
            continue
        ceiling = min(scores)
        for k in ("dense", build, "highs", "scip"):
            if r[k + "_lb"]:
                assert float(r[k + "_lb"]) <= ceiling + 1e-6 * max(1, abs(ceiling)), (
                    build,
                    r["instance"],
                    k,
                )


def check_oracle(name, build):
    rows = read(name)
    assert len(rows) == 480
    for k in ("dense", build, "highs", "scip"):
        group = [r for r in rows if r["solver"] == k]
        assert {int(r["case"]) for r in group} == set(range(120))
        if k in ("dense", build):
            for r in group:
                assert r["status"] == "Optimal" and r["consistent"] == "True"
                assert float(r["violation"]) <= 1e-6
                assert all(
                    abs(float(r[p]) - float(r["oracle"])) < 1e-6
                    for p in ("objective", "bound")
                )
    print(name, "120 exact-value cases passed for both builds")


def finite(r, k):
    return all(r[k + s] and math.isfinite(float(r[k + s])) for s in ("", "_lb"))


def compare(rows):
    keys = ("dense", "portfolio", "highs", "scip")
    common = [r for r in rows if all(finite(r, k) for k in keys)]
    print("common", len(common))
    for k in keys:
        valid = [r for r in rows if r[k]]
        print(
            k,
            "accepted",
            len(valid),
            "median gap",
            round(stats.median(gap(r, k) for r in common), 3),
            "max error",
            max(float(r[k + "_error"]) for r in valid),
        )
        if k != "portfolio":
            print(
                "  objective",
                pairs(rows, "portfolio", k, ""),
                "bound",
                pairs(rows, "portfolio", k, "_lb"),
            )


def main():
    if not __debug__:
        raise RuntimeError("Enable assertions")
    extra = load("extended")
    exact = load("portfolio")
    assert exact["binary"] in (ROOT / "binaries.sha256").read_text()
    history = {r["instance"]: r for r in read("../general/isolate1")}
    for tag in ("gen-ip054", "gen-ip002"):
        assert all(
            r["objective"] < float(history[tag]["base"])
            for r in exact["models"][tag]["assignments"]
        )
    assert exact["models"]["enlight_hard"]["cp_sat"] == 37
    for name, build in [
        ("oracle", "reviseddual"),
        ("verified", "bounded"),
        ("exact", "portfolio"),
    ]:
        check_oracle(name, build)
    sensitivity = read("sensitivity")
    assert len(sensitivity) == 4
    audit(sensitivity, "portfolio", 2)
    print(
        "perturbations",
        pairs(sensitivity, "portfolio", "dense", ""),
        pairs(sensitivity, "portfolio", "dense", "_lb"),
    )
    runs = []
    for seed in (0, 1):
        full = read(f"report{seed}")
        hashes = {r["instance"]: r["sha256"] for r in full}
        assert len(hashes) == len(full) == 31
        for name in [
            "cuts",
            "oneside",
            "flow",
            "local",
            "pool",
            "price",
            "dual",
            "final",
            "paired",
            "report",
        ]:
            build = {
                "final": "reviseddual",
                "paired": "bounded",
                "report": "portfolio",
            }.get(name, name)
            rows = read(name + str(seed))
            assert rows and all(hashes[r["instance"]] == r["sha256"] for r in rows)
            audit(rows, build, seed)
        for r in full:
            tag = r["instance"]
            if tag in extra:
                assert r["sha256"] == extra[tag]["sha256"]
                assert extra[tag]["residual"] <= 1e-6
                assert float(r["portfolio_lb"]) <= extra[tag]["objective"] + 1e-6
            if tag in exact["models"]:
                assert r["sha256"] == exact["models"][tag]["sha256"]
                assignments = exact["models"][tag]["assignments"]
                witness = [a for a in assignments if a["seed"] == seed]
                assert len(witness) == 1
                assert math.isclose(
                    float(r["portfolio"]),
                    witness[0]["objective"],
                    abs_tol=1e-6,
                    rel_tol=0,
                )
                if tag == "enlight_hard":
                    assert float(r["portfolio_lb"]) == float(r["portfolio"]) == 37
                print(tag, "seed", seed, "objective", r["portfolio"])
        general = [r for r in full if r["instance"] not in STRUCTURED]
        compare(general)
        losses = pairs(general, "portfolio", "dense", "")[1]
        if losses:
            checks = read(f"repeat{seed}")
            assert sorted(r["instance"] for r in checks) == sorted(losses)
            assert all(hashes[r["instance"]] == r["sha256"] for r in checks)
            audit(checks, "portfolio", seed)
            print("repeat", seed, pairs(checks, "portfolio", "dense", ""))
        print("baseline vs HiGHS bounds", pairs(general, "dense", "highs", "_lb")[0])
        remaining = [
            r
            for r in general
            if r["instance"] not in {"enlight_hard", "k16x240b", "pg5_34"}
        ]
        print(
            "outside the three structural gains",
            pairs(remaining, "portfolio", "dense", "_lb"),
        )

        runs.append({r["instance"]: r for r in general})
    refs = reference()
    keys = ("dense", "portfolio", "highs", "scip")
    assert runs[0].keys() == runs[1].keys()
    names = [
        n
        for n in runs[0]
        if n in refs and all(finite(run[n], k) for run in runs for k in keys)
    ]
    print("fixed reference panel", len(names), "x 2")
    for k in keys:
        distances = [
            100 * (refs[n] - float(run[n][k + "_lb"])) / max(1, abs(refs[n]))
            for run in runs
            for n in names
        ]
        gaps = [gap(run[n], k) for run in runs for n in names]
        print(
            k,
            "median dual distance",
            round(stats.median(distances), 4),
            "median gap",
            round(stats.median(gaps), 4),
        )
    for k in ("dense", "portfolio"):
        shortfall = []
        for run in runs:
            for n, row in run.items():
                if n not in refs:
                    continue
                lbs = [row[c + "_lb"] for c in ("highs", "dense", "portfolio")]
                if not all(v and math.isfinite(float(v)) for v in lbs):
                    continue
                shortfall.append(
                    100
                    * max(0, float(row["highs_lb"]) - float(row[k + "_lb"]))
                    / max(1, abs(refs[n]))
                )
        print(
            k,
            "mean normalized shortfall vs HiGHS in",
            len(shortfall),
            "runs",
            round(stats.mean(shortfall), 4),
        )
    for n in ["gen-ip054", "gen-ip002", "enlight_hard", "pg5_34", "k16x240b"]:
        for run in runs:
            print(n, run[n]["seed"], *(run[n][k + "_lb"] for k in keys))


if __name__ == "__main__":
    main()
