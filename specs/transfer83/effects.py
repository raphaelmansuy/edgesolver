"""Separate certificate value at identical parent work from changes due to timing."""

from run83 import HERE, NEW, PANEL, DEV
import csv
import gzip
import json
from statistics import mean, median
from score import close


def read(name):
    return list(csv.DictReader((HERE / (name + ".csv")).open()))


def dist(name, bound):
    v = float(PANEL[name])
    return min(1, abs(bound - v) / max(1, abs(v)))


prices = json.loads(gzip.decompress((HERE / "prices.json.gz").read_bytes()))
parent = {
    r["instance"]: float(r["dual"])
    for r in read("peers")
    if r["build"] == "base" and r["seed"] == "0" and r["budget"] == "2"
}
augmented = {n: max(z, prices[n].get("bound", z)) for n, z in parent.items()}
final = {
    r["instance"]: float(r["dual"])
    for r in read("edge")
    if r["seed"] == "0" and r["budget"] == "2"
}
assert set(final) == set(parent) == set(PANEL)
for label, cohort in [
    ("full", PANEL),
    ("development", DEV),
    ("new", NEW),
    ("new without rail", set(NEW) - {"rail507"}),
]:
    print(label, len(cohort), "dual error, mean and median")
    for tag, values in [
        ("parent", parent),
        ("max with isolated certificate", augmented),
        ("measured candidate", final),
    ]:
        ds = [dist(n, values[n]) for n in cohort]
        print(tag, round(mean(ds), 6), round(median(ds), 6))
print("repeat medians")
rows = read("repeat")
for metric in ("primal", "dual"):
    for name in sorted({r["instance"] for r in rows}):
        a, b = (
            [
                float(r[metric])
                for r in rows
                if r["build"] == lab and r["instance"] == name and r[metric]
            ]
            for lab in ("base", "edge")
        )
        if a and b and not close(median(a), median(b)):
            print(name, metric, median(a), median(b))
print("strict calls, points, timeouts")
for lab in ("base", "edge"):
    for label, names in [("all", PANEL), ("new", NEW)]:
        rr = [r for r in read("strict") if r["build"] == lab and r["instance"] in names]
        print(
            label,
            lab,
            len(rr),
            sum(bool(r["primal"]) for r in rr),
            sum(r["status"] == "timeout" for r in rr),
        )
