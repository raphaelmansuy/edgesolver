"""Independent exact lower bounds on the HiGHS import. Reuse earlier witnesses."""

import csv
import gzip
import json
import math
import runpy
import sys
from fractions import Fraction
import highspy as hs
from bench93 import HERE, fresh, refs, source, bench

import prove
import domains
import outflow
from order import variant, signature as model_signature


archive = HERE / "prices.json.gz"


def model(n):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(n))) != hs.HighsStatus.kError
    h.setOptionValue("threads", 1)
    h.setOptionValue("solve_relaxation", True)
    return h, h.getLp()


def discover():
    data = json.loads(gzip.decompress(archive.read_bytes())) if archive.exists() else {}
    for n in fresh:
        if n in data:
            continue
        print(n, flush=True)
        h, p = model(n)
        h.setOptionValue("time_limit", 45.0)
        try:
            node = prove.tree(p, h, 0, {})
        except (ArithmeticError, AssertionError):
            node = [[0] * p.num_row_]
            prove.price(p, node[0])
        data[n] = [bench.digest(source(n)), node]
        print(n, float(prove.verify(p, node, {})), flush=True)
        archive.write_bytes(
            gzip.compress(json.dumps(data, separators=(",", ":")).encode(), mtime=0)
        )


def replay():
    rows = [
        r
        for name in ["runs.csv", "short.csv", "final.csv", "layout.csv"]
        for r in csv.DictReader((HERE / name).open())
        if r["tag"] == "edge"
    ]
    old = HERE.parent / "transfer91"
    data = {}
    for version in [88, 89, 90, 91, 92, 93]:
        data.update(
            json.loads(
                gzip.decompress(
                    (HERE.parent / f"transfer{version}" / "prices.json.gz").read_bytes()
                )
            )
        )
    extra = runpy.run_path(str(HERE.parent / "transfer92" / "bounds.py"))["splits"](
        False
    )
    extra["neos-820879"] = runpy.run_path(str(HERE / "integer.py"))["z"]
    extra["aflow40b"] = outflow.check()
    for name in ("drayage-100-12", "physiciansched6-1"):
        extra[name] = domains.check(name)
    total = count = 0
    for n in refs:
        part = [r for r in rows if r["instance"] == n]
        digest = bench.digest(source(n))
        assert part
        for r in part:
            if "layout" in r:
                path = variant(n, r["layout"])
                assert r["sha256"] == bench.digest(path)
                assert model_signature(path) == model_signature(source(n))
            else:
                assert r["sha256"] == digest
        claims = [Fraction(float(r["dual"])) for r in part if r["dual"]]
        count += len(claims)
        if n in extra:
            z = extra[n]
        elif n in ("Test3", "blend2", "manna81"):
            assert all(
                r["sha256"] == digest
                for r in csv.DictReader((old / "runs.csv").open())
                if r["instance"] == n
            )
            if n == "Test3":
                s = runpy.run_path(str(old / "rounding.py"))
                z = prove.verify(
                    s["h"].getLp(),
                    json.loads(gzip.decompress(s["archive"].read_bytes()))[2],
                    {},
                )
            else:
                script = {
                    "blend2": "proof",
                    "manna81": "components",
                }[n]
                z = runpy.run_path(str(old / (script + ".py")))["z"]
        elif n == "triptim2":
            h, p = model(n)
            scale = prove.D
            try:
                prove.D = 1 << 60
                grid = Fraction(0.001) * prove.D
                assert grid.denominator == 1
                y = [
                    {
                        "setsumw": -prove.D,
                        "setsumr": int(grid),
                        "setr#245": int(grid),
                    }.get(r, 0)
                    for r in p.row_names_
                ]
                z = prove.price(p, y)
            finally:
                prove.D = scale
        else:
            h, p = model(n)
            signature, node = data[n]
            assert digest == signature
            z = prove.verify(p, node, {})
            if float(p.offset_).is_integer() and all(
                not c or (float(c).is_integer() and t == hs.HighsVarType.kInteger)
                for c, t in zip(p.col_cost_, p.integrality_, strict=True)
            ):
                z = Fraction(math.ceil(z))
        covers = sum(z >= v for v in claims)
        total += covers
        print(n, "lower", float(z), "covers", covers, "of", len(claims), flush=True)
    print(total, "of", count, "finite bounds in", len(rows), "candidate calls")
    assert total == count == len(rows) == 170


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    if "--discover" in sys.argv:
        discover()
    else:
        replay()
