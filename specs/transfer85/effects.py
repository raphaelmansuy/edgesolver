"""Ablations and dependence on a single structural class."""

import csv
from statistics import median
from run85 import HERE, PANEL, TARGETS, NEW
from replay import score
from score import compare


def rows(name):
    return list(csv.DictReader((HERE / (name + ".csv")).open()))


def stages():
    data = rows("stages")
    assert len(data) == 399
    times = {}
    for n in PANEL:
        group = [r for r in data if r["instance"] == n]
        assert len({r["fingerprint"] for r in group}) == 1
        times[n] = {}
        for label in ["old", "matrix", "new"]:
            g = [r for r in group if r["build"] == label]
            assert [int(r["trial"]) for r in g] == list(range(3 if n in TARGETS else 1))
            times[n][label] = median(int(r["parse_us"]) for r in g) / 1000
    for panel in (PANEL, TARGETS, NEW):
        print(
            len(panel),
            "sum median parse ms",
            *[
                round(sum(times[n][label] for n in panel), 2)
                for label in ("old", "matrix", "new")
            ],
        )
        for a, b in [("old", "matrix"), ("matrix", "new"), ("old", "new")]:
            ratios = [times[n][a] / times[n][b] for n in panel]
            print(
                a,
                b,
                "median ratio",
                round(median(ratios), 3),
                "faster",
                sum(r > 1 for r in ratios),
            )


def kernel():
    data = rows("fixed")
    assert len(data) == 92
    ratios = []
    for n in TARGETS:
        g = [r for r in data if r["instance"] == n]
        assert [r["build"] for r in g] == ["old", "new", "new", "old"]
        assert all(r["iters"] == "40" for r in g)
        if g[0]["shortcut"] == "false":
            assert all(
                len({r[k] for r in g}) == 1
                for k in ("primal_res", "dual_res", "safe_bound")
            )
        else:
            old, new = [
                median(int(r["time_us"]) for r in g if r["build"] == lab)
                for lab in ("old", "new")
            ]
            print(
                n,
                "fixed microseconds",
                old,
                new,
                "change in bound",
                float(g[1]["safe_bound"]) - float(g[0]["safe_bound"]),
            )
            ratios.append(old / new)
    print("shortcut median ratio", round(median(ratios), 3))
    for lab in ("old", "new"):
        g = [r for r in rows("deadline") if r["build"] == lab]
        print(
            lab,
            "100 ms request, median ms",
            median(int(r["time_us"]) for r in g) / 1000,
            "zero iterations",
            sum(int(r["iters"]) == 0 for r in g),
        )
    for lab in ("base", "edge"):
        g = [r for r in rows("strict") if r["build"] == lab]
        print(
            lab,
            "strict calls",
            len(g),
            "returned",
            sum(r["status"] != "timeout" for r in g),
            "points",
            sum(bool(r["primal"]) for r in g),
        )


def sensitivity():
    data = rows("proved")
    other = {
        n: v
        for n, v in PANEL.items()
        if n not in ("hypothyroid-k1", "splice1k1", "k1mushroom")
    }
    score(
        [dict(r, solver=r["build"]) for r in data if r["instance"] in other],
        other,
        ["edge", "base"],
    )
    for metric in ("primal", "dual"):
        for n in other:
            pair = {r["build"]: r for r in data if r["instance"] == n}
            if "1" in compare([pair], "base", metric).split("/")[2:5:2]:
                print(
                    "loss",
                    metric,
                    n,
                    pair["base"][metric],
                    pair["edge"][metric] or "missing",
                )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    stages()
    kernel()
    sensitivity()
