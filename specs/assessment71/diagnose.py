"""Additional diagnostics on the archived CSVs. No solver dependencies."""

import csv
from collections import defaultdict
from pathlib import Path
from statistics import median, mean
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "audit67"))
from score import compare, close  # noqa: E402


def read(name):
    with (HERE / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def complement(file):
    groups = defaultdict(dict)
    for r in read(file):
        if r["budget"] == "10":
            groups[r["instance"]][r["solver"]] = r
    assert len(groups) == 12
    pairs = []
    for g in groups.values():
        best = {}
        for field, choose in [("primal", min), ("dual", max)]:
            values = [float(g[s][field]) for s in ("scip", "highs") if g[s][field]]
            best[field] = str(choose(values)) if values else ""
        pairs.append(dict(edge=g["edge"], best=best))
    print(
        file,
        "edge vs best peer by endpoint",
        *(compare(pairs, "best", m) for m in ("primal", "dual")),
    )


def root():
    classes = defaultdict(list)
    for r in read("relax"):
        assert r["status"] == "Optimal"
        x, y = float(r["edge_mip_dual_10s"]), float(r["relaxation"])
        classes["same" if close(x, y) else "below" if x < y else "above"].append(
            r["instance"]
        )
    print("MILP bound relative to plain LP", dict(classes))


def legacy():
    for file, peer in [("shop", "cp"), ("route", "pyvrp")]:
        data = read("../roadmap/" + file)
        pct = [100 * (1 - float(r["after"]) / float(r[peer])) for r in data]
        print(
            file,
            len(data),
            "W/T/L",
            sum(v > 0 for v in pct),
            pct.count(0),
            sum(v < 0 for v in pct),
            "median, mean reduction %",
            median(pct),
            mean(pct),
        )
        for s in ("after", peer):
            t = [float(r[s + "_s"]) for r in data]
            print(
                s,
                "optimal",
                sum(r[s + "_status"].lower() == "optimal" for r in data)
                if file == "shop"
                else "n/a",
                "over 1.1 s, max",
                sum(v > 1.1 for v in t),
                max(t),
            )
    data = read("../roadmap/lp")
    ratios = [
        float(r["after_s"]) / float(r["highs_s"])
        for r in data
        if r["after_status"].lower() == r["highs_status"].lower() == "optimal"
    ]
    print(
        "LP paired, slower, median ratio",
        len(ratios),
        sum(v > 1 for v in ratios),
        median(ratios),
    )
    times = defaultdict(list)
    for r in read("../measure68/crossover"):
        if r["n"] == "16384" and int(r["rep"]) > 0:
            times[r["shape"], r["engine"]].append(1000 * float(r["seconds"]))
    print("warm ms", {k: median(v) for k, v in times.items()})


if __name__ == "__main__":
    complement("../milp70/final")
    complement("results")
    root()
    legacy()
