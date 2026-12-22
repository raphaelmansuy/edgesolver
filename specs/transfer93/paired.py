"""Paired, unrounded outcomes and strict process budget checks."""

from collections import defaultdict
import csv
from bench93 import HERE, panels, LABELS
from score import compare, close

if not __debug__:
    raise RuntimeError("enable assertions")


def read(name):
    data = defaultdict(dict)
    for r in csv.DictReader((HERE / name).open()):
        key = (r["instance"], r["seed"], r["budget"], r.get("layout", ""))
        group = data[key]
        assert r["tag"] not in group
        group[r["tag"]] = r
    for g in data.values():
        assert set(g).issuperset(LABELS[:2])
        assert len({r["sha256"] for r in g.values()}) == 1
    return data


def report(label, groups, peer):
    print(
        label,
        peer,
        len(groups),
        *(compare(groups, peer, k) for k in ("primal", "dual")),
    )


def times(name, data):
    for tag in LABELS[:2]:
        ratios = [(float(g[tag]["seconds"]) / float(k[2]), k) for k, g in data.items()]
        misses = [(round(t, 4), k) for t, k in ratios if t > 1.0]
        print(
            name,
            tag,
            "strict overruns",
            len(misses),
            "of",
            len(ratios),
            "peak ratio",
            round(max(ratios)[0], 4),
        )
        if misses:
            print(misses)


def compare_main(main, label):
    print(label)
    for panel, names in panels.items():
        for tag in LABELS[1:]:
            report(
                panel,
                [g for k, g in main.items() if k[0] in names and k[1] == "0"],
                tag,
            )
    report("all paired", list(main.values()), "base")
    losses(main)
    times(label, main)


def losses(data):
    for k, g in data.items():
        for metric in ("primal", "dual"):
            x, y = g["edge"][metric], g["base"][metric]
            if y and (
                not x
                or (
                    not close(float(x), float(y))
                    and (float(x) > float(y)) == (metric == "primal")
                )
            ):
                print("loss", *k[:3], metric, y, "to", x or "missing")


main = read("runs.csv")
short = read("short.csv")
layouts = read("layout.csv")
print("Outcomes ordered as better / tied / worse / Edge only / peer only / neither")
print("Sample, peer, count, primal, dual")
compare_main(main, "initial")
report("initial short", list(short.values()), "base")
times("initial short", short)
rows = list(csv.DictReader((HERE / "final.csv").open()))
assert len(rows) == len(main) + len(short) == 82
for r in rows:
    group = main if r["budget"] == "2" else short
    key = (r["instance"], r["seed"], r["budget"], "")
    assert group[key]["edge"]["sha256"] == r["sha256"]
    group[key]["edge"] = r
compare_main(main, "retest")
report("final short", list(short.values()), "base")
losses(short)
times("final short", short)
report("layout", list(layouts.values()), "base")
times("layout", layouts)
