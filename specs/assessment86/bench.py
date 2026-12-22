"""Serial, cyclic solver order. Preserve all calls and witnesses, including failures."""

from pathlib import Path
import csv
import gzip
import json
import sys
from time import perf_counter

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "assessment71"))
from replay import check, score, digest  # noqa: E402
from run import solve  # noqa: E402

PANEL = {
    r["instance"]: r["reference"] for r in csv.DictReader((HERE / "panel.csv").open())
}
INDICATORS = {
    n for n in PANEL if b"\nINDICATORS" in (Path("tmp/86") / (n + ".mps")).read_bytes()
}
PANEL = {n: v for n, v in PANEL.items() if n not in INDICATORS}
SOLVERS = ["edge", "highs", "scip"]


def jobs():
    for k, sec in enumerate((2, 5)):
        for i, n in enumerate(PANEL):
            for j in range(3):
                yield n, 0, sec, SOLVERS[(i + j + k) % 3]


def source(n):
    return Path("tmp/86") / (n + ".mps")


def run():
    print(
        "Edge binary SHA-256",
        digest(Path("target/release/edgesolver")),
        file=sys.stderr,
    )
    Path("tmp/audit67").mkdir(exist_ok=True)
    for i, job in enumerate(jobs()):
        start = perf_counter()
        r = solve(job, source(job[0]), prefix="assess86-cold-")
        r["wall"] = round(perf_counter() - start, 6)
        if not i:
            writer = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
            writer.writeheader()
        writer.writerow(r)
        sys.stdout.flush()


def verify(pack):
    rows = list(csv.DictReader((HERE / "runs.csv").open()))
    assert [
        (r["instance"], int(r["seed"]), int(r["budget"]), r["solver"]) for r in rows
    ] == list(jobs())
    archive = HERE / "points.json.gz"
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    used = set()
    for r in rows:
        r["tag"] = "cold"
        if r["solver"] == "highs" and r["status"] == "Optimal":
            gap = abs(float(r["primal"]) - float(r["dual"])) / max(
                1.0, abs(float(r["primal"]))
            )
            if gap > 1e-6:
                assert gap <= 1e-4
                print("HiGHS native gap stop", r["instance"], r["budget"], gap)
                r["status"] = "gap-stop"
    for n, v in PANEL.items():
        used.update(
            check(
                source(n),
                [r for r in rows if r["instance"] == n],
                v,
                points,
                pack,
                "assess86",
            )
        )
    assert points.keys() == used
    for sec in ("2", "5"):
        print("budget", sec)
        score([r for r in rows if r["budget"] == sec], PANEL, SOLVERS)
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
