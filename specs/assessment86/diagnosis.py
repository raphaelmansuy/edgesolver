"""Sensitivity to elapsed time, complementary gains, age of evidence."""

import csv
from statistics import mean, median
from bench import HERE, PANEL, SOLVERS
from score import close


def read(path):
    return list(csv.DictReader(path.open()))


def loss(r, metric):
    z = float(PANEL[r["instance"]])
    return min(1, abs(float(r[metric]) - z) / max(1, abs(z))) if r[metric] else 1


for sec in [2, 5]:
    rows = [r for r in read(HERE / "runs.csv") if int(r["budget"]) == sec]
    print(sec, "seconds")
    for solver in SOLVERS:
        g = [r for r in rows if r["solver"] == solver]
        print(solver, "within 110% driver wall")
        late = [r for r in g if float(r["wall"]) > 1.1 * sec]
        print(
            "late",
            [(r["instance"], float(r["wall"])) for r in late],
            "on-time points",
            sum(r not in late and bool(r["primal"]) for r in g),
        )
        print(
            "capped errors, late = missing",
            *[
                round(mean(1 if r in late else loss(r, k) for r in g), 4)
                for k in ("primal", "dual")
            ],
        )
    for k, d in (("primal", 1), ("dual", -1)):
        best = []
        for n in PANEL:
            values = {
                r["solver"]: d * float(r[k])
                for r in rows
                if r["instance"] == n and r[k]
            }
            peers = [v for lab, v in values.items() if lab != "edge"]
            if "edge" in values and (
                not peers
                or (
                    values["edge"] < min(peers)
                    and not close(values["edge"], min(peers))
                )
            ):
                best.append(n)
        print("Edge improves on both peers", k, best)

rounds = read(HERE / "rounding.csv")
print(
    "after rounding",
    len(rounds),
    "violate at 1e-6",
    [
        (r["instance"], r["budget"], r["solver"])
        for r in rounds
        if float(r["rounded_error"]) > 1e-6
    ],
)
assert all(
    r["fixed_status"] == "Optimal" and float(r["fixed_error"]) <= 1e-6 for r in rounds
)
print("all integer patterns admit a feasible continuous completion")
p = read(HERE / "lp.csv")
ratios = []
for n in sorted({r["instance"] for r in p}):
    g = [r for r in p if r["instance"] == n]
    if all(r["status"] == "Optimal" and float(r["error"]) <= 1e-6 for r in g):
        e, h = [
            median(float(r["seconds"]) for r in g if r["solver"] == s)
            for s in ["edge", "highs"]
        ]
        ratios.append((e / h, n, e, h))
print("largest LP wins", sorted(ratios)[:3])
print("largest LP losses", sorted(ratios)[-3:])
for file, peer in [("shop", "cp"), ("route", "pyvrp")]:
    rows = read(HERE.parent / "roadmap" / (file + ".csv"))
    changes = [100 * (1 - float(r["after"]) / float(r[peer])) for r in rows]
    print(
        "historical",
        file,
        "W/T/L",
        sum(v > 0 for v in changes),
        changes.count(0),
        sum(v < 0 for v in changes),
        "mean, median % reduction",
        round(mean(changes), 3),
        round(median(changes), 3),
        "late",
        *[sum(float(r[lab + "_s"]) > 1.1 for r in rows) for lab in ("after", peer)],
    )
