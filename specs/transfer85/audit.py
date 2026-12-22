"""Verify the archived release results and the earlier exact partition argument."""

import csv
import gzip
import json
from run85 import HERE, source
from prove import certify
from replay import check
from run85 import PANEL

if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    points = json.loads(gzip.decompress((HERE / "proved.json.gz").read_bytes()))
    rows = list(csv.DictReader((HERE / "proved.csv").open()))
    # Check each finite bound against every available incumbent from all
    # builds and budgets on the original panel, including peer runs.
    groups = {n: [] for n in PANEL}
    for filename in (
        "peers",
        "edge",
        "repeat",
        "release",
        "proved",
        "long",
        "strict",
        "losses",
        "delivery",
        "layout",
        "final-layout",
    ):
        for r in csv.DictReader((HERE / (filename + ".csv")).open()):
            groups[r["instance"]].append(r)
    for n, g in groups.items():
        cap = min((float(r["primal"]) for r in g if r["primal"]), default=float("inf"))
        best = max((float(r["dual"]) for r in g if r["dual"]), default=-float("inf"))
        ref = float(PANEL[n])
        if best > ref + max(1e-6, abs(ref) * 1e-8):
            print(n, "above catalog", ref, "best bound", best, "checked incumbent", cap)
        for r in g:
            if r["dual"]:
                assert float(r["dual"]) <= cap + max(1e-6, abs(cap) * 1e-8), (
                    n,
                    r["dual"],
                    cap,
                )
    print(sum(map(len, groups.values())), "calls across", len(groups), "models")
    for n in ["nw04", "k1mushroom", "splice1k1", "hypothyroid-k1"]:
        with source(n) as path:
            used = check(
                path,
                [r for r in rows if r["instance"] == n],
                PANEL[n],
                points,
                False,
                "transfer85",
            )
            print(n, len(used), "witnesses")
            if n == "nw04":
                certify(path, points["transfer85-provededge-nw04-2-0-edge"])
