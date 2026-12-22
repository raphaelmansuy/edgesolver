"""Check all original-space assignments, paired cohorts and independent lower bounds."""

import csv
import gzip
import json
import sys
from run83 import HERE, PANEL, NEW, TARGETS, jobs, source, DEV
from replay import check, score


def main(pack):
    build = "edge"
    archive = HERE / "points.json.gz"
    points = {} if pack else json.loads(gzip.decompress(archive.read_bytes()))
    labels = ["edge", "base", "highs", "scip"]
    rows = []
    for file, builds in [(build, [build]), ("peers", labels[1:])]:
        panel = list(csv.DictReader((HERE / (file + ".csv")).open()))
        assert [
            (r["build"], r["instance"], int(r["seed"]), int(r["budget"]), r["layout"])
            for r in panel
        ] == list(jobs(builds))
        for r in panel:
            lab = r["build"]
            assert r["tag"] == lab + r["layout"] and r["solver"] == (
                "edge" if lab == "base" else lab
            )
            if r["status"] == "Error/" and r["detail"].startswith("TimeoutExpired("):
                assert (
                    not r["primal"]
                    and not r["dual"]
                    and float(r["seconds"]) >= int(r["budget"]) + 30
                )
                print("external timeout", lab, r["instance"], r["seconds"])
                r["status"] = "external-timeout"
            if not r["layout"]:
                del r["layout"]
            if (
                lab == "highs"
                and r["status"] == "Optimal"
                and abs(float(r["primal"]) - float(r["dual"])) > 1e-6
            ):
                assert abs(float(r["primal"]) - float(r["dual"])) <= 1e-4 * abs(
                    float(r["primal"])
                )
                print("HiGHS native gap stop", r["instance"], r["primal"], r["dual"])
                r["status"] = "gap-limit"
            rows.append(dict(r, solver="edge" if lab == build else lab))
    for names, budget in [
        (PANEL, 2),
        (NEW, 2),
        ({n: v for n, v in NEW.items() if n != "rail507"}, 2),
        (DEV, 2),
        ({n: PANEL[n] for n in TARGETS}, 10),
    ]:
        group = [
            r
            for r in rows
            if r["instance"] in names
            and r["seed"] == "0"
            and int(r["budget"]) == budget
            and "layout" not in r
        ]
        print("panel", len(names), budget, "seconds")
        score(group, names, labels)
        print(
            "wall within budget",
            [
                (
                    lab,
                    sum(
                        float(r["wall"]) <= budget for r in group if r["solver"] == lab
                    ),
                )
                for lab in labels
            ],
        )
    for seed in ("1", "2"):
        print("new families 2s seed", seed)
        score([dict(r, seed="0") for r in rows if r["seed"] == seed], NEW, labels)
    used = set()
    for n, v in PANEL.items():
        group = [r for r in rows if r["instance"] == n]
        used.update(check(source(n), group, v, points, pack, "transfer83"))
    assert points.keys() == used
    print(len(used), "assignments from", len(rows), "calls")
    if pack:
        archive.write_bytes(
            gzip.compress(
                json.dumps(points, sort_keys=True, separators=(",", ":")).encode(),
                mtime=0,
            )
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--pack" in sys.argv)
