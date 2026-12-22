"""Bound a binary projection from necessary implications. No solver calls after reading MPS."""

import csv
import json
import gzip
import highspy as hs
from run85 import HERE, source


def prove(path, incumbent, witnesses):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) != hs.HighsStatus.kError
    p = h.getLp()
    assert p.sense_ == hs.ObjSense.kMinimize and p.offset_ == 0
    (z,) = [j for j, c in enumerate(p.col_cost_) if c]
    assert abs(p.col_cost_[z]) == 1
    for j, (lo, u, t) in enumerate(
        zip(p.col_lower_, p.col_upper_, p.integrality_, strict=True)
    ):
        if j != z:
            assert lo >= 0 and u <= 1 and t == hs.HighsVarType.kInteger
    a = p.a_matrix_
    assert a.format_ == hs.MatrixFormat.kColwise
    ptr, idx, vals = a.start_, a.index_, a.value_

    def column(j):
        return range(ptr[j], ptr[j + 1])

    (k,) = column(z)
    eq = idx[k]
    assert p.row_lower_[eq] == p.row_upper_[eq] == 0 and abs(vals[k]) == 1
    assert all(int(v) == v for v in vals)
    # Recompute row activities and objectives as Python integers on the
    # original model, including the unpriced outputs and reverse links.
    names = list(p.col_names_)
    assert len(set(names)) == len(names)
    lo, hi = p.col_lower_, p.col_upper_
    lower, upper = p.row_lower_, p.row_upper_
    for witness in witnesses:
        assert witness.keys() <= set(names)
        x = [witness.get(n, 0) for n in names]
        assert all(
            int(v) == v and lb <= v <= u for v, lb, u in zip(x, lo, hi, strict=True)
        )
        assert x[z] * p.col_cost_[z] == incumbent
        activities = [0] * p.num_row_
        for j, v in enumerate(x):
            if v:
                for k in column(j):
                    activities[idx[k]] += int(v) * int(vals[k])
        assert all(
            lb <= v <= u for v, lb, u in zip(activities, lower, upper, strict=True)
        )
    price = {}
    for j in range(p.num_col_):
        if j == z:
            continue
        for k in column(j):
            if idx[k] == eq:
                assert j not in price and int(vals[k]) == vals[k]
                price[j] = -int(vals[k]) * int(p.col_cost_[z]) * int(vals[ptr[z]])
    # For each priced y, find either a packing row forcing y=0 if a
    # blocker is active, or a covering row forcing y=1 if none is active.
    h.ensureRowwise()
    b = h.getLp().a_matrix_
    assert b.format_ == hs.MatrixFormat.kRowwise
    ptr2, idx2, v2 = b.start_, b.index_, b.value_
    upper = p.row_upper_
    masks = {}
    groups = {}
    for bit, (j, c) in enumerate(price.items()):
        for k in column(j):
            i = idx[k]
            if i == eq:
                continue
            if c < 0 and not (upper[i] == vals[k] and vals[k] > 0):
                continue
            if c > 0 and not (upper[i] < 0):
                continue
            terms = [t for t in range(ptr2[i], ptr2[i + 1]) if idx2[t] != j]
            if any(
                idx2[t] in price or idx2[t] == z or (c < 0 and v2[t] <= 0)
                for t in terms
            ):
                continue
            for t in terms:
                col = idx2[t]
                masks[col] = masks.get(col, 0) | (1 << bit)
            groups[c] = groups.get(c, 0) | (1 << bit)
            break
        else:
            raise AssertionError(("missing implication", j))
    benefit = [(-c, m) for c, m in groups.items() if c < 0]
    penalty = [(c, m) for c, m in groups.items() if c > 0]

    def weight(mask, parts):
        return sum(w * (mask & m).bit_count() for w, m in parts)

    moves = sorted(set(masks.values()), key=lambda m: -weight(m, penalty))
    # Independent proof by enumeration of retained reward sets.
    # Every selection retaining S can use only moves disjoint from S.
    # Grant it ALL these moves for free against the penalties.
    seen = set()
    stack = [sum(mask for _, mask in benefit)]
    while stack:
        live = stack.pop()
        if live in seen:
            continue
        seen.add(live)
        if len(seen) > 2_000_000:
            raise RuntimeError("proof budget")
        gross = weight(live, benefit)
        if gross <= -incumbent:
            continue
        free = 0
        for move in moves:
            if live & move:
                stack.append(live & ~move)
            else:
                free |= move
        assert gross - weight(~free, penalty) <= -incumbent, (
            "projection may improve incumbent"
        )
    visited = len(seen)
    print(
        len(price),
        "priced binaries",
        len(moves),
        "unique choices",
        visited,
        "states, lower bound",
        incumbent,
    )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("assertions required")
    rows = list(csv.DictReader((HERE / "proved.csv").open()))
    archive = json.loads(gzip.decompress((HERE / "final-layouts.json.gz").read_bytes()))
    for n in ["k1mushroom", "splice1k1", "hypothyroid-k1"]:
        print(n, flush=True)
        (r,) = [r for r in rows if r["instance"] == n and r["build"] == "edge"]
        with source(n) as f:
            witnesses = [v for k, v in archive.items() if k.endswith(f"-{n}-2-0-edge")]
            assert (
                len(witnesses) == 6
                and r["status"] == "Optimal"
                and r["dual"] == r["primal"]
            )
            for file, tag, sec in [
                ("proved", "provededge", 2),
                ("release", "releaseedge", 2),
                ("long", "long", 10),
            ]:
                extra = json.loads(
                    gzip.decompress((HERE / (file + ".json.gz")).read_bytes())
                )
                witnesses.append(extra[f"transfer85-{tag}-{n}-{sec}-0-edge"])
            prove(f, float(r["primal"]), witnesses)
