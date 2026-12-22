"""Serial, loaded-model comparison. Preserve native status and separate verification."""

import csv
import gzip
import json
import math
import subprocess
import sys
from pathlib import Path
import highspy as hs
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "assessment71"))
from replay import check, score, check_lp, digest, close  # noqa: E402
from run import solve  # noqa: E402

if not __debug__:
    raise RuntimeError("enable assertions")
PANEL = {
    r["instance"]: r["reference"] for r in csv.DictReader((HERE / "panel.csv").open())
}
LABELS = ["edge", "highs", "scip"]
CAP = 5
SUFFIX = ""
if "--long" in sys.argv:
    PANEL = {n: PANEL[n] for n in ("opt1217", "drayage-25-27", "sp97ic")}
    CAP = 20
    SUFFIX = "-long"


def source(n):
    return Path("tmp/94") / (n + ".mps")


def jobs():
    for i, n in enumerate(PANEL):
        for j in range(3):
            yield n, LABELS[(i + j) % 3]


def edge(n):
    f = source(n)
    r = dict(
        instance=n,
        sha256=digest(f),
        seed=0,
        budget=CAP,
        solver="edge",
        status="",
        seconds="",
        primal="",
        dual="",
        violation="",
        nodes="",
        detail="",
    )
    try:
        proc = subprocess.run(
            ["tmp/94/loaded", str(f), str(CAP), "0"],
            capture_output=True,
            text=True,
            timeout=CAP + 30,
            check=True,
        )
        header, *body = proc.stdout.splitlines()
        t, r["status"], pr, lb, r["nodes"] = header.split()
        r["seconds"] = round(float(t), 6)
        if math.isfinite(float(lb)):
            r["dual"] = lb
        if math.isfinite(float(pr)):
            h = hs.Highs()
            h.silent()
            assert h.readModel(str(f)) != hs.HighsStatus.kError
            p = h.getLp()
            point = dict(line.split() for line in body)
            assert len(point) == len(body) and point.keys() <= set(p.col_names_)
            x = np.array([float(point.get(j, 0)) for j in p.col_names_])
            r["violation"] = check_lp(p, x, float(pr))
            with gzip.open(
                f"tmp/audit67/assessment94-edge-{n}-{CAP}-0-edge.json.gz", "wt"
            ) as out:
                json.dump({k: float(v) for k, v in point.items()}, out)
            if r["violation"] <= 1e-6:
                r["primal"] = pr
            else:
                r["status"] = "Rejected/" + r["status"]
    except Exception as err:
        r["status"] = "Error/" + r["status"]
        r["detail"] = repr(err)[:300]
    return r


def run():
    Path("tmp/audit67").mkdir(exist_ok=True)
    for i, (n, t) in enumerate(jobs()):
        r = (
            edge(n)
            if t == "edge"
            else solve((n, 0, CAP, t), source(n), prefix=f"assessment94-{t}-")
        )
        r["tag"] = t
        if i == 0:
            w = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
            w.writeheader()
        w.writerow(r)
        sys.stdout.flush()


def verify(pack):
    rows = list(csv.DictReader((HERE / f"runs{SUFFIX}.csv").open()))
    assert [(r["instance"], r["solver"]) for r in rows] == list(jobs())
    path = HERE / f"points{SUFFIX}.json.gz"
    pts = {} if pack else json.loads(gzip.decompress(path.read_bytes()))
    used = set()
    for r in rows:
        assert r["budget"] == str(CAP) and r["seed"] == "0" and r["solver"] == r["tag"]
        if r["status"].lower() == "optimal" and not close(
            float(r["primal"]), float(r["dual"])
        ):
            print("native gap stop", r["instance"], r["solver"])
            r["status"] = "gap-stop"
    for n, v in PANEL.items():
        used.update(
            check(
                source(n),
                [r for r in rows if r["instance"] == n],
                v,
                pts,
                pack,
                "assessment94",
            )
        )
    assert used == pts.keys()
    if pack:
        path.write_bytes(
            gzip.compress(
                json.dumps(pts, sort_keys=True, separators=(",", ":")).encode(), mtime=0
            )
        )
    print(len(used), "verified plans in", len(rows), "calls")
    score(rows, PANEL, LABELS)


if __name__ == "__main__":
    if "--run" in sys.argv:
        run()
    else:
        verify("--pack" in sys.argv)
