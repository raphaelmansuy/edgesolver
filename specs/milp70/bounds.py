"""Independent lower bounds on two hash-pinned original MIPLIB instances."""

from pathlib import Path
import hashlib
import highspy as hs
from functools import lru_cache


def read(name, digest):
    path = Path("tmp/review69") / (name + ".mps")
    assert hashlib.sha256(path.read_bytes()).hexdigest() == digest
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) == hs.HighsStatus.kOk
    h.ensureRowwise()
    p = h.getLp()
    assert p.sense_ == hs.ObjSense.kMinimize and p.offset_ == 0
    a = p.a_matrix_
    ind, j, v = a.start_, a.index_, a.value_
    rows = [dict(zip(j[left:r], v[left:r])) for left, r in zip(ind, ind[1:])]
    return p, rows


def network():
    p, rows = read(
        "net12", "c868d2fbb64bd340b8875501e7183118058989dd0ffe941a86c44c51401ec216"
    )
    # Project every single-link outage onto the two shores of each cut.
    # Only the independent vertex incidences, RHS and demands are needed
    # from this fixed formulation. Cost is 1 per link, 10 then 20 per
    # additional port after the first free port at each vertex.
    assert list(p.col_cost_[:17]) == [1] * 17 and all(c == 0 for c in p.col_cost_[39:])
    edges = [{j for j, v in r.items() if v == -1} for r in rows[552:564]]
    for r in rows[552:564]:
        assert sorted(p.col_cost_[j] for j, v in r.items() if v == 1) in (
            [10],
            [10, 20],
        )
    load = [int(v) for j, v in rows[13477].items() if 39 <= j < 821]
    b = p.row_lower_
    assert len(load) == 23 and rows[13477][0] == -12
    shore = {}
    for s in range(1, 2048):
        nodes = [i for i in range(12) if s >> i & 1]
        crossing = set()
        for i in nodes:
            crossing ^= edges[i]
        imbalance = [sum(b[23 * i + k] for i in nodes) for k in range(23)]
        d = max(
            sum(w for w, t in zip(load, imbalance) if t == sign) for sign in [-1, 1]
        )
        if d:
            shore[sum(1 << j for j in crossing)] = 1 + (d + 11) // 12
    masks = [sum(1 << j for j in e) for e in edges]

    def cost(x):
        return x.bit_count() + sum([0, 0, 10, 30][(m & x).bit_count()] for m in masks)

    possible = [
        x
        for x in range(1 << 17)
        if all((x & m).bit_count() >= k for m, k in shore.items())
    ]
    bound = min(map(cost, possible))
    print("net12", len(possible), "surviving designs, minimum", bound)
    assert bound == 214


@lru_cache(None)
def partitions(total, top):
    if not total:
        return [()]
    return [
        (a,) + tail
        for a in range(1, min(total, top) + 1)
        for tail in partitions(total - a, a)
    ]


def intervals():
    p, rows = read(
        "radiationm18-12-05",
        "1a3aba6cb8a07eda46d1851ba726d67a3cdd5f0acc2d811b2a52d5151107657e",
    )
    heights = [int(-b) for b in p.row_lower_[2:326]]
    assert rows[29918] == {3900: 325, 3901: 1, 3902: -1} and p.col_cost_[3902] == 1
    assert list(p.col_cost_).count(0) == p.num_col_ - 1
    lines = [heights[i : i + 18] for i in range(0, len(heights), 18)]

    def jumps(h):
        return [b - a for a, b in zip([0] + h, h + [0]) if b > a]

    lines.sort(key=lambda h: -sum(jumps(h)))
    beam = sum(jumps(lines[0]))
    assert beam == 54
    # Independent relaxation. For every positive increase, assign some
    # previously unused intervals whose total weight covers the increase.
    # Both orientations must work. Exact coverage also requires that all
    # heights decompose into a subset of the available weights.
    needs = sorted(
        {
            tuple(sorted(jumps(h), reverse=True))
            for line in lines
            for h in [line, line[::-1]]
        },
        key=lambda h: -sum(h),
    )

    @lru_cache(200000)
    def cover(stock, demands):
        if not demands:
            return True
        extra = sum(stock) - sum(demands)
        if extra < 0 or len(stock) < len(demands):
            return False
        need = demands[0]
        for amount in range(need, need + extra + 1):
            for take in partitions(amount, stock[0]):
                rest = list(stock)
                for x in take:
                    if x not in rest:
                        break
                    rest.remove(x)
                else:
                    if cover(tuple(rest), demands[1:]):
                        return True
        return False

    def possible(stock):
        reachable = 1
        for w in stock:
            reachable |= reachable << w
        if any(not (reachable >> a & 1) for a in set(heights)):
            return False
        return all(cover(stock, d) for d in needs)

    candidates = [s for s in partitions(beam, 12) if len(s) < 16 and possible(s)]
    print("intervals needing further checks", len(candidates), flush=True)
    # Reverse sweep. Each state records active and permanently retired
    # interval counts, encoded in six-bit lanes. For a fixed active set
    # the minimal retirement vector dominates any larger one.
    flag = sum(32 << (6 * i) for i in range(12))

    def code(weights):
        return sum(1 << (6 * (w - 1)) for w in weights)

    def le(a, b):
        return ((flag + b - a) & flag) == flag

    @lru_cache(100000)
    def lost(a, b):
        return sum(
            max(0, ((a >> i) & 31) - ((b >> i) & 31)) << i for i in range(0, 72, 6)
        )

    @lru_cache(100000)
    def mass(a):
        return sum(((a >> (6 * i)) & 31) * (i + 1) for i in range(12))

    def accepts(weights, line):
        limit = code(weights)
        masks = [
            [code(p) for p in partitions(v, 12) if le(code(p), limit)]
            for v in range(13)
        ]
        states = {0: [0]}
        for t in range(len(line) - 1, -1, -1):
            v = line[t]
            ceiling = beam - sum(jumps(line[t::-1]))
            after = {}
            for m in masks[v]:
                for live, spent in states.items():
                    done = lost(live, m)
                    for old in spent:
                        closed = old + done
                        if not le(closed + m, limit) or mass(closed) > ceiling:
                            continue
                        bucket = after.setdefault(m, [])
                        if not any(le(c, closed) for c in bucket):
                            bucket[:] = [c for c in bucket if not le(closed, c)]
                            bucket.append(closed)
            states = after
            if not states:
                return False
        return bool(states)

    assert not any(all(accepts(s, h) for h in lines) for s in candidates)
    print("weighted intervals lower bound", beam * 325 + 16)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    network()
    intervals()
