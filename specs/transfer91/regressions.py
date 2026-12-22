"""Keep raw losses visible even when reference errors saturate at one."""

from collections import Counter
import csv
import math
from statistics import mean
from bench91 import HERE, FRESH, DEV


def read(table, tag):
    return {
        (r["instance"], r["seed"]): r
        for r in csv.DictReader((HERE / table).open())
        if r["tag"] == tag and r["budget"] == "2"
    }


parent = read("runs.csv", "base")
for table in ["runs.csv"]:
    current = read(table, "edge")
    assert current.keys() == parent.keys()
    for panel, refs in [("new", FRESH), ("development", DEV)]:
        keys = [k for k in parent if k[0] in refs]
        print(table, panel, len(keys), "pairs")
        for metric in ("primal", "dual"):
            result = Counter()
            losses = []
            for k in keys:
                x, y = current[k][metric], parent[k][metric]
                if not x or not y:
                    label = (
                        "only current" if x else "only parent" if y else "both missing"
                    )
                elif math.isclose(float(x), float(y), rel_tol=1e-6, abs_tol=1e-6):
                    label = "tie"
                else:
                    label = (
                        "win"
                        if (float(x) < float(y)) == (metric == "primal")
                        else "loss"
                    )
                result[label] += 1
                if label in ("loss", "only parent"):
                    losses.append((k[0], k[1], y, x))
            print(metric, dict(result))
            for loss in losses:
                print("loss", *(v or "missing" for v in loss))
            if refs is FRESH:
                for name, rows in [("parent", parent), ("current", current)]:

                    def ontime(k):
                        return rows[k][metric] and float(rows[k]["wall"]) <= 2.2

                    def error(k):
                        v = float(refs[k[0]])
                        return (
                            min(1.0, abs(float(rows[k][metric]) - v) / max(1.0, abs(v)))
                            if ontime(k)
                            else 1.0
                        )

                    print(
                        name,
                        "on time",
                        sum(bool(ontime(k)) for k in keys),
                        "error",
                        round(mean(map(error, keys)), 6),
                    )
