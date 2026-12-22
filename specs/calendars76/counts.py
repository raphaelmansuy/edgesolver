"""Independent lower bounds by exhaustive daily counts on original MPS rows."""

from itertools import product
from collections import Counter
import highspy as hs
from run76 import source, NAMES


def read(name):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(name))) == hs.HighsStatus.kOk
    h.ensureRowwise()
    lp = h.getLp()
    assert lp.sense_ == hs.ObjSense.kMinimize and lp.offset_ == 0
    assert min(lp.col_cost_) >= 0 and min(lp.col_lower_) >= 0
    return lp


def verify():
    read(NAMES[0])  # Nonnegativity proves the academic floor.
    lp = read(NAMES[1])
    a = lp.a_matrix_
    ptr, col, val = a.start_, a.index_, a.value_
    lo, hi = lp.row_lower_, lp.row_upper_
    costs, ub, types = lp.col_cost_, lp.col_upper_, lp.integrality_
    cn, rn = lp.col_names_, lp.row_names_
    assert len(set(cn)) == len(cn) and len(set(rn)) == len(rn)
    ix = {n: i for i, n in enumerate(cn)}
    rows = {n: i for i, n in enumerate(rn)}

    def row(i):
        cells = {col[k]: val[k] for k in range(ptr[i], ptr[i + 1])}
        assert len(cells) == ptr[i + 1] - ptr[i]
        return cells

    paid = set()

    def charge(j, w):
        assert costs[j] == w and j not in paid
        paid.add(j)

    days = range(5)

    def slots(c, d):
        return {ix[s] for p in days if (s := f"y{c}(D{d},P{p})") in ix}

    def schedules(c):
        i = rows["ConsAssignCourses" + c]
        cells = row(i)
        assert lo[i] == hi[i] and cells == {j: 1 for d in days for j in slots(c, d)}
        assert all(types[j] == hs.HighsVarType.kInteger and ub[j] == 1 for j in cells)
        flags = {}
        for d in days:
            n = f"DayInUse{c}d{d}"
            r = rows[n]
            y = ix[n]
            assert (
                hi[r] == 0
                and ub[y] == 1
                and row(r) == {y: 1, **{j: -1 for j in slots(c, d)}}
            )
            flags[y] = 1
        s = ix["DaysBelowVio" + c]
        charge(s, 5)
        k = rows["MinimumDaysBelow" + c]
        assert row(k) == {**flags, s: 1} and float(lo[k]).is_integer()
        for v in product(*(range(len(slots(c, d)) + 1) for d in days)):
            if sum(v) == lo[i]:
                yield v, 5 * max(0, int(lo[k]) - sum(x > 0 for x in v))

    def isolation(q, cs):
        # Each possible sole lecture must occur negatively once. All
        # positive offsets other than the paid slack vanish in that case.
        for d in days:
            support = {j for c in cs for j in slots(c, d)}
            covered = Counter()
            for p in days:
                suf = f"q{q:03}(D{d},P{p})"
                if "CurriculumAlone" + suf not in rows:
                    continue
                i = rows["CurriculumAlone" + suf]
                terms = row(i)
                s = ix["CurriculaIsolated" + suf]
                charge(s, 2)
                assert lo[i] == 0 and terms.pop(s) == 1
                assert terms.keys() <= support and set(terms.values()) <= {-1, 1}
                covered.update(j for j, w in terms.items() if w == -1)
            assert covered == Counter(support)

    total = 0
    for block in [
        {0: [176]},
        {17: [209]},
        {30: [41]},
        {59: [93]},
        {40: [485], 39: [485, 600]},
        {64: [519], 65: [519, 533], 66: [519, 536]},
        {71: [73, 324], 74: [185, 261], 77: [73, 185, 261]},
    ]:
        ids = sorted(set().union(*block.values()))

        def name(n):
            return f"c{n:04}"

        for q, cs in block.items():
            isolation(q, list(map(name, cs)))
        groups = [[ids.index(j) for j in cs] for cs in block.values()]
        best = None
        for count, trial in enumerate(product(*(schedules(name(n)) for n in ids)), 1):
            fee = sum(w for _, w in trial)
            for group in groups:
                fee += 2 * sum(sum(v) == 1 for v in zip(*(trial[k][0] for k in group)))
            if best is None or best > fee:
                best = fee
        print(ids, count, best)
        total += best
    print("independent lower bound", total)
    return total


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    verify()
