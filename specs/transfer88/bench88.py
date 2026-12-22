"""Run the frozen comparison and replay all saved assignments."""

import csv
import gzip
import json
from statistics import mean
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "transfer87"))
import bench87 as bench  # noqa: E402

FRESH = {
    r["instance"]: r["reference"] for r in csv.DictReader((HERE / "panel.csv").open())
}
DEV = bench.FRESH | {
    n: bench.DEV[n] for n in ("ger50_17_trans", "beavma", "arki001", "ci-s4")
}


def source(n):
    return Path(
        "tmp/88" if n in FRESH else "tmp/87" if n in bench.FRESH else "tmp/86"
    ) / (n + ".mps")


LABELS = bench.LABELS
PAIRED = LABELS[:2]
WATCH = {
    k: DEV[k]
    for k in (
        "maxgasflow",
        "ab69-40-100",
        "2club200v15p5scn",
        "nsrand-ipx",
        "core2536-691",
        "air04",
        "ger50_17_trans",
    )
}
assert len(FRESH) == 9 and FRESH.keys().isdisjoint(DEV)


def jobs():
    for seed in (0, 1, 2):
        for i, n in enumerate([*FRESH, *(DEV if seed == 0 else WATCH)]):
            labels = LABELS if n in FRESH and seed == 0 else PAIRED
            for j in range(len(labels)):
                yield n, seed, 2, labels[(i + j + seed) % len(labels)]


def run(schedule=jobs, prefix="transfer88", candidate="edge"):
    for t in (candidate, "base"):
        print(t, bench.digest(Path("tmp/88") / t), file=sys.stderr)
    Path("tmp/audit67").mkdir(exist_ok=True)
    for i, (n, seed, sec, t) in enumerate(schedule()):
        start = bench.perf_counter()
        r = bench.solve(
            (n, seed, sec, "edge" if t == "base" else t),
            source(n),
            prefix=f"{prefix}-{t}-",
            binary=Path("tmp/88") / (candidate if t == "edge" else t),
        )
        r["wall"] = round(bench.perf_counter() - start, 6)
        r["tag"] = t
        if i == 0:
            out = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
            out.writeheader()
        out.writerow(r)
        sys.stdout.flush()


def effects(rows, refs):
    groups = {(r["instance"], r["tag"], r["seed"]): r for r in rows}
    for metric in ("primal", "dual"):

        def error(n, t, s):
            r = groups[n, t, s]
            v = float(refs[n])
            return (
                min(1.0, abs(float(r[metric]) - v) / max(1.0, abs(v)))
                if r[metric]
                else 1.0
            )

        values = {
            t: {n: mean(error(n, t, s) for s in "012") for n in refs} for t in PAIRED
        }
        best = max(refs, key=lambda n: values["base"][n] - values["edge"][n])
        for t, v in values.items():
            print(
                metric,
                t,
                round(mean(v.values()), 7),
                "without",
                best,
                round(mean(a for n, a in v.items() if n != best), 7),
            )
    for t in PAIRED:
        part = [r for r in rows if r["instance"] in refs and r["tag"] == t]
        print(
            t,
            "plans",
            sum(bool(r["primal"]) for r in part),
            "calls",
            len(part),
            "wall over 110%",
            sum(float(r["wall"]) > 2.2 for r in part),
        )


def verify(pack):
    rows = list(csv.DictReader((HERE / "runs.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["tag"]) for r in rows
    ] == list(jobs())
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
    for n, v in (FRESH | DEV).items():
        used.update(
            bench.check(
                source(n),
                [r for r in rows if r["instance"] == n],
                v,
                points,
                pack,
                "transfer88",
            )
        )
    assert points.keys() == used
    for panel, refs, labels in [
        ("held out", FRESH, LABELS),
        ("development", DEV, PAIRED),
    ]:
        print(panel)
        bench.score(
            [
                dict(r, solver=r["tag"])
                for r in rows
                if r["instance"] in refs and r["seed"] == "0"
            ],
            refs,
            labels,
        )
        print("three seeds", panel if refs is FRESH else "regression subset")
        effects(rows, FRESH if refs is FRESH else WATCH)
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
        run()
    else:
        verify("--pack" in sys.argv)
