"""Strict two-second process check on original and permuted column systems."""

from run85 import HERE, source, emit, PANEL
from order import prepare, variant
from replay import check, digest
from pathlib import Path
from time import perf_counter
import json
import gzip
import sys
import subprocess
import csv

MODES = ["rows", "columns", "joint84-1", "joint84-2", "joint84-3"]
PROVED = "--proved" in sys.argv
RELEASE = "--release" in sys.argv or PROVED
NAMES = (
    ["k1mushroom", "splice1k1", "hypothyroid-k1", "nw04", "eilA101-2"]
    if RELEASE
    else ["nw04", "eilA101-2"]
)
LIMIT = 1.0 if RELEASE else 1.55
STEM = "final-layout" if PROVED else "delivery" if RELEASE else "layout"


def trial(binary, points):
    for name in NAMES:
        with source(name) as path:
            prepare(name, MODES, path)
            for mode in ["original", *MODES]:
                model = path if mode == "original" else variant(name, mode)
                start = perf_counter()
                try:
                    out = subprocess.run(
                        [binary, model, f"hxTimeLimit={LIMIT}", "hxSeed=0"],
                        timeout=2,
                        capture_output=True,
                        check=True,
                    )
                except subprocess.TimeoutExpired:
                    out = None
                elapsed = perf_counter() - start
                result = (
                    json.loads(out.stdout)
                    if out is not None and elapsed <= 2
                    else {"status": "timeout"}
                )
                if result.get("objective") is not None:
                    points[f"transfer85-{mode}-{name}-2-0-edge"] = {
                        j: x for j, x in result["decisions"].items() if x
                    }
                yield dict(
                    instance=name,
                    sha256=digest(model),
                    seed=0,
                    budget=2,
                    solver="edge",
                    tag=mode,
                    layout=mode,
                    status=result["status"],
                    primal=result.get("objective"),
                    dual=result.get("dual_bound"),
                    seconds=elapsed,
                )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    Path("tmp/71").mkdir(exist_ok=True)
    if RELEASE:
        sys.argv.remove("--proved" if PROVED else "--release")
    archive = HERE / (
        "delivery-points.json.gz" if STEM == "delivery" else STEM + "s.json.gz"
    )
    if len(sys.argv) > 1:
        points = {}
        emit(trial(sys.argv[1], points))
        archive.write_bytes(
            gzip.compress(json.dumps(points, sort_keys=True).encode(), mtime=0)
        )
    else:
        points = json.loads(gzip.decompress(archive.read_bytes()))
        used = set()
        rows = list(csv.DictReader((HERE / (STEM + ".csv")).open()))
        for name in NAMES:
            with source(name) as path:
                prepare(name, MODES, path)
                group = [r for r in rows if r["instance"] == name]
                assert [r["layout"] for r in group] == ["original", *MODES]
                for r in group:
                    assert (
                        r["tag"] == r["layout"]
                        and r["solver"] == "edge"
                        and r["budget"] == "2"
                        and r["seed"] == "0"
                    )
                    if r["layout"] == "original":
                        del r["layout"]
                    if r["status"] != "timeout":
                        assert float(r["seconds"]) <= 2
                used.update(
                    check(path, group, PANEL[name], points, False, "transfer85")
                )
                print(name, [r["status"] for r in group])
        assert len(rows) == len(NAMES) * (1 + len(MODES)) and used == points.keys()
        print(len(used), "points verified")
