"""Independent rational checks on the five hashed MPS inputs. No solver imports."""

from collections import defaultdict
from fractions import Fraction as F
from itertools import combinations
import json
import math
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "joint"))
from check_points import read_mps, check  # noqa: E402


def load(name):
    return json.loads((HERE / (name + ".json")).read_text())


def rows(model):
    return [(s, model.rhs.get(k, 0), v) for k, (s, v) in model.rows.items() if s != "N"]


def costs(model):
    assert not model.free and all(v >= 0 for v in model.lower.values())
    return next(v for s, v in model.rows.values() if s == "N")


def cycles(model):
    # Each record specifies a signed combination of input equations,
    # the complemented durations, projection flag and nonnegative price.
    eq = rows(model)
    assert len(eq) == 171 and len(model.columns) == 397
    price = defaultdict(F, costs(model))
    width = [model.upper[k] for k in model.columns]
    assert all(w >= 0 for w in width)
    for i, (sense, _, terms) in enumerate(eq):
        assert sense == "E" and {j: v for j, v in terms.items() if j >= 226} == {
            226 + i: -60
        }
    assert {model.columns[k] for k in model.integers} == set(range(226, 397))
    lower = 0
    for source, flip, hide, y in load("cycles"):
        y = F(y)
        assert y >= 0
        row = defaultdict(F)
        rhs = 0
        for i, m in source:
            assert isinstance(m, int)
            _, z, terms = eq[i]
            rhs += m * z
            for j, a in terms.items():
                if j < 226:
                    row[j] += a * m
        # Compute distances using the exact RHS, including the tiny
        # nonintegral term. No assumption about rounded input is needed.
        radius = 0
        plus = minus = 0
        signs = {}
        for j, a in row.items():
            if not a:
                continue
            if hide and not costs(model).get(j):
                rhs -= min(0, a * width[j])
                radius += abs(a) * width[j]
                continue
            if j in flip:
                rhs -= a * width[j]
                a = -a
            signs[j] = a
            plus += max(0, a * width[j])
            minus += max(0, -a * width[j])
        u = rhs % 60 - radius
        d = 60 - rhs % 60
        assert u > 0 and d > 0
        if minus < d:
            a, b, z = 1, -1, u
        elif plus < u:
            a, b, z = -1, 1, d
        else:
            a, b, z = d, u, u * d
        for j, v in signs.items():
            coef = abs(v) * (a if v > 0 else b)
            if j in flip:
                z -= coef * width[j]
                coef = -coef
            price[j] -= y * coef
        lower += y * z
    # Minimize the remaining linear form over the original box.
    lower += sum(min(0, v * width[j]) for j, v in price.items())
    assert lower > 665493
    print("timtab1 certified lower", float(lower))
    return lower


def groups(model):
    r = rows(model)
    n = 26
    assert costs(model) == dict.fromkeys(range(n), 1)
    assert {model.columns[k] for k in model.integers} == set(range(n, 156))
    assert all(model.upper[k] == 1 for k in model.integers)
    bins = [5] * 4 + [6]
    weight = []
    for i in range(n):
        assert r[130 + i] == ("E", 1, {26 + i * 5 + g: 1 for g in range(5)})
        w = [-r[5 * i][2].get(26 + j * 5, 0) for j in range(n)]
        assert all(v == int(v) and v >= 0 for v in w)
        for g in range(5):
            assert r[5 * i + g] == (
                "G",
                -w[i],
                {i: 1} | {26 + j * 5 + g: -v for j, v in enumerate(w) if v},
            )
        weight.append(list(map(int, w)))
    for g, v in enumerate(bins):
        assert r[156 + g] == ("E", v, {26 + j * 5 + g: 1 for j in range(n)})
    # Price task coverage independently. The four size-five sets
    # must be distinct, so use the four smallest reduced costs.
    scale = 100000
    p = [round(v * scale) for v in load("prices")]
    bound = sum(p)
    for size, mult in [(5, 4), (6, 1)]:

        def reduced(s):
            return scale * sum(weight[i][j] for i in s for j in s if j != i) - sum(
                p[i] for i in s
            )

        bound += sum(sorted(map(reduced, combinations(range(n), size)))[:mult])
    lower = math.ceil(F(bound, scale))
    assert lower >= 210
    print("assign1-5-8 certified lower", lower)
    return lower


def schedule(model):
    r = rows(model)
    assert {model.columns[k] for k in model.free} == {0, 1, 2}
    assert len(r) == 4289 and len(model.columns) == 2883
    assert {model.columns[k] for k in model.integers} == set(range(3, 2883))
    assert all(model.upper[k] == 1 for k in model.integers)
    assert next(v for s, v in model.rows.values() if s == "N") == {0: 1, 1: 10, 2: 10}
    assert r[0] == ("L", 0, {1: 1, 2: 1})
    blocked = set()
    for i, j in [(242, 2), (243, 1)]:
        sense, z, terms = r[i]
        assert (sense, z, terms[j]) == ("E", 0, -1)
        assert all(k >= 3 and a == 1 for k, a in terms.items() if k != j)
        blocked.update(set(terms) - {j})

    def slot(a, t):
        sense, z, v = r[2 + 20 * a + t]
        assert (sense, z) == ("E", 1) and all(k >= 3 and a == 1 for k, a in v.items())
        return set(v)

    def idle(a, t):
        return 3 + 20 * (12 * a + 11) + t

    def games(a, b, t):
        return slot(a, t) & slot(b, t)

    # At most three byes in the first fourteen dates. At most one
    # more in the next two because consecutive byes are forbidden.
    for a in range(12):
        assert ("L", 3, {idle(a, t): 1 for t in range(14)}) in r
        assert ("L", 1, {idle(a, 14): 1, idle(a, 15): 1}) in r

    def cover(a, b, stop, coef):
        early = set.union(*(games(a, b, t) for t in range(stop)))
        assert (
            "G",
            1,
            dict.fromkeys(early, 1) | {idle(a, t): coef for t in range(stop)},
        ) in r

    # On date 18, four teams can only play two distinct opponents.
    # Cross-division games have already been played by date 16.
    for a in [0, 2, 3, 5]:
        allowed = {idle(a, 17)}
        for b in range(12):
            if b == a:
                continue
            edge = games(a, b, 17)
            if b >= 6:
                cover(a, b, 16, F(1, 5))
                all_games = set.union(*(games(a, b, t) for t in range(20)))
                assert ("E", 1, dict.fromkeys(all_games, 1)) in r
            elif b not in (1, 4):
                assert edge <= blocked
            allowed.update(edge)
        assert slot(a, 17) == allowed
    assert r[340][0:2] == ("E", 0) and r[340][2][0] == -1
    assert all(j >= 3 and v == 1 for j, v in r[340][2].items() if j != 0)
    assert all(idle(a, 17) in r[340][2] for a in [0, 2, 3, 5])
    print("ns1208400 matching lower", 2)
    # Literal decimals force five matches into four possible slots.
    short = F("0.3333333333")
    assert short * 3 < 1
    possible = set()
    for b in [0, 1, 2, 3, 5]:
        cover(9, b, 14, short)
        for t in range(14):
            if games(9, b, t) - blocked:
                possible.add(t)
    assert len(possible) == 4
    for t in possible:
        assert sum(len(games(9, b, t)) for b in [0, 1, 2, 3, 5]) == len(
            set.union(*(games(9, b, t) for b in [0, 1, 2, 3, 5]))
        )
    print("ns1208400 exact decimal contradiction", sorted(t + 1 for t in possible))


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    for name, point in load("points").items():
        path = next(
            p for root in sys.argv[1:] if (p := Path(root) / (name + ".mps")).exists()
        )
        model = read_mps(path, point["sha256"])
        print(name, *check(model, point, F(1, 10**7)))
        final = load("repeat")
        for k in [name, name + "-0", name + "-1"] if name == "timtab1" else [name]:
            assert final[k]["sha256"] == point["sha256"]
            print("final", k, *check(model, final[k], F(1, 10**7)))
        if name == "timtab1":
            cycles(model)
        if name == "assign1-5-8":
            groups(model)
        if name == "ns1208400":
            schedule(model)
            # Check the natural rational interpretation separately.
            exact = {
                name: (
                    sense,
                    {
                        j: (F(1, 3) if v == F("0.3333333333") else v)
                        for j, v in terms.items()
                    },
                )
                for name, (sense, terms) in model.rows.items()
            }
            assert check(model._replace(rows=exact), point) == (2, 0)
            print("ns1208400 with one-third coefficients", 2, 0)
        if name == "markshare2":
            assert all(
                v >= 0 or model.upper[list(model.columns)[j]] == 0
                for j, v in costs(model).items()
            )
            print("markshare2 box lower", 0)
        if name == "neos5":
            peer = load("reference")
            assert point["sha256"] == peer["sha256"] and peer["highs"][0] == "Optimal"
            assert all(abs(v - 15) < 1e-7 for v in peer["highs"][1:3])
            print("neos5 separate HiGHS optimum", 15)
