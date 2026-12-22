"""Equal-weight families, paired seeds and single-family sensitivity."""

import csv
import gzip
import json
from statistics import mean
import highspy as hs
import numpy as np
from bench87 import HERE, DEV, FRESH, source

rows = [
    r
    for file in ("runs.csv", "repeat.csv")
    for r in csv.DictReader((HERE / file).open())
]
lookup = {(r["tag"], r["instance"], r["seed"]): r for r in rows}
assert len(lookup) == len(rows) == 136


def loss(row, metric, ref, on_time):
    if not row[metric] or (on_time and float(row["wall"]) > 1.1 * float(row["budget"])):
        return 1.0
    return min(1.0, abs(float(row[metric]) - ref) / max(1.0, abs(ref)))


def effects(refs, seeds, on_time=False):
    print(
        len(refs), "models", len(seeds), "seeds", "driver cutoff" if on_time else "all"
    )
    for metric in ("primal", "dual"):

        def errors(tag, n):
            return mean(
                loss(lookup[tag, n, k], metric, float(refs[n]), on_time) for k in seeds
            )

        a = {n: errors("base", n) for n in refs}
        b = {n: errors("edge", n) for n in refs}
        gains = {n: a[n] - b[n] for n in refs}
        best = max(refs, key=gains.get)
        print(
            metric,
            "base",
            round(mean(a.values()), 7),
            "edge",
            round(mean(b.values()), 7),
            "drop",
            best,
            "base",
            round(mean(a[n] for n in refs if n != best), 7),
            "edge",
            round(mean(b[n] for n in refs if n != best), 7),
        )
        if not on_time:
            print(
                "gains", [(n, round(v, 7)) for n, v in gains.items() if abs(v) > 1e-7]
            )


effects(DEV, "0")
effects(FRESH, "012")
effects(FRESH, "012", True)
for t in ("edge", "base", "highs", "scip"):
    group = [r for r in rows if r["tag"] == t and r["instance"] in FRESH]
    print(
        t,
        len(group),
        "plans",
        sum(bool(r["primal"]) for r in group),
        "driver above 110%",
        sum(float(r["wall"]) > 2.2 for r in group),
    )
points = json.loads(gzip.decompress((HERE / "points.json.gz").read_bytes()))
h = hs.Highs()
h.silent()
h.readModel(str(source("beavma")))
p = h.getLp()
m = p.a_matrix_
for seed in "012":
    for tag in ("edge", "base"):
        d = points[f"transfer87-{tag}-beavma-2-{seed}-edge"]
        x = np.array([d.get(j, 0.0) for j in p.col_names_])
        for j, k in enumerate(p.integrality_):
            if k == hs.HighsVarType.kInteger:
                x[j] = round(x[j])
        ax = np.bincount(
            m.index_,
            weights=np.repeat(x, np.diff(m.start_)) * m.value_,
            minlength=p.num_row_,
        )
        print(
            "beavma",
            tag,
            seed,
            "rounded row residual",
            max(0.0, max(ax - p.row_upper_), max(p.row_lower_ - ax)),
        )
        print(
            "ger50_17_trans",
            tag,
            seed,
            *[
                lookup[tag, "ger50_17_trans", seed][key]
                for key in ("primal", "dual", "wall")
            ],
        )
