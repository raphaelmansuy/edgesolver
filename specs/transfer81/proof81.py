"""Replay root LP certificates in rational arithmetic and check clique witnesses on original input."""

from fractions import Fraction as F
from itertools import combinations
import json
from pathlib import Path
import subprocess
import highspy as hs
from run81 import HERE, source

PROBE = Path("tmp/81/probe81")


def compile_probe():
    mip = Path("src/search/mip.rs").read_text()
    cover = Path("src/search/mip/conflict_price.rs").read_text()
    rust = PROBE.with_suffix(".rs")
    rust.write_text(
        (HERE / "probe.rs").read_text()
        + "".join(
            "fn "
            + name
            + "("
            + mip.split("fn " + name + "(")[1].split("\n}\n")[0]
            + "\n}\n"
            for name in ("fbbt", "propagate_row")
        )
        + "mod conflict {\n"
        + cover.split("pub(super) fn bound(")[0]
        + "\n}"
    )
    subprocess.run(
        [
            "rustc",
            "--edition",
            "2024",
            "-O",
            rust,
            "--extern",
            "edgesolver=target/release/libedgesolver.rlib",
            "-L",
            "dependency=target/release/deps",
            "-o",
            PROBE,
        ],
        check=True,
    )


def relaxation(name, *args):
    data = subprocess.check_output([PROBE, source(name), *args], text=True).splitlines()
    c0, c, lo, hi, a, b, values, y, starts, cols = (
        json.loads(x.replace("inf", "Infinity")) for x in data[:10]
    )

    # Price the exact dyadic inputs, including the upper endpoints and offset.
    def exact(y):
        cost = list(map(F, c))
        result = F(c0)
        for i, w in enumerate(y):
            if w:
                result += F(w) * F(a[i] if w > 0 else b[i])
                for k in range(starts[i], starts[i + 1]):
                    cost[cols[k]] -= F(w) * F(values[k])
        return result + sum(
            r * F(lo[j] if r > 0 else hi[j]) for j, r in enumerate(cost) if r
        )

    claimed = F(float(data[10].split()[1]))
    for eps in [0.0, -1e-11, 1e-11, -1e-9, 1e-9, -1e-7, 1e-7, -1e-5, 1e-5, -1e-3, 1e-3]:
        try:
            verified = exact([v * (1.0 + eps) for v in y])
        except OverflowError:
            continue
        if verified >= claimed:
            break
    else:
        raise AssertionError(name)
    h = hs.Highs()
    h.silent()
    h.setOptionValue("threads", 1)
    assert h.addCols(len(c), c, lo, hi, 0, [], [], []) == hs.HighsStatus.kOk
    assert (
        h.addRows(len(a), a, b, len(cols), starts, cols, values) == hs.HighsStatus.kOk
    )
    h.changeObjectiveOffset(c0)
    h.run()
    assert h.getModelStatus() == hs.HighsModelStatus.kOptimal
    lp = h.getObjectiveValue()
    assert float(verified) <= lp + 1e-7
    print(
        name,
        "IPM",
        data[10],
        "scale delta",
        eps,
        "exact",
        float(verified),
        "HiGHS LP",
        lp,
    )
    if len(data) > 11:
        print(name, "crossover", data[11])
        assert float(data[11].split()[1]) < float(claimed)


def cliques(name):
    groups = [
        line.split()
        for line in subprocess.check_output(
            [PROBE, source(name), "groups"], text=True
        ).splitlines()
    ]
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source(name))) == hs.HighsStatus.kOk
    h.ensureRowwise()
    lp = h.getLp()
    assert lp.sense_ == hs.ObjSense.kMinimize
    idx = {s: i for i, s in enumerate(lp.col_names_)}
    assert len(idx) == lp.num_col_
    cost = list(map(F, lp.col_cost_))
    lo, hi = lp.col_lower_, lp.col_upper_
    used = set()
    needed = set()
    z = F(lp.offset_) + sum(
        c * F(lo[j] if c > 0 else hi[j]) for j, c in enumerate(cost) if c
    )
    for names in groups:
        g = [idx[n] for n in names]
        assert len(g) >= 2
        for j in g:
            assert (
                j not in used
                and (lo[j], hi[j]) == (0, 1)
                and lp.integrality_[j] == hs.HighsVarType.kInteger
            )
            used.add(j)
        needed.update(combinations(sorted(g), 2))
        weights = [abs(cost[j]) for j in g]
        z += sum(weights) - max(weights)
    count = len(needed)
    mat = lp.a_matrix_
    starts, cols, vals = mat.start_, mat.index_, mat.value_
    # For each pair, substitute the preferred values and bound every other term.
    lower, upper = lp.row_lower_, lp.row_upper_
    for i, (s, t) in enumerate(zip(starts, starts[1:])):
        row = {int(cols[k]): F(vals[k]) for k in range(s, t)}
        assert len(row) == t - s
        for pair in combinations(sorted(row.keys() & used), 2):
            if pair not in needed:
                continue
            fixed = sum(row[j] for j in pair if cost[j] < 0)
            small = fixed + sum(
                q * F(lo[j] if q > 0 else hi[j])
                for j, q in row.items()
                if j not in pair
            )
            large = fixed + sum(
                q * F(hi[j] if q > 0 else lo[j])
                for j, q in row.items()
                if j not in pair
            )
            if small > upper[i] or large < lower[i]:
                needed.remove(pair)
    assert not needed and count
    print(
        name,
        len(groups),
        "disjoint cliques",
        len(used),
        "variables",
        count,
        "checked edges, lower",
        z,
    )
    return z


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    compile_probe()
    relaxation("sct2", "45", "cross")
    relaxation("thor50dday", "15")
    assert cliques("sorrell3") >= -50
    assert cliques("satellites2-60-fs") >= -31
