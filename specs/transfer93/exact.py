"""Check every returned integer coordinate and row exactly on both cut targets."""

from bench93 import HERE, source
import csv
import gzip
import json
import math
import highspy as hs

if not __debug__:
    raise RuntimeError("enable assertions")


def integer(v):
    assert float(v).is_integer()
    return int(v)


def check(p, point, objective):
    assert len(set(p.col_names_)) == p.num_col_
    assert point.keys() <= set(p.col_names_)
    assert p.sense_ == hs.ObjSense.kMinimize
    assert all(t == hs.HighsVarType.kInteger for t in p.integrality_)
    a = p.a_matrix_
    assert a.format_ == hs.MatrixFormat.kColwise
    costs = p.col_cost_
    sums = [0] * p.num_row_
    z = integer(p.offset_)
    lo, hi = p.col_lower_, p.col_upper_
    ptr, ix, v = a.start_, a.index_, a.value_
    for j, name in enumerate(p.col_names_):
        x = integer(point.get(name, 0))
        assert lo[j] <= x <= hi[j]
        z += x * integer(costs[j])
        if x:
            for k in range(ptr[j], ptr[j + 1]):
                sums[ix[k]] += x * integer(v[k])
    assert z == integer(float(objective))
    for left, activity, right in zip(p.row_lower_, sums, p.row_upper_, strict=True):
        if math.isfinite(left):
            assert integer(left) <= activity
        if math.isfinite(right):
            assert activity <= integer(right)


for n in ["manna81", "neos-820879"]:
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(n))) == hs.HighsStatus.kOk
    p = h.getLp()
    checked = 0
    for name, archive, prefix in [
        ("runs", "points", "transfer93"),
        ("final", "final", "final93"),
        ("short", "short", "short93"),
        ("layout", "layout", "perm93"),
    ]:
        pts = json.loads(gzip.decompress((HERE / (archive + ".json.gz")).read_bytes()))
        for r in csv.DictReader((HERE / (name + ".csv")).open()):
            if r["instance"] != n or r["tag"] != "edge" or not r["primal"]:
                continue
            pre = prefix + "-" + r["layout"] if name == "layout" else prefix
            key = f"{pre}-edge-{n}-{r['budget']}-{r['seed']}-edge"
            check(p, pts[key], r["primal"])
            checked += 1
    print(n, checked, "exact integer assignments")
    assert checked
