"""Derive the five historical losses and compare the remeasured binaries."""

from collections import Counter
import csv
import math
from bench92 import HERE, targets


def table(path, tag):
    return {
        (r["instance"], r["seed"]): r
        for r in csv.DictReader(path.open())
        if r["tag"] == tag
    }


def compare(a, b, key):
    if not a[key] or not b[key]:
        return "gain" if b[key] else "missing" if a[key] else "neither"
    x, y = float(a[key]), float(b[key])
    if math.isclose(x, y, rel_tol=1e-6, abs_tol=1e-6):
        return "tie"
    return "win" if (y < x) == (key == "primal") else "loss"


if not __debug__:
    raise RuntimeError
parent = HERE.parent / "transfer91" / "runs.csv"
hist = table(parent, "base")
old = table(parent, "edge")
cur = table(HERE / "runs.csv", "edge")
base = table(HERE / "runs.csv", "base")
assert base.keys() == cur.keys()
checks = 0
for k in cur:
    if k[0] not in targets:
        continue
    for key in ("primal", "dual"):
        if compare(hist[k], old[k], key) in ("loss", "missing"):
            assert hist[k]["sha256"] == cur[k]["sha256"]
            print(
                *k,
                key,
                hist[k][key],
                old[k][key] or "absent",
                cur[k][key],
                compare(hist[k], cur[k], key),
            )
            assert compare(hist[k], cur[k], key) in ("tie", "win")
            checks += 1
assert checks == 5
for key in ("primal", "dual"):
    c = Counter()
    for k in cur:
        label = compare(base[k], cur[k], key)
        c[label] += 1
        if label in ("loss", "missing"):
            print(key, label, *k, base[k][key], cur[k][key] or "absent")
    print(key, dict(c))
for n in targets:
    assert len({cur[n, s]["primal"] for s in "012"}) == 1
    print(n, "all three candidate objectives match")
