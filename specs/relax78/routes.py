"""Independent forward dynamic program on integer prices for the routing control."""

from pathlib import Path
from math import isqrt, ceil, floor
from fractions import Fraction
import json
import hashlib
import numpy as np
from run78 import HERE


def verify():
    expected = {
        105: "4f45bbc4757f5b1f050c4af504a4f8ecccc52be553a75f375f8083fca7819bdd",
        114: "cba9bc7ad48a1b6f7005690b37a55c37bf37866eec77c6dbac3202ab812b3f07",
    }
    data = json.loads((HERE / "routes.json").read_text())
    for n, vehicles, step, goal in [(105, 14, 5, 23726), (114, 10, 1, 9178)]:
        records = data[str(n)]
        bound, prices, sets = max(records, key=lambda r: r[0])
        path = Path(f"tmp/market-data/X-n{n + 1}-k{vehicles}.vrp")
        assert hashlib.sha256(path.read_bytes()).hexdigest() == expected[n]
        text = path.read_text()
        header, body = text.split("NODE_COORD_SECTION")
        coords, body = body.split("DEMAND_SECTION")
        cap = int(header.split("CAPACITY")[-1].split(":")[1]) // step

        def read(block):
            return {
                int(i): list(map(int, v))
                for i, *v in (line.split() for line in block.strip().splitlines())
            }

        xy = read(coords)
        demands = read(body.split("DEPOT_SECTION")[0])

        def dist(i, j):
            # round a nonnegative Euclidean length to the nearest integer
            return (1 + isqrt(4 * sum((x - y) ** 2 for x, y in zip(xy[i], xy[j])))) // 2

        d = np.array([demands[i][0] // step for i in range(2, n + 2)], dtype=np.int64)
        assert d.min() > 0 and len(prices) == len(sets) == n
        assert all(
            len(a) == 4 and len(set(a)) == 4 and i not in a and set(a) <= set(range(n))
            for i, a in enumerate(sets)
        )
        # Any elementary route is a legal walk in this memory system.
        # Integer floors relax capacity and integer weights avoid roundoff.
        scale = 10**6
        p = np.array([floor(v * scale) for v in prices], dtype=np.int64)
        depot = np.array([dist(1, j + 2) for j in range(n)]) * scale
        assert np.max(np.abs(p)) < 10**11 and cap < 1000 and depot.max() < 10**11
        inf = 10**16
        dp = np.full((cap + 1, n * 16), inf, dtype=np.int64)
        dp[d, 16 * np.arange(n)] = depot - p
        src = []
        dst = []
        delta = []
        for i in range(n):
            arcs = [dist(i + 2, j + 2) * scale - int(p[j]) for j in range(n)]
            for mask in range(16):
                memory = {i} | {k for b, k in enumerate(sets[i]) if mask >> b & 1}
                for j in range(n):
                    if j in memory:
                        continue
                    src.append(16 * i + mask)
                    dst.append(
                        16 * j
                        + sum(1 << b for b, k in enumerate(sets[j]) if k in memory)
                    )
                    delta.append(arcs[j])
        src, dst, delta = map(np.array, (src, dst, delta))
        assert np.max(np.abs(delta)) < 10**12
        demand = d[dst // 16]
        rate = Fraction(0)
        for q in range(1, cap + 1):
            if dp[q].min() >= inf:
                continue
            cost = int((dp[q].reshape(n, 16).min(axis=1) + depot).min())
            rate = min(rate, Fraction(cost, q))
            keep = (dp[q, src] < inf) & (q + demand <= cap)
            np.minimum.at(
                dp, (q + demand[keep], dst[keep]), dp[q, src[keep]] + delta[keep]
            )
        lower = ceil((int(p.sum()) + int(d.sum()) * rate) / scale)
        print(
            "routing",
            n,
            "first",
            records[0][0],
            "best",
            bound,
            "independent integer floor",
            lower,
        )
        assert len(records) == 8 and lower >= goal and lower >= floor(bound)


if __name__ == "__main__":
    verify()
