"""Recalculate the descriptive comparisons from saved CSVs. No solver dependencies."""

from collections import Counter
from pathlib import Path
from statistics import mean, median
import csv
import sys

HERE = Path(__file__).resolve().parent
DATA = Path(sys.argv[1]) if len(sys.argv) == 2 else HERE


def read(name):
    directory = HERE if name.startswith("../") or name == "reference" else DATA
    with (directory / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def outcomes(pairs, tol=0):
    return Counter(
        "tie"
        if abs(a - b) <= tol * max(1, abs(a), abs(b))
        else "win"
        if a < b
        else "loss"
        for a, b in pairs
    )


for suite, peer in [("shop", "cp"), ("route", "pyvrp"), ("matched", "pyvrp")]:
    if suite == "matched" and not (DATA / "matched.csv").exists():
        continue
    raw = read(suite)
    assert len(raw) == (45 if suite == "shop" else 21)
    rows = [(float(r["edge"]), float(r[peer])) for r in raw]
    print(suite, outcomes(rows), "mean %", mean(100 * (a / b - 1) for a, b in rows))
    print(
        "median wall",
        *(median(float(r[k + "_wall"]) for r in raw) for k in ["edge", peer]),
    )
    med = {}
    for name in dict.fromkeys(r["instance"] for r in raw):
        group = [r for r in raw if r["instance"] == name]
        assert sorted(r["seed"] for r in group) == ["0", "1", "2"]
        med[name] = tuple(median(int(r[k]) for r in group) for k in ["edge", peer])
    print(
        "medians",
        med,
        outcomes(med.values()),
        "median %",
        median(100 * (a / b - 1) for a, b in med.values()),
    )
    if suite == "shop":
        paper = {r["instance"]: r for r in read("../frontier/joined")}
        for k in ("OptalCP_ub", "CPO_ub", "ORT9.14_ub", "Hexaly_ub", "ref_ub"):
            pairs = [(a, int(paper[name][k])) for name, (a, _) in med.items()]
            print(k, outcomes(pairs), mean(100 * (a / b - 1) for a, b in pairs))
        assert all(
            float(r["edge_lb"]) <= int(paper[r["instance"]]["ref_ub"]) for r in raw
        )
        print(
            "Optimal",
            *(
                sum(r[k + "_status"].lower() == "optimal" for r in raw)
                for k in ["edge", peer]
            ),
        )
        print("LB", outcomes([(-float(r["edge_lb"]), -float(r["cp_lb"])) for r in raw]))
        print("under 100 ms", sum(float(r["edge_wall"]) < 0.1 for r in raw))
    else:
        refs = {
            Path(r["instance"]).stem: int(r["reference"])
            for r in read("../market/references")
            if r["family"] == "cvrp"
        }
        for k in ["edge", peer]:
            print(
                k,
                "mean gap %",
                mean(100 * (int(r[k]) / refs[r["instance"]] - 1) for r in raw),
                "hits",
                sum(int(r[k]) == refs[r["instance"]] for r in raw),
            )

mip = read("mip")
ref = {r["instance"]: float(r["miplib_benchmark_objective"]) for r in read("reference")}


def ok(r, k):
    return bool(r[k]) and float(r[k + "_error"]) <= 1e-6


for k in ["edge", "highs"]:
    print(
        k,
        "valid",
        sum(ok(r, k) for r in mip),
        "optimal",
        sum(r[k + "_status"] == "Optimal" for r in mip),
    )
    print(
        "only",
        [
            r["instance"]
            for r in mip
            if ok(r, k) and not (ok(r, "edge") and ok(r, "highs"))
        ],
    )
    selected = [r for r in mip if r["instance"] in ref]
    assert len(selected) == 29
    print(
        "LB above reference",
        [
            r["instance"]
            for r in selected
            if float(r[k + "_lb"])
            > ref[r["instance"]] + 1e-6 * max(1, abs(ref[r["instance"]]))
        ],
    )
    print(
        "median normalized LB shortfall %",
        median(
            100
            * (ref[r["instance"]] - float(r[k + "_lb"]))
            / max(1, abs(ref[r["instance"]]))
            for r in selected
        ),
    )
common = [r for r in mip if ok(r, "edge") and ok(r, "highs")]
print("primal", outcomes([(float(r["edge"]), float(r["highs"])) for r in common], 1e-6))
print(
    "dual", outcomes([(-float(r["edge_lb"]), -float(r["highs_lb"])) for r in mip], 1e-6)
)
print(
    "neither", [r["instance"] for r in mip if not ok(r, "edge") and not ok(r, "highs")]
)
if (DATA / "large.csv").exists():
    comp = {
        r["instance"]: int(r["vendor_hex16"])
        for r in read("../dense/vendor")
        if r["instance"].startswith("lta")
    }
    large = read("large")
    assert len(large) == len(comp) == 10
    gains = [100 * (1 - int(r["ub"]) / comp[r["instance"]]) for r in large]
    print("million", len(gains), min(gains), mean(gains), max(gains))
    print(
        "times",
        *(
            mean(float(r[k + "_s"]) for r in large)
            for k in ["setup", "solve", "output"]
        ),
    )
    print("lb gap", mean(100 * (1 - int(r["lb"]) / int(r["ub"])) for r in large))

lp = read("lp")
assert len(lp) == len(mip) == 31
for k in ("edge", "highs"):
    optimal = [r for r in lp if r[k + "_status"] == "Optimal"]
    print(
        k,
        "LP optimal",
        len(optimal),
        "outside screen",
        [r["instance"] for r in optimal if not ok(r, k)],
    )
joint = [r for r in lp if r["edge_status"] == r["highs_status"] == "Optimal"]
print(
    "LP objective",
    outcomes([(float(r["edge"]), float(r["highs"])) for r in joint], 1e-6),
)
print(
    "LP median s",
    *(median(float(r[k]) for r in lp) for k in ("edge_wall", "highs_run")),
)
