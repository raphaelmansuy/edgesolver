"""Independent original-space repricing, including older archived LP witnesses."""

import csv
import gzip
import json
import math
import sys
from fractions import Fraction
import highspy as hs
import numpy as np
from bench91 import HERE, FRESH, DEV, bench, source
import prove
import certify

if not __debug__:
    raise RuntimeError("enable assertions")

archive = HERE / "prices.json.gz"


def model(n):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(n))) != hs.HighsStatus.kError
    return h, h.getLp()


def discover():
    data = {}
    for n in FRESH:
        h, p = model(n)
        h.setOptionValue("threads", 1)
        h.setOptionValue("solve_relaxation", True)
        h.setOptionValue("time_limit", 10.0)
        if n == "triptim2":
            continue
        if n == "f2gap40400":
            certify.elastic(h, p)
            data[n] = [bench.digest(source(n)), certify.split(p, h, {}, 20771.0001)]
            continue
        delta = np.isneginf(p.col_lower_).astype(float) - np.isposinf(p.col_upper_)
        for margin in [0.0, 1e-6]:
            if margin:
                if not np.any(delta):
                    break
                h.changeColsCost(
                    p.num_col_,
                    np.arange(p.num_col_, dtype=np.int32),
                    p.col_cost_ + margin * delta,
                )
            try:
                node = prove.tree(p, h, 0, {})
            except (ArithmeticError, AssertionError) as e:
                print(n, repr(e), flush=True)
                continue
            data[n] = [bench.digest(source(n)), node]
            print(n, "priced", flush=True)
            break
    archive.write_bytes(
        gzip.compress(json.dumps(data, separators=(",", ":")).encode(), mtime=0)
    )


def check():
    data = {}
    for version in [88, 89, 90, 91]:
        data.update(
            json.loads(
                gzip.decompress(
                    (HERE.parent / f"transfer{version}" / "prices.json.gz").read_bytes()
                )
            )
        )
    rows = [r for r in csv.DictReader((HERE / "runs.csv").open()) if r["tag"] == "edge"]
    total = count = 0
    for n in (*DEV, *FRESH):
        if n == "blend2":
            continue
        h, p = model(n)
        part = [r for r in rows if r["instance"] == n]
        digest = bench.digest(source(n))
        assert len(part) == 3 and all(r["sha256"] == digest for r in part)
        claims = [Fraction(float(r["dual"])) for r in part if r["dual"]]
        count += len(claims)
        if n == "triptim2":
            # Eliminate the objective and the only negatively priced
            # aggregate using exact binary64 row multipliers. The box
            # then charges at most 1,894 unit indicators.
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
                    }.get(row, 0)
                    for row in p.row_names_
                ]
                z = prove.price(p, y)
            finally:
                prove.D = scale
        elif n not in data:
            print(n, "no prices for", len(claims), "claims")
            continue
        else:
            signature, node = data[n]
            assert signature == digest
            z = prove.verify(p, node, {})
        if float(p.offset_).is_integer() and all(
            not c or (float(c).is_integer() and t == hs.HighsVarType.kInteger)
            for c, t in zip(p.col_cost_, p.integrality_, strict=True)
        ):
            z = Fraction(math.ceil(z))
        covered = sum(v <= z for v in claims)
        if n not in {"Test3", "manna81", "neos-820879"}:
            assert covered == len(claims) == 3
        total += covered
        print(n, "lower", float(z), "covers", covered, "of", len(claims), flush=True)
    print(total, "of", count, "claims excluding blend2")


if __name__ == "__main__":
    if "--discover" in sys.argv:
        discover()
    else:
        check()
