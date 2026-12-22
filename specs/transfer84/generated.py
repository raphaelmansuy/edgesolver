"""Exact bitmask DP oracle for planted and random partition/packing models."""

from functools import cache
import json
import gzip
from pathlib import Path
import random
import subprocess
import sys
from time import perf_counter
import csv
from run84 import HERE, emit


def case(seed):
    g = random.Random(4000 + seed)
    n = 4096 + seed * 23
    m = 12 + seed % 3
    required = (1 << (m - (seed % 4))) - 1
    cols = []
    for j in range(n):
        if j < m:
            mask = 1 << j
        else:
            mask = sum(1 << i for i in g.sample(range(m), g.randint(2, 6)))
        cols.append((mask, g.randrange(2, 140) + mask.bit_count() * (seed % 5)))
    return cols, m, required


def optimum(cols, required):
    # Eliminate equivalent columns by retaining their minimum cost.
    price = {}
    for mask, c in cols:
        price[mask] = min(price.get(mask, c), c)

    @cache
    def solve(filled):
        left = required & ~filled
        if not left:
            return 0
        bit = left & -left
        return min(
            c + solve(filled | s)
            for s, c in price.items()
            if bit & s and not filled & s
        )

    return solve(0)


def model(cols, m, required, layout):
    rows = list(range(m))
    ids = list(range(len(cols)))
    if layout:
        random.Random(m).shuffle(rows)
        random.Random(len(cols)).shuffle(ids)
    scale = [2 ** (i % 7) if layout else 1 for i in range(m)]
    lines = ["NAME TEST", "ROWS", " N OBJ"]
    lines.extend(f" {'E' if required >> i & 1 else 'L'} R{i}" for i in rows)
    lines += ["COLUMNS", " MARK0000 'MARKER' 'INTORG'"]
    for j in ids:
        mask, c = cols[j]
        lines.append(f" X{j} OBJ {c}")
        lines.extend(f" X{j} R{i} {scale[i]}" for i in rows if mask >> i & 1)
    lines += [" MARK0001 'MARKER' 'INTEND'", "RHS"]
    lines.extend(f" RHS1 R{i} {scale[i]}" for i in rows)
    lines += ["BOUNDS"]
    lines.extend(f" BV B X{j}" for j in ids)
    return "\n".join(lines + ["ENDATA", ""])


def generate(binaries, points):
    path = Path("tmp/84/generated.mps")
    for seed in range(12):
        cols, m, req = case(seed)
        z = optimum(cols, req)
        for mode in range(2):
            path.write_text(model(cols, m, req, mode))
            for lab in ["base", "edge"] if seed % 2 == 0 else ["edge", "base"]:
                start = perf_counter()
                out = subprocess.run(
                    [binaries[lab], str(path), "hxTimeLimit=0.60"],
                    capture_output=True,
                    check=True,
                    timeout=5,
                )
                t = perf_counter() - start
                r = json.loads(out.stdout)
                if r["objective"] is not None:
                    points[f"{seed}-{mode}-{lab}"] = {
                        k: v for k, v in r["decisions"].items() if v
                    }
                yield dict(
                    seed=seed,
                    layout=mode,
                    build=lab,
                    optimum=z,
                    status=r["status"],
                    primal=r["objective"],
                    dual=r["dual_bound"],
                    seconds=round(t, 6),
                    method=r["method"],
                )


def verify(points):
    rows = list(csv.DictReader((HERE / "generated.csv").open()))
    assert sorted((int(r["seed"]), int(r["layout"]), r["build"]) for r in rows) == [
        (i, j, k) for i in range(12) for j in range(2) for k in ("base", "edge")
    ]
    for seed in range(12):
        cols, m, req = case(seed)
        z = optimum(cols, req)
        for r in rows:
            if int(r["seed"]) != seed:
                continue
            assert int(r["optimum"]) == z and r["status"] in (
                "Optimal",
                "Feasible",
                "Unknown",
            )
            if r["dual"]:
                assert float(r["dual"]) <= z + 1e-7
            if r["status"] == "Optimal":
                assert float(r["primal"]) == z and abs(float(r["dual"]) - z) < 1e-7
            if r["primal"]:
                x = points.pop(f"{seed}-{r['layout']}-{r['build']}")
                filled = cost = 0
                for j, v in x.items():
                    mask, c = cols[int(j[1:])]
                    assert v == 1 and not filled & mask
                    filled |= mask
                    cost += c
                assert filled & req == req and cost == float(r["primal"])
    assert not points
    for lab in ["base", "edge"]:
        sub = [r for r in rows if r["build"] == lab]
        print(
            lab,
            "points",
            sum(bool(r["primal"]) for r in sub),
            "optimal",
            sum(r["status"] == "Optimal" for r in sub),
            "of",
            len(sub),
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    target = HERE / "generated.json.gz"
    if len(sys.argv) == 3:
        points = {}
        emit(generate(dict(zip(["base", "edge"], sys.argv[1:])), points))
        target.write_bytes(
            gzip.compress(json.dumps(points, sort_keys=True).encode(), mtime=0)
        )
    else:
        verify(json.loads(gzip.decompress(target.read_bytes())))
