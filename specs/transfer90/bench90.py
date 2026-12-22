"""Run the frozen comparison and replay all saved assignments."""

import csv
import gzip
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "transfer89"))
import bench89 as prior  # noqa: E402

bench = prior.bench
panel = list(csv.DictReader((HERE / "panel.csv").open()))
FRESH = {r["instance"]: r["reference"] for r in panel}
UNSEEN = {r["instance"]: r["reference"] for r in panel if r["overlap"] == "0"}
history = prior.FRESH | prior.DEV
DEV = {
    n: history[n]
    for n in (
        "rentacar",
        "dg012142",
        "loopha13",
        "Test3",
        "blend2",
        "nsrand-ipx",
        "ger50_17_trans",
        "dolom1",
        *prior.WATCH,
    )
}
WATCH = DEV
LABELS = bench.LABELS
PAIRED = LABELS[:2]
assert len(FRESH) == 8 and FRESH.keys().isdisjoint(DEV)


def source(n):
    return Path("tmp/90") / (n + ".mps") if n in FRESH else prior.source(n)


def jobs():
    for seed in (0, 1, 2):
        for i, n in enumerate([*DEV, *FRESH]):
            labels = LABELS if seed == 0 or n == "rentacar" else PAIRED
            for j in range(len(labels)):
                yield n, seed, 2, labels[(i + j + seed) % len(labels)]


def run(schedule=jobs, prefix="transfer90", candidate="edge"):
    for t in (candidate, "base"):
        print(t, bench.digest(Path("tmp/90") / t), file=sys.stderr)
    Path("tmp/audit67").mkdir(exist_ok=True)
    for i, (n, seed, sec, t) in enumerate(schedule()):
        start = bench.perf_counter()
        r = bench.solve(
            (n, seed, sec, "edge" if t == "base" else t),
            source(n),
            prefix=f"{prefix}-{t}-",
            binary=Path("tmp/90") / (candidate if t == "edge" else t),
        )
        r["wall"] = round(bench.perf_counter() - start, 6)
        r["tag"] = t
        if i == 0:
            out = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
            out.writeheader()
        out.writerow(r)
        sys.stdout.flush()


effects = prior.effects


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
                "transfer90",
            )
        )
    assert points.keys() == used
    for panel, refs, labels in [
        ("held out", FRESH, LABELS),
        ("development", DEV, LABELS),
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
    print("no historical family overlap")
    effects(rows, UNSEEN)
    from statistics import median

    for n in WATCH:
        for t in PAIRED:
            group = [r for r in rows if r["instance"] == n and r["tag"] == t]
            print(
                n,
                t,
                *(
                    median(
                        float(r[m])
                        if r[m]
                        else (float("inf") if m == "primal" else -float("inf"))
                        for r in group
                    )
                    for m in ("primal", "dual")
                ),
            )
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
