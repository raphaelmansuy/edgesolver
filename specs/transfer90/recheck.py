"""Re-run every losing pair (and all three target models) in reverse order."""

import csv
import gzip
import json
import sys
from bench90 import HERE, FRESH, DEV, PAIRED, jobs, run, source, bench


TRIAL = HERE / "trial"
if "--middle" in sys.argv:
    HERE /= "middle"


def direction(a, b, k):
    if not a[k] or not b[k]:
        return int(bool(a[k])) - int(bool(b[k]))
    x, y = float(a[k]), float(b[k])
    if abs(x - y) <= 1e-6 * max(1, abs(x), abs(y)):
        return 0
    return 1 if (x < y) == (k == "primal") else -1


def pairs_in(folder):
    pairs = {}
    for r in csv.DictReader((folder / "runs.csv").open()):
        if r["tag"] in PAIRED:
            pairs.setdefault((r["instance"], r["seed"]), {})[r["tag"]] = r
    assert set(pairs) == {(n, str(s)) for n, s, _, t in jobs() if t in PAIRED}
    assert all(set(p) == set(PAIRED) for p in pairs.values())
    return pairs


def reverse():
    trial = pairs_in(TRIAL)
    for (n, s), p in pairs_in(HERE).items():
        if n in ("rentacar", "dg012142", "loopha13") or any(
            direction(pair["edge"], pair["base"], k) < 0
            for pair in (p, trial[n, s])
            for k in ("primal", "dual")
        ):
            for t in reversed(p):
                yield n, int(s), 2, t


def verify(pack):
    rows = list(csv.DictReader((HERE / "recheck.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["tag"]) for r in rows
    ] == list(reverse())
    arc = HERE / "recheck.json.gz"
    points = {} if pack else json.loads(gzip.decompress(arc.read_bytes()))
    used = set()
    for n in sorted({r["instance"] for r in rows}):
        group = [r for r in rows if r["instance"] == n]
        used.update(
            bench.check(source(n), group, (FRESH | DEV)[n], points, pack, "reverse90")
        )
        for s in sorted({r["seed"] for r in group}):
            a, b = [
                next(r for r in group if r["tag"] == t and r["seed"] == s)
                for t in PAIRED
            ]
            print(
                n,
                s,
                *(direction(a, b, k) for k in ("primal", "dual")),
                *(r[k] or "-" for k in ("primal", "dual") for r in (b, a)),
            )
    assert used == points.keys()
    print(len(used), "assignments from", len(rows), "calls")
    if pack:
        arc.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if "--run" in sys.argv:
        run(
            reverse,
            "reverse90",
            candidate="final" if "--middle" in sys.argv else "release",
        )
    else:
        verify("--pack" in sys.argv)
