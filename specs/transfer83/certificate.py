"""Replay client prices against a separate MPS reader using integer arithmetic."""

from fractions import Fraction
from collections import defaultdict, deque
from pathlib import Path
import csv
import gzip
import json
import sys
import highspy as hs
from run83 import HERE, PANEL, source


def check(name, proof):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(name))) != hs.HighsStatus.kError
    h.ensureRowwise()
    lp = h.getLp()
    n, m = lp.num_col_, lp.num_row_
    assert lp.offset_ == 0 and lp.sense_ == hs.ObjSense.kMinimize
    assert min(lp.col_lower_) >= 0 and min(lp.col_cost_) >= 0
    binary = [
        t == hs.HighsVarType.kInteger and u <= 1
        for t, u in zip(lp.integrality_, lp.col_upper_, strict=True)
    ]
    mat = lp.a_matrix_
    ptr, col, val = mat.start_, mat.index_, mat.value_

    def terms(i):
        return [(col[k], val[k]) for k in range(ptr[i], ptr[i + 1])]

    lo, up = lp.row_lower_, lp.row_upper_
    cost = [int(float(c) * 4096) for c in lp.col_cost_] + [0]
    prices = proof["prices"]
    assert all(type(p) is int and p >= 0 for p in prices)
    assert sum(prices) / 4096 == proof["bound"]
    charges = defaultdict(int)
    if "rows" not in proof:
        assert all(binary)
        ix = iter(prices)
        for i in range(m):
            sign = 1 if lo[i] > 0 else -1 if up[i] < 0 else 0
            cover = {j for j, a in terms(i) if a * sign > 0}
            if cover:
                p = next(ix)
                for j in cover:
                    charges[j] += p
        assert next(ix, None) is None
    else:
        # Check a witness for each source switch by closing the exact
        # implications in the original matrix. No bound on chain length.
        links = defaultdict(set)
        for i in range(m):
            if ptr[i + 1] - ptr[i] != 2:
                continue
            (j, a), (k, b) = sorted(terms(i), key=lambda x: x[1])
            if a < 0 < b:
                if up[i] <= 0:
                    links[k].add(j)
                if lo[i] >= 0:
                    links[j].add(k)
        tail, gate = proof["tail"], proof["gate"]
        assert len(tail) == len(gate) == n
        incoming = defaultdict(list)
        negative = set()
        seen = set()
        rhs = {}
        for i, s in proof["rows"]:
            assert 0 <= i < m and s in (-1, 1) and i not in rhs
            scale = abs(val[ptr[i]])
            rhs[i] = Fraction(float(lo[i] if s == 1 else -up[i])) / Fraction(
                float(scale)
            )
            assert rhs[i] >= 0
            for j, a in terms(i):
                assert abs(a) == scale and not binary[j]
                if a * s < 0:
                    negative.add((j, i))
                    continue
                assert j not in seen
                seen.add(j)
                incoming[i].append(j)
                if tail[j] == m and gate[j] != n:
                    g = gate[j]
                    assert 0 <= g < n and binary[g]
                    reach = {j}
                    stack = [j]
                    while stack:
                        for v in links[stack.pop()] - reach:
                            stack.append(v)
                            reach.add(v)
                    assert g in reach
        assert all(tail[j] == m or (j, tail[j]) in negative for j in seen)
        # Queue relaxation, independent of Rust's heap and price loop.
        it = iter(prices)
        for i, b in rhs.items():
            if not 1 <= b <= 1e7:
                continue
            distance = {i: 0}
            fee = {}
            todo = deque([i])
            while todo:
                u = todo.popleft()
                for j in incoming[u]:
                    v = tail[j]
                    z = distance[u] + cost[j]
                    if v == m:
                        fee[gate[j]] = min(fee.get(gate[j], z), z)
                    elif v not in distance or distance[v] > z:
                        distance[v] = z
                        todo.append(v)
            if fee:
                p = next(it)
                for g, d in fee.items():
                    charges[g] += max(0, p - d * int(b))
        assert next(it, None) is None
    assert all(v <= cost[j] for j, v in charges.items())
    assert proof["bound"] <= float(PANEL[name])


def main(pack):
    archive = HERE / "prices.json.gz"
    if pack:
        data = {}
        for line in Path("tmp/83/proof").read_text().splitlines():
            k, v = line.split(" ", 1)
            if k == "file":
                data[Path(v).stem] = row = {}
            else:
                row[k] = json.loads(v)
    else:
        data = json.loads(gzip.decompress(archive.read_bytes()))
    assert set(data) == set(PANEL)

    def load(label):
        return {
            r["instance"]: float(r["dual"] or "-inf")
            for r in csv.DictReader(
                (HERE / ("peers.csv" if label == "base" else "edge.csv")).open()
            )
            if r["seed"] == "0" and r["budget"] == "2" and r["build"] == label
        }

    base, edge = map(load, ["base", "edge"])
    print("instance clients micros certified parent final")
    for name in PANEL:
        if "bound" not in data[name]:
            continue
        p = data[name]
        check(name, p)
        print(name, len(p["prices"]), p["micros"], p["bound"], base[name], edge[name])
    print("total us", sum(r["micros"] for r in data.values()))
    if pack:
        archive.write_bytes(
            gzip.compress(json.dumps(data, separators=(",", ":")).encode(), mtime=0)
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    main("--pack" in sys.argv)
