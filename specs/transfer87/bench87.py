"""Paired, serial comparison. Each published plan must pass two independent readers."""

import csv
import gzip
import json
import sys
from pathlib import Path
from time import perf_counter

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "assessment86"))
from bench import PANEL as DEV, solve, check, score, digest  # noqa: E402

FRESH = {
    r["instance"]: r["reference"] for r in csv.DictReader((HERE / "panel.csv").open())
}
# Preserve the frozen list. The official instance detail page corrects
# the scale of one collection-table entry. Applied to every solver.
assert FRESH["maxgasflow"] == "-44565819157.51"
FRESH["maxgasflow"] = "-44565819.31886"
assert len(DEV) == 8 and len(FRESH) == 12 and DEV.keys().isdisjoint(FRESH)
LABELS = ["edge", "base", "highs", "scip"]


def source(n):
    return Path("tmp/86" if n in DEV else "tmp/87") / (n + ".mps")


def jobs():
    for i, n in enumerate([*FRESH, *DEV]):
        for j in range(4):
            yield n, 0, 2, LABELS[(i + j) % 4]


def repeats():
    for seed in [1, 2]:
        for i, n in enumerate([*FRESH, "ger50_17_trans", "beavma"]):
            for j in range(2):
                yield n, seed, 2, LABELS[(i + j + seed) % 2]


def run(schedule):
    Path("tmp/audit67").mkdir(exist_ok=True)
    for t in LABELS[:2]:
        print(t, digest(Path("tmp/87") / t), file=sys.stderr)
    for i, (n, seed, sec, t) in enumerate(schedule()):
        start = perf_counter()
        r = solve(
            (n, seed, sec, "edge" if t == "base" else t),
            source(n),
            prefix=f"transfer87-{t}-",
            binary=Path("tmp/87") / t,
        )
        r["wall"] = round(perf_counter() - start, 6)
        r["tag"] = t
        if i == 0:
            w = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
            w.writeheader()
        w.writerow(r)
        sys.stdout.flush()


def verify(pack):
    rows = list(csv.DictReader((HERE / "runs.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["tag"]) for r in rows
    ] == list(jobs())
    extra = list(csv.DictReader((HERE / "repeat.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["tag"]) for r in extra
    ] == list(repeats())
    rows.extend(extra)
    archive = HERE / "points.json.gz"
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    used = set()
    for r in rows:
        assert r["solver"] == ("edge" if r["tag"] == "base" else r["tag"])
        if r["solver"] == "highs" and r["status"] == "Optimal":
            gap = abs(float(r["primal"]) - float(r["dual"])) / max(
                1.0, abs(float(r["primal"]))
            )
            if gap > 1e-6:
                assert gap <= 1e-4
                print("HiGHS gap stop", r["instance"], gap)
                r["status"] = "gap-stop"
    for panel, refs in [("held out", FRESH), ("development", DEV)]:
        print(panel)
        for n, v in refs.items():
            used.update(
                check(
                    source(n),
                    [r for r in rows if r["instance"] == n],
                    v,
                    points,
                    pack,
                    "transfer87",
                )
            )
        part = [
            dict(r, solver=r["tag"])
            for r in rows
            if r["instance"] in refs and r["seed"] == "0"
        ]
        score(part, refs, LABELS)
    for seed in ("1", "2"):
        print("held out seed", seed)
        score(
            [
                dict(r, solver=r["tag"], seed="0")
                for r in extra
                if r["instance"] in FRESH and r["seed"] == seed
            ],
            FRESH,
            LABELS[:2],
        )
    assert points.keys() == used
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    print(len(used), "assignments from", len(rows), "calls")


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if "--run" in sys.argv:
        run(repeats if "--repeat" in sys.argv else jobs)
    else:
        verify("--pack" in sys.argv)
