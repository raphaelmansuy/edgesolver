"""Comparison against the previous build and two external solvers."""

import csv
import gzip
import json
import sys
from pathlib import Path
from statistics import median

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "transfer91"))
import bench91 as prior  # noqa: E402

bench = prior.bench
LABELS = bench.LABELS
targets = ("bmoipr2", "nursesched-sprint-hidden09")
related = {
    "nursesched-sprint-late03": "48",
    "nursesched-sprint02": "58",
    "nursesched-medium-hint03": "115",
    "nursesched-medium04": "237",
}
panels = {
    "targets": {n: prior.FRESH[n] for n in targets},
    "related": related,
    "other": {n: v for n, v in (prior.DEV | prior.FRESH).items() if n not in targets},
}
refs = {n: v for panel in panels.values() for n, v in panel.items()}


def source(n):
    if n in related:
        if n == "nursesched-sprint-late03":
            return Path("tmp/89") / (n + ".mps")
        if n == "nursesched-sprint02":
            return Path("tmp/81") / (n + ".mps")
        return Path("tmp/92") / (n + ".mps")
    return prior.source(n)


def jobs():
    for seed in range(3):
        for i, n in enumerate(refs if seed == 0 else targets):
            tags = LABELS if seed == 0 else LABELS[:2]
            for j in range(len(tags)):
                yield n, seed, 2, tags[(i + j + seed) % len(tags)]


def run():
    for tag in LABELS[:2]:
        print(tag, bench.digest(Path("tmp/92") / tag), file=sys.stderr)
    Path("tmp/audit67").mkdir(exist_ok=True)
    for i, (n, seed, sec, t) in enumerate(jobs()):
        start = bench.perf_counter()
        r = bench.solve(
            (n, seed, sec, "edge" if t == "base" else t),
            source(n),
            prefix=f"transfer92-{t}-",
            binary=Path("tmp/92") / t,
        )
        r["wall"] = round(bench.perf_counter() - start, 6)
        r["tag"] = t
        if i == 0:
            out = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
            out.writeheader()
        out.writerow(r)
        sys.stdout.flush()


def verify(pack):
    rows = list(csv.DictReader((HERE / "runs.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["tag"]) for r in rows
    ] == list(jobs())
    archive = HERE / "points.json.gz"
    pts = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    used = set()
    for r in rows:
        assert r["solver"] == ("edge" if r["tag"] == "base" else r["tag"])
        if r["solver"] == "highs" and r["status"] == "Optimal":
            gap = abs(float(r["primal"]) - float(r["dual"])) / max(
                1, abs(float(r["primal"]))
            )
            if gap > 1e-6:
                assert gap <= 1e-4
                print("HiGHS gap stop", r["instance"], gap)
                r["status"] = "gap-stop"
    for n, v in refs.items():
        used.update(
            bench.check(
                source(n),
                [r for r in rows if r["instance"] == n],
                v,
                pts,
                pack,
                "transfer92",
            )
        )
    assert used == pts.keys()
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(pts, sort_keys=True, separators=(",", ":")).encode(), mtime=0
            )
        )
    print(len(used), "assignments verified in", len(rows), "calls")
    for label, panel in {**panels, "overall": refs}.items():
        print(label)
        bench.score(
            [
                dict(r, solver=r["tag"])
                for r in rows
                if r["seed"] == "0" and r["instance"] in panel
            ],
            panel,
            LABELS,
        )
    for t in LABELS[:2]:
        part = [float(r["seconds"]) for r in rows if r["tag"] == t]
        print(
            t,
            "process times",
            "median",
            median(part),
            "max",
            max(part),
            "over 2s",
            sum(x > 2 for x in part),
            "over 2.2s",
            sum(x > 2.2 for x in part),
            "of",
            len(part),
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError
    if "--run" in sys.argv:
        run()
    else:
        verify("--pack" in sys.argv)
