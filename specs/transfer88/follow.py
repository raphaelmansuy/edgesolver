"""Post-inspection retest of the final binary, kept separate from the blind comparison."""

import csv
import gzip
import json
import sys
from bench88 import HERE, FRESH, DEV, WATCH, PAIRED, bench, jobs, run, effects, source


def follow():
    for n in ["maxgasflow", "transportmoment", "2club200v15p5scn"]:
        for b in [0.5, 1]:
            for t in PAIRED:
                yield n, 0, b, t
    for job in jobs():
        if job[-1] == "edge":
            yield job


def verify(pack):
    rows = list(csv.DictReader((HERE / "final.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), float(r["budget"]), r["tag"]) for r in rows
    ] == list(follow())
    archive = HERE / "final.json.gz"
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    used = set()
    for n, v in (FRESH | DEV).items():
        group = [r for r in rows if r["instance"] == n]
        assert all(r["solver"] == "edge" for r in group)
        used.update(bench.check(source(n), group, v, points, pack, "final88"))
    assert points.keys() == used
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )
    print(len(used), "assignments from", len(rows), "calls")
    controls = [
        r for r in csv.DictReader((HERE / "runs.csv").open()) if r["tag"] == "base"
    ]
    combined = controls + [r for r in rows if r["budget"] == "2"]
    for panel, refs in [("previously held out", FRESH), ("development", DEV)]:
        print(panel)
        bench.score(
            [
                dict(r, solver=r["tag"])
                for r in combined
                if r["instance"] in refs and r["seed"] == "0"
            ],
            refs,
            PAIRED,
        )
        effects(combined, FRESH if refs is FRESH else WATCH)
    for n in [*FRESH, *WATCH]:
        group = {(r["tag"], r["seed"]): r for r in combined if r["instance"] == n}
        print(
            n,
            *(
                f"{t} {metric} " + ",".join(group[t, s][metric] or "-" for s in "012")
                for metric in ("primal", "dual")
                for t in ("base", "edge")
            ),
        )
    for r in rows:
        if r["budget"] != "2":
            print(
                r["instance"],
                r["budget"],
                r["tag"],
                r["primal"] or "-",
                r["dual"],
                r["wall"],
            )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if "--run" in sys.argv:
        run(follow, "final88", "final")
    else:
        verify("--pack" in sys.argv)
