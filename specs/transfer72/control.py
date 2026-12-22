"""Delete a redundant binary support row and measure loss of the warm start."""

import csv
import json
import sys
from pathlib import Path
import highspy as hs
from trial import HERE, solve
from order import signature
from verify import check, read

name = "trento1"
source = Path("tmp/71/trento1.mps")
path = Path("tmp/71/support-deleted.mps")


def prepare():
    h = hs.Highs()
    h.silent()
    assert h.readModel(str(source)) == hs.HighsStatus.kOk
    h.ensureRowwise()
    p = h.getLp()
    a = p.a_matrix_
    ix, v = a.index_, a.value_
    candidates = []
    for i, (lo, hi) in enumerate(zip(p.row_lower_, p.row_upper_)):
        if lo > 0 or hi != float("inf"):
            continue
        if all(
            v[k] > 0 and p.col_lower_[ix[k]] >= 0
            for k in range(a.start_[i], a.start_[i + 1])
        ):
            candidates.append(p.row_names_[i])
    (key,) = candidates
    # Filter only single-pair records. Compare the result to the entire
    # expected named matrix, domains, bounds, offset and objective.
    lines = source.read_bytes().splitlines(keepends=True)
    path.write_bytes(
        b"".join(line for line in lines if key.encode() not in line.split())
    )
    want = signature(source)
    del want[2][key]
    for col, entries in want[4].items():
        want[4][col] = [t for t in entries if t[0] != key]
    assert signature(path) == want


def measure(label):
    for budget in (2, 10):
        r = solve(
            (name, 0, budget, "edge" if label == "base" else label),
            path,
            prefix=f"transfer72-{tag(label)}-",
            binary="tmp/70/v17" if label == "base" else "target/release/edgesolver",
        )
        r["solver"] = label
        if budget == 2:
            w = csv.DictWriter(sys.stdout, fieldnames=r, lineterminator="\n")
            w.writeheader()
        w.writerow(r)
        sys.stdout.flush()


def tag(label):
    return "deleted" if label == "edge" else "deleted-" + label


def verify(pack):
    file = HERE / "control.json"
    points = {} if pack else json.loads(file.read_bytes())
    rows = []
    for label in ("edge", "base", "highs", "scip"):
        data = read("control.csv" if label == "edge" else f"control-{label}.csv")
        assert [r["budget"] for r in data] == ["2", "10"] and all(
            r["solver"] == label for r in data
        )
        rows.extend(dict(r, tag=tag(label)) for r in data)
    ref = next(
        r["reference"]
        for r in read("../assessment71/panel.csv")
        if r["instance"] == name
    )
    used = check(path, rows, ref, points, pack, "transfer72")
    assert used == points.keys()
    print(len(used), "assignments from", len(rows), "runs")
    if pack:
        file.write_text(
            json.dumps(points, sort_keys=True, separators=(",", ":")) + "\n"
        )


if __name__ == "__main__":
    if not __debug__:
        raise RuntimeError("enable assertions")
    prepare()
    if "--run" in sys.argv:
        measure(sys.argv[2])
    else:
        verify("--pack" in sys.argv)
