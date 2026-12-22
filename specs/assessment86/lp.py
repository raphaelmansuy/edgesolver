"""Compare preloaded continuous relaxations on the historical 31 inputs."""

import csv
import math
import sys
from pathlib import Path
from statistics import median
import subprocess
from time import perf_counter
import highspy as hs
import numpy as np

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "roadmap"))
from campaign import check_lp, digest, linear_models  # noqa:E402


def prepare(src):
    path = Path("tmp/86/relaxed") / src.name
    path.parent.mkdir(exist_ok=True)
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(src)) != hs.HighsStatus.kError
    n = h.getNumCol()
    assert (
        h.changeColsIntegrality(
            n, np.arange(n, dtype=np.int32), np.zeros(n, dtype=np.uint8)
        )
        == hs.HighsStatus.kOk
    )
    assert h.writeModel(str(path)) != hs.HighsStatus.kError
    return path


def run():
    refs = {
        r["instance"]: r["sha256"]
        for r in csv.DictReader((HERE.parent / "roadmap/lp.csv").open())
    }
    w = csv.writer(sys.stdout, lineterminator="\n")
    w.writerow("instance sha256 trial solver status seconds objective error".split())
    for i, (name, src) in enumerate(linear_models().items()):
        path = prepare(src)
        sha = digest(path)
        assert sha == refs[name], name
        for t in range(3):
            for lab in ["edge", "highs"] if (i + t) % 2 == 0 else ["highs", "edge"]:
                h = hs.Highs()
                h.silent()
                assert h.readModel(str(path)) != hs.HighsStatus.kError
                p = h.getLp()
                assert p.sense_ == hs.ObjSense.kMinimize and not p.integrality_
                if lab == "highs":
                    for key, v in [
                        ("time_limit", 2.0),
                        ("threads", 4),
                        ("random_seed", 0),
                    ]:
                        assert h.setOptionValue(key, v) == hs.HighsStatus.kOk
                    start = perf_counter()
                    h.run()
                    elapsed = perf_counter() - start
                    status = h.modelStatusToString(h.getModelStatus())
                    z = (
                        h.getObjectiveValue()
                        if h.getInfo().primal_solution_status == 2
                        else math.nan
                    )
                    x = np.array(h.getSolution().col_value)
                else:
                    lines = subprocess.check_output(
                        ["tmp/86/lp", path], text=True, timeout=32
                    ).splitlines()
                    elapsed, status, z, _ = lines[0].split()
                    z = float(z)
                    values = dict(s.split() for s in lines[1:])
                    assert values.keys() <= set(p.col_names_)
                    x = np.array([float(values.get(j, 0)) for j in p.col_names_])
                err = check_lp(p, x, z) if math.isfinite(z) else None
                w.writerow([name, sha, t, lab, status, elapsed, z, err])
                sys.stdout.flush()


def verify():
    data = list(csv.DictReader((HERE / "lp.csv").open()))
    names = set(r["instance"] for r in data)
    assert len(data) == 186 and len(names) == 31
    ratios = []
    for lab in ["edge", "highs"]:
        group = [r for r in data if r["solver"] == lab]
        print(
            lab,
            "optimal statuses",
            sum(r["status"] == "Optimal" for r in group),
            "residual <= 1e-6",
            sum(bool(r["error"]) and float(r["error"]) <= 1e-6 for r in group),
        )
    for n in sorted(names):
        g = [r for r in data if r["instance"] == n]
        assert {(r["solver"], r["trial"]) for r in g} == {
            (s, str(t)) for s in ["edge", "highs"] for t in range(3)
        }
        if any(
            r["status"] != "Optimal" or not r["error"] or float(r["error"]) > 1e-6
            for r in g
        ):
            print(
                "outside common set",
                n,
                [
                    (r["solver"], r["status"], r["error"])
                    for r in g
                    if r["status"] != "Optimal"
                    or not r["error"]
                    or float(r["error"]) > 1e-6
                ],
            )
            continue
        assert all(
            math.isclose(
                float(r["objective"]),
                float(g[0]["objective"]),
                abs_tol=1e-6,
                rel_tol=1e-6,
            )
            for r in g
        )
        e, h = [
            median(float(r["seconds"]) for r in g if r["solver"] == s)
            for s in ["edge", "highs"]
        ]
        ratios.append(e / h)
    print(
        "common",
        len(ratios),
        "Edge faster",
        sum(x < 1 for x in ratios),
        "median Edge / HiGHS",
        round(median(ratios), 3),
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    run() if "--run" in sys.argv else verify()
