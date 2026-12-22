"""Sensitivity to a single contributor, matched medians, and microbenchmarks."""

from run84 import HERE, PANEL, DEV, NEW
from statistics import mean, median
from score import close
import csv


def read(name):
    return list(csv.DictReader((HERE / (name + ".csv")).open()))


rows = read("edge") + read("peers")
for sec, panel in [(2, PANEL), (10, DEV | NEW)]:
    for tag, names in [
        ("all", panel),
        ("without nw04", set(panel) - {"nw04"}),
        ("without nw04 and protein", set(panel) - {"nw04", "proteindesign121hz512p9"}),
    ]:
        for lab in ["base", "edge"]:
            cohort = [
                r
                for r in rows
                if int(r["budget"]) == sec
                and r["build"] == lab
                and r["instance"] in names
            ]
            assert len(cohort) == len(names)

            def loss(metric):
                errors = []
                for r in cohort:
                    v = float(panel[r["instance"]])
                    errors.append(
                        min(1.0, abs(float(r[metric]) - v) / max(abs(v), 1.0))
                        if r[metric]
                        else 1.0
                    )
                return round(mean(errors), 6)

            print(
                sec, tag, lab, "mean clipped primal dual", loss("primal"), loss("dual")
            )
for lab in ["base", "edge"]:
    subset = [r for r in read("generated") if r["build"] == lab]
    print(
        "generated", lab, "median seconds", median(float(r["seconds"]) for r in subset)
    )
for r in read("sweep"):
    assert abs(float(r["sort"]) - float(r["select"])) <= 1e-7
    print("sweep", r["instance"], round(float(r["sort_us"]) / float(r["select_us"]), 2))
for campaign in ("repeat", "long"):
    rr = read(campaign)
    for name in sorted(set(r["instance"] for r in rr)):
        for metric in ["primal", "dual"]:
            data = [
                [
                    float(r[metric])
                    for r in rr
                    if r["build"] == lab and r["instance"] == name and r[metric]
                ]
                for lab in ["base", "edge"]
            ]
            if len(data[0]) != len(data[1]):
                print(campaign, name, metric, "counts", *[len(d) for d in data])
            if all(data) and not close(*map(median, data)):
                print(campaign, name, metric, "median", *map(median, data))
