"""Reproduce the evidence without importing a solver."""

import csv
import math
import statistics
from collections import Counter
from pathlib import Path

HERE = Path(__file__).resolve().parent
SOLVERS = ["edge", "highs", "scip"]


def read(name):
    with (HERE / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def close(a, b):
    return math.isclose(a, b, rel_tol=1e-6, abs_tol=1e-6)


def compare(rows, peer, metric):
    counts = Counter()
    for r in rows:
        a, b = r["edge"][metric], r[peer][metric]
        if not a or not b:
            counts["edge only" if a else "peer only" if b else "neither"] += 1
        else:
            x, y = float(a), float(b)
            counts[
                "T" if close(x, y) else "W" if (x < y) == (metric == "primal") else "L"
            ] += 1
    return "/".join(
        str(counts[k]) for k in ["W", "T", "L", "edge only", "peer only", "neither"]
    )


def report(data, refs):
    rows = [r for (n, _), r in data.items() if refs.get(n) != "Infeasible"]
    assert all(set(r) == set(SOLVERS) for r in data.values())
    for s in SOLVERS:
        gaps = []
        times = []
        dualgaps = []
        counts = Counter()
        for (name, _), group in data.items():
            r = group[s]
            status = r["status"].lower()
            assert not status.startswith(("error", "rejected"))
            times.append(float(r["seconds"]))
            if refs.get(name) == "Infeasible":
                assert not r["primal"] and status != "optimal"
                counts["infeasible"] += status == "infeasible"
                continue
            assert status != "infeasible"
            z = float(r["primal"]) if r["primal"] else None
            lb = float(r["dual"]) if r["dual"] else None
            assert all(math.isfinite(v) for v in [lb, z] if v is not None)
            counts["point"] += z is not None
            counts["bound"] += lb is not None
            counts["optimal"] += status == "optimal"
            upper = [float(q["primal"]) for q in group.values() if q["primal"]]
            if name in refs:
                ref = float(refs[name])
                upper.append(ref)
                counts["references"] += 1
                if z is not None:
                    counts["match"] += close(z, ref)
                    gaps.append(abs(z - ref) / max(1, abs(ref)))
                if lb is not None:
                    dualgaps.append((ref - lb) / max(1, abs(ref)))
            if lb is not None and upper:
                assert lb <= min(upper) or close(lb, min(upper)), (
                    name,
                    s,
                    lb,
                    min(upper),
                )
        print(
            s,
            dict(counts),
            "within 1%, 5%",
            *[sum(g <= t for g in gaps) for t in [0.01, 0.05]],
            "dual within 1%, 5%",
            *[sum(g <= t for g in dualgaps) for t in [0.01, 0.05]],
            "max seconds",
            max(times),
        )
    for p in SOLVERS[1:]:
        print(p, *[m + " " + compare(rows, p, m) for m in ["primal", "dual"]])


def panel(rows):
    refs = {r["instance"]: r["reference"] for r in read("panel")}
    d = {}
    for r in rows:
        group = d.setdefault((r["instance"], r["seed"]), {})
        assert r["solver"] not in group and r["instance"] in refs
        group[r["solver"]] = r
        assert len({q["sha256"] for q in group.values()}) == 1
    assert len(d) == 14
    report(d, refs)


def main():
    if not __debug__:
        raise RuntimeError("Enable assertions")
    raw = read("results")
    assert len(raw) == 126
    for sec, seed in [("2", "0"), ("2", "1"), ("10", "0")]:
        print("Fresh", sec, seed)
        panel([r for r in raw if r["budget"] == sec and r["seed"] == seed])
    print("Serial")
    panel([r for r in read("serial") if r["test"] == "serial"])
    print("Development")
    refs = {
        r["instance"]: r["miplib_benchmark_objective"]
        for r in read("../assessment/reference")
    }
    refs.update({"markshare2": 1, "neos5": 15, "assign1-5-8": 212, "timtab1": 764772})
    d = {}
    for label in ["all0", "all1", "check20", "check21"]:
        for r in read("../unseen/" + label):
            d[r["instance"], r["seed"]] = {
                s: dict(
                    status=r[p + "_status"],
                    seconds=r[p + "_s"],
                    primal=r[p],
                    dual=r[p + "_lb"],
                )
                for s, p in zip(SOLVERS, ["swap66", "highs", "scip"], strict=True)
            }
    assert len(d) == 70
    print("unreferenced", set(n for n, _ in d) - refs.keys())
    report(d, refs)
    order = read("order")
    d = {}
    for r in order:
        d.setdefault(r["instance"], {})[r["order"]] = r
    assert len(d) == 12 and len(order) == 36
    print("Order, shuffled vs original")
    for k in ["67", "68"]:
        rows = [{"edge": v[k], "base": v["0"]} for v in d.values()]
        print(k, compare(rows, "base", "primal"), compare(rows, "base", "dual"))
    shop = read("../roadmap/shop")
    for k in ["before", "after", "cp"]:
        t = [float(r[k + "_s"]) for r in shop]
        print(
            k,
            statistics.median(t),
            max(t),
            sum(x > 1.1 for x in t),
            Counter(r[k + "_status"] for r in shop),
        )
        print(
            "vs cp",
            Counter(
                (float(r[k]) > float(r["cp"])) - (float(r[k]) < float(r["cp"]))
                for r in shop
            ),
        )


if __name__ == "__main__":
    main()
