"""Permute only the row declarations, or column blocks within integrality runs."""

from concurrent.futures import ProcessPoolExecutor
import csv
from itertools import groupby
from pathlib import Path
import random
import sys
import highspy as hs

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "audit67"))
from run import solve  # noqa: E402


def signature(path):
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(path)) != hs.HighsStatus.kError
    p = h.getLp()
    a = p.a_matrix_
    indices, values = a.index_, a.value_
    assert a.format_ == hs.MatrixFormat.kColwise
    names = list(p.row_names_)
    cols = list(p.col_names_)
    assert len(set(names)) == p.num_row_ and len(set(cols)) == p.num_col_
    return (
        p.sense_,
        p.offset_,
        dict(zip(names, zip(p.row_lower_, p.row_upper_))),
        dict(zip(cols, zip(p.col_lower_, p.col_upper_, p.col_cost_, p.integrality_))),
        {
            c: sorted((names[i], v) for i, v in zip(indices[lft:r], values[lft:r]))
            for c, lft, r in zip(cols, a.start_, a.start_[1:])
        },
    )


def original(name):
    return Path("tmp/review69") / (name + ".mps")


def variant(name, mode):
    return (
        original(name)
        if mode == "original"
        else Path("tmp/71") / (name + "-" + mode + ".mps")
    )


def prepare(name, modes=("rows", "columns"), source=None):
    source = source or original(name)
    lines = source.read_bytes().splitlines(keepends=True)
    start, middle, end = [
        next(i for i, line in enumerate(lines) if line.strip() == tag)
        for tag in (b"ROWS", b"COLUMNS", b"RHS")
    ]
    key = signature(source)
    for mode in modes:
        rng = random.Random("9d7cace-" + mode + name)
        out = lines.copy()
        if mode != "columns":
            indices = [
                i
                for i in range(start + 1, middle)
                if lines[i].split() and lines[i].split()[0] in (b"L", b"G", b"E")
            ]
            rows = [lines[i] for i in indices]
            rng.shuffle(rows)
            for i, line in zip(indices, rows):
                out[i] = line
        if mode != "rows":
            gen = []
            chunk = []

            def flush():
                rng.shuffle(chunk)
                for block in chunk:
                    gen.extend(block)
                chunk.clear()

            for _, part in groupby(
                lines[middle + 1 : end], lambda line: line.split()[0]
            ):
                block = list(part)
                if any(b"'MARKER'" in line for line in block):
                    flush()
                    gen.extend(block)
                else:
                    chunk.append(block)
            flush()
            out[middle + 1 : end] = gen
        assert out != lines and len(lines) == len(out)
        path = variant(name, mode)
        path.write_bytes(b"".join(out))
        assert signature(path) == key, name


def run(job):
    name, mode = job
    rec = solve(
        (name, 0, 2, "edge"),
        variant(name, mode),
        prefix="audit71-" + mode + "-",
        original=original(name),
    )
    rec["layout"] = mode
    return rec


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    names = [
        r["instance"]
        for r in csv.DictReader((HERE.parent / "review69/panel.csv").open())
    ]
    for n in names:
        prepare(n)
    if "--prepare" in sys.argv:
        sys.exit()
    labels = ["original", "rows", "columns"]
    jobs = [(n, labels[(i + j) % 3]) for j in range(3) for i, n in enumerate(names)]
    with ProcessPoolExecutor(3) as pool:
        for i, r in enumerate(pool.map(run, jobs)):
            if not i:
                w = csv.DictWriter(sys.stdout, fieldnames=list(r), lineterminator="\n")
                w.writeheader()
            w.writerow(r)
            sys.stdout.flush()
