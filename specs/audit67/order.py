"""Paired tests on fixed development cases. Run from project root."""

import csv
import json
from pathlib import Path
import random
import sys
from concurrent.futures import ProcessPoolExecutor
from itertools import groupby

import highspy as hs
from run import HERE, digest, solve

DATA = Path("tmp/audit67")
ROOTS = [Path("tmp") / p for p in ("miplib2017", "suites/miplib2017_extra", "unseen")]


def permute(path, out, seed, mode="both"):
    rng = random.Random(seed)
    lines = path.read_text().splitlines(keepends=True)
    section = None
    segment = []

    def flush():
        blocks = [
            list(g)
            for _, g in groupby(
                (lines[i] for i in segment),
                key=lambda line: line.split()[0]
                if section == "COLUMNS"
                else line.split()[1],
            )
        ]
        rng.shuffle(blocks)
        for i, line in zip(
            segment, (line for block in blocks for line in block), strict=True
        ):
            lines[i] = line
        segment.clear()

    for i, line in enumerate(lines):
        if not line.strip() or line.startswith("*"):
            continue
        if not line[0].isspace():
            flush()
            section = line.split()[0]
        elif mode != "columns" and section == "ROWS" and line.split()[0] != "N":
            segment.append(i)
        elif mode != "rows" and section == "COLUMNS":
            if "'MARKER'" in line:
                flush()
            else:
                segment.append(i)
    flush()
    out.write_text("".join(lines))


def signature(path):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) != hs.HighsStatus.kError
    lp = h.getLp()
    a = lp.a_matrix_
    assert a.format_ == hs.MatrixFormat.kColwise
    rows = lp.row_names_
    cols = lp.col_names_
    assert len(set(rows)) == lp.num_row_ and len(set(cols)) == lp.num_col_
    lower, upper, cost, integer = (
        lp.col_lower_,
        lp.col_upper_,
        lp.col_cost_,
        lp.integrality_,
    )
    start, idx, val = a.start_, a.index_, a.value_
    return (
        lp.sense_,
        lp.offset_,
        dict(zip(rows, zip(lp.row_lower_, lp.row_upper_, strict=True), strict=True)),
        {
            col: (
                lower[j],
                upper[j],
                cost[j],
                integer[j],
                sorted((rows[idx[k]], val[k]) for k in range(start[j], start[j + 1])),
            )
            for j, col in enumerate(cols)
        },
    )


def case(name):
    path = next(p / (name + ".mps") for p in ROOTS if (p / (name + ".mps")).exists())
    model = signature(path)
    for variant in (67, 68):
        out = DATA / str(variant) / path.name
        permute(path, out, variant)
        assert signature(out) == model and digest(path) != digest(out), name
    return path


def experiment(job):
    path, variant = job
    source = path if variant == 0 else DATA / str(variant) / path.name
    row = solve((path.stem, 0, 2, "edge"), source, str(variant) + "-", path)
    return dict(order=variant, **row)


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("Enable assertions")
    for variant in (67, 68):
        (DATA / str(variant)).mkdir(exist_ok=True, parents=True)
    names = [
        *json.loads((HERE.parent / "covers/points.json").read_text()),
        "ns1208400",
        "assign1-5-8",
        "markshare2",
        "neos5",
        "timtab1",
    ]
    cases = list(map(case, names))
    jobs = [
        (p, [0, 67, 68][(k + i) % 3]) for k in range(3) for i, p in enumerate(cases)
    ]
    with ProcessPoolExecutor(3) as pool:
        for i, row in enumerate(pool.map(experiment, jobs)):
            if not i:
                w = csv.DictWriter(
                    sys.stdout, fieldnames=list(row), lineterminator="\n"
                )
                w.writeheader()
            w.writerow(row)
            sys.stdout.flush()
