"""Separate availability from common-case quality. No additional search."""

import csv
from statistics import median
import sys
from pathlib import Path

here = Path(__file__).resolve().parent
sys.path.insert(0, str(here.parent / "audit67"))
from score import close, compare  # noqa: E402


def rows(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def contrast(label, data):
    solvers = ("edge", "highs", "scip")
    groups = {}
    for r in data:
        bucket = groups.setdefault(r["instance"], {})
        assert r["solver"] not in bucket
        bucket[r["solver"]] = r
    assert all(
        set(g) == set(solvers) and len({r["sha256"] for r in g.values()}) == 1
        for g in groups.values()
    )
    print(label, len(groups))
    for s in solvers:
        part = [g[s] for g in groups.values()]
        times = [float(r["seconds"]) for r in part]
        print(
            s,
            "plans/bounds",
            *(sum(bool(r[m]) for r in part) for m in ("primal", "dual")),
            "median/max",
            round(median(times), 6),
            max(times),
            "late/>110%",
            *(
                sum(t > factor * float(r["budget"]) for t, r in zip(times, part))
                for factor in (1, 1.1)
            ),
        )
    for metric, pick in (("primal", min), ("dual", max)):
        for s in solvers[1:]:
            print(metric, s, compare(groups.values(), s, metric))
        for s in solvers:
            leaders = []
            for n, g in groups.items():
                peers = [
                    float(g[k][metric]) for k in solvers if k != s and g[k][metric]
                ]
                if g[s][metric]:
                    v = float(g[s][metric])
                    if not peers or (
                        not close(v, pick(peers)) and pick(v, *peers) == v
                    ):
                        leaders.append(n)
            print(metric, "unique best or only", s, *leaders)


if __name__ == "__main__":
    earlier = here.parent / "transfer93"
    new = {r["instance"] for r in rows(earlier / "panel.csv")}
    sample = [
        r
        for file, labels in [("final", {"edge"}), ("runs", {"highs", "scip"})]
        for r in rows(earlier / (file + ".csv"))
        if r["tag"] in labels and r["seed"] == "0" and r["budget"] == "2"
    ]
    for b in (False, True):
        contrast(
            "93 new" if b else "93 familiar",
            [r for r in sample if (r["instance"] in new) == b],
        )
    fresh = rows(here / "runs.csv")
    contrast("94 loaded", fresh)
    contrast(
        "94 loaded, disregard results after 5.5s",
        [
            dict(r, primal="", dual="") if float(r["seconds"]) > 5.5 else r
            for r in fresh
        ],
    )
    contrast("94 follow-up", rows(here / "runs-long.csv"))
