"""Join the two fixed-budget runs with the separately certified witness.

Check coverage, schedule costs and consistency of the search counters. Checking
the negative decision itself requires rerunning the Rust certifier.
"""

import csv
import json
import runpy
import subprocess
import sys
import zipfile

from vendor import ROOT

DATA = ROOT / "specs/learning"
SCRIPTS = ROOT / "scripts"


def group(path, orders, seconds):
    subprocess.run(
        [sys.executable, "-B", SCRIPTS / "shop-check.py", path, orders],
        stdout=sys.stderr,
        check=True,
    )
    with path.open() as f:
        rows = list(csv.DictReader(f))
    result = {r["instance"]: r for r in rows}
    assert len(result) == len(rows) == 53
    for r in rows:
        assert (r["threads"], r["seed"], int(r["seconds"])) == ("4", "1", seconds)
        lb, opt, ub = (int(r[k]) for k in ("lower_bound", "optimum", "makespan"))
        assert lb <= opt <= ub
        assert r["status"] == ("Optimal" if lb == ub else "Feasible")
    return result


def check_la29():
    discovery = json.loads((DATA / "la29-discovery.json").read_text())
    orders = discovery["orders"]
    reconstruct = runpy.run_path(str(SCRIPTS / "shop-check.py"))["reconstruct"]
    with zipfile.ZipFile(ROOT / "tmp/vendor/jobshop.zip") as z:
        cost = reconstruct(z.read("jobshop/instances/la29.txt").decode(), orders)
    assert discovery["solution"]["objectives"] == [cost]
    first = json.loads((DATA / "la29-proof.json").read_text())
    replay = json.loads((DATA / "la29-replay.json").read_text())
    assert all(first[k] == replay[k] for k in first if k != "elapsed")
    assert replay["status"] == "Optimal"
    assert replay["lower_bound"] == replay["makespan"] == cost
    splits = replay["splits"]
    assert len({(m, min(i, j), max(i, j)) for m, i, j in splits}) == len(splits)
    for m, i, j in splits:
        assert 0 <= m < len(orders) and orders[m].index(i) < orders[m].index(j)
    n = 1 << len(splits)
    assert n == replay["regions"] == replay["excluded"]
    completed = replay["completed"]
    assert sorted(r["id"] for r in completed) == list(range(n))
    assert all(
        r["excluded"] and 0 <= r["finished_s"] <= replay["elapsed"] for r in completed
    )
    counts = {r["id"]: r["conflicts"] for r in completed}
    assert sum(counts.values()) + replay["scout_conflicts"] == first["conflicts"]
    for line in (DATA / "la29-regions.log").read_text().splitlines():
        tag, k, key, count, end, when = line.split()
        assert (tag, key, end) == ("region", "conflicts", "elapsed")
        assert counts.pop(int(k)) == int(count)
        assert 0 <= float(when) <= first["elapsed"] + 0.005
    assert not counts
    return cost


def main():
    before = group(ROOT / "specs/shop/five.csv", ROOT / "specs/shop/orders.json", 5)
    five = group(DATA / "five.csv", DATA / "five-orders.json", 5)
    thirty = group(DATA / "thirty.csv", DATA / "thirty-orders.json", 30)
    assert before.keys() == five.keys() == thirty.keys()
    dedicated = check_la29()
    writer = csv.writer(sys.stdout, lineterminator="\n")
    writer.writerow(
        "instance optimum old_lb old_ub five_lb five_ub thirty_lb thirty_ub proof_source".split()
    )
    for name, old in before.items():
        cases = [old, five[name], thirty[name]]
        assert all(r["optimum"] == old["optimum"] for r in cases)
        bounds = [r[k] for r in cases for k in ("lower_bound", "makespan")]
        if five[name]["status"] == "Optimal":
            source = "five"
        elif thirty[name]["status"] == "Optimal":
            source = "thirty"
        else:
            assert name == "la29" and dedicated == int(old["optimum"])
            source = "dedicated"
        writer.writerow([name, old["optimum"], *bounds, source])


if __name__ == "__main__":
    main()
