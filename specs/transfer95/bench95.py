"""Loaded-model comparison, cyclic order. Keep separate measurements for every layout."""

import large
import csv
import gzip
import json
import math
from pathlib import Path
import subprocess
import sys
from statistics import median

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "assessment71"))
from replay import check, digest, score, close  # noqa: E402
from order import prepare, variant  # noqa: E402
from run import solve, check_lp  # noqa: E402

if not __debug__:
    raise RuntimeError("enable assertions")

NEW = {
    r["instance"]: r["reference"] for r in csv.DictReader((HERE / "panel.csv").open())
}
assert len(NEW) == 8
TARGET = "opt1217"
LABELS = ["edge", "base", "highs", "scip"]
TMP = Path("tmp/95")
FILES = {"edge": "gates", "base": "parent"}
PREFIX = "transfer95"
LAYOUTS = {
    TARGET: Path("tmp/94/opt1217.mps"),
    **{TARGET + "-" + m: variant(TARGET, m) for m in ("rows", "columns")},
}


def source(n):
    if n == large.NAME:
        return large.SCALED
    return LAYOUTS.get(n, TMP / (n + ".mps"))


def schedule():
    for i, n in enumerate(LAYOUTS):
        for seed in range(3):
            for j in range(4):
                yield (n, seed, 2, LABELS[(i + j + seed) % 4])
    for i, n in enumerate(NEW):
        for j in range(4):
            yield (n, 0, 2, LABELS[(i + j) % 4])


def call(job):
    n, seed, b, s = job
    f = source(n)
    prefix = f"{PREFIX}-{s}-"
    if s not in FILES:
        return solve(job, f, prefix=prefix)
    proc = subprocess.run(
        [TMP / FILES[s], f, str(b), str(seed)],
        capture_output=True,
        text=True,
        check=True,
        timeout=b + 30,
    )
    header, *body = proc.stdout.splitlines()
    t, status, z, lb, nodes = header.split()
    if math.isfinite(float(z)):
        point = {k: float(v) for k, v in (line.split() for line in body)}
        assert len(point) == len(body)
        with gzip.open(f"tmp/audit67/{prefix}{n}-{b}-{seed}-edge.json.gz", "wt") as out:
            json.dump(point, out)
    else:
        z = ""
    return dict(
        instance=n,
        sha256=digest(f),
        seed=seed,
        budget=b,
        solver=s,
        status=status,
        seconds=round(float(t), 6),
        primal=z,
        dual=lb if math.isfinite(float(lb)) else "",
        violation="",
        nodes=nodes,
        detail="",
    )


def run():
    Path("tmp/audit67").mkdir(exist_ok=True)
    for i, job in enumerate(schedule()):
        r = call(job)
        r["tag"] = r["solver"]
        if not i:
            w = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
            w.writeheader()
        w.writerow(r)
        sys.stdout.flush()


def replay(pack):
    data = list(csv.DictReader((HERE / "runs.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["solver"]) for r in data
    ] == list(schedule())
    archive = HERE / "points.json.gz"
    pts = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    used = set()
    for r in data:
        assert r["tag"] == r["solver"]
        if r["status"].lower() == "optimal" and not close(
            float(r["primal"]), float(r["dual"])
        ):
            print("gap stop", r["instance"], r["solver"])
            r["status"] = "gap-stop"
    for n, v in ({n: -16 for n in LAYOUTS} | NEW).items():
        used.update(
            check(
                source(n), [r for r in data if r["instance"] == n], v, pts, pack, PREFIX
            )
        )
    assert pts.keys() == used
    large.check_original(
        [
            (
                pts[
                    f"{PREFIX}-{r['solver']}-{large.NAME}-2-0-{'edge' if r['solver'] == 'base' else r['solver']}"
                ],
                float(r["primal"]),
            )
            for r in data
            if r["instance"] == large.NAME and r["primal"]
        ],
        check_lp,
    )
    print(len(used), "verified plans in", len(data), "calls")
    for n in LAYOUTS:
        for s in LABELS:
            group = [r for r in data if r["instance"] == n and r["solver"] == s]
            print(
                n,
                s,
                "optimal",
                sum(r["status"].lower() == "optimal" for r in group),
                "median",
                median(float(r["seconds"]) for r in group),
                "nodes",
                median(int(r["nodes"]) for r in group),
            )
    score([r for r in data if r["instance"] in NEW], NEW, LABELS)
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(pts, sort_keys=True, separators=(",", ":")).encode(), mtime=0
            )
        )


if __name__ == "__main__":
    Path("tmp/71").mkdir(exist_ok=True)
    prepare(TARGET, source=source(TARGET))
    large.prepare()
    if "--run" in sys.argv:
        run()
    else:
        replay("--pack" in sys.argv)
