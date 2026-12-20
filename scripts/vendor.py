"""Run hash-pinned original Hexaly examples. No copyrighted source in the crate."""
import argparse
import csv
from fractions import Fraction
import hashlib
import json
import math
from pathlib import Path
import subprocess
import sys
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
BINARY = ROOT / "target/release/edgesolver"
MANIFEST = json.loads((ROOT / "specs/vendor-manifest.json").read_text())
if not __debug__:
    raise RuntimeError("validation requires Python assertions")


def unpack(source, work, fetch=False):
    for name, files in MANIFEST.items():
        path = source / (name + ".zip")
        if not path.exists() and fetch:
            source.mkdir(exist_ok=True, parents=True)
            url = f"https://www.hexaly.com/examples/last/{name}.zip"
            subprocess.run(["curl", "--proto", "=https", "-fsSL", url, "-o", path], check=True)
        with zipfile.ZipFile(path) as z:
            for filename, expected in files.items():
                prefix = "" if filename.endswith(".hxm") else "instances/"
                entry = z.getinfo(f"{name}/{prefix}{filename}")
                assert entry.file_size < 10_000_000
                raw = z.read(entry)
                if hashlib.sha256(raw).hexdigest() != expected:
                    raise ValueError(f"changed upstream file {filename}, review before using")
                (work / filename).write_bytes(raw)


def ints(s):
    return list(map(int, s.split()))


def cover(groups, n, first=0):
    assert all(groups) and sorted(i for row in groups for i in row) == list(range(first, first+n))


def close(a, b):
    assert math.isclose(a, b, rel_tol=1e-9, abs_tol=1e-8), (a, b)


def check(name, data, output, result, require_exact=True):
    """Reconstruct feasibility and objective from the solution file and raw instance."""
    assert result["status"] in ("Optimal", "Feasible") and result["violation"] == 0
    x = result["decisions"]
    lines = [l.strip() for l in data.strip().splitlines()]
    sol = output.strip().splitlines()
    obj = result["objectives"]
    if name in ("toy", "knapsack"):
        n, *a, cap = ints(data)
        w, v = a[:n], a[n:]
        chosen = ([i for i in range(n) if x[f"x_{i}"]] if name == "toy"
                  else ints(sol[1]))
        assert len(set(chosen)) == len(chosen) and all(0 <= i < n for i in chosen)
        assert sum(w[i] for i in chosen) <= cap
        score = sum(v[i] for i in chosen)
        if name != "toy":
            close(int(sol[0]), score)
        if n <= 100 and require_exact:
            # Two distinct rows, unlike the in-place Rust recurrence.
            best = [0] * (cap + 1)
            for mass, value in zip(w, v):
                best = best[:mass] + [max(a, b+value) for a, b in zip(best[mass:], best)]
            assert score == best[-1] and result["status"] == "Optimal"
        if n >= 10000 and require_exact:
            # An independent fractional relaxation certifies these particular
            # integer objectives even without reproducing the core reduction.
            room, bound = cap, Fraction(0)
            for i in sorted(range(n), key=lambda j: Fraction(v[j], w[j]), reverse=True):
                used = min(w[i], room)
                bound += Fraction(v[i]*used, w[i])
                room -= used
                if not room:
                    break
            assert score == math.floor(bound) and result["status"] == "Optimal"
    elif name == "tsp":
        n = int(next(l.split(":")[1] for l in lines if l.startswith("DIMENSION")))
        cost = ints(data.split("EDGE_WEIGHT_SECTION")[1].split("EOF")[0])
        p = ints(sol[1])
        cover([p], n)
        score = sum(cost[i*n+j] for i, j in zip(p, p[1:]+p[:1]))
        assert int(sol[0]) == score
    elif name == "maxcut":
        n, m = ints(lines[0])
        bits = dict(map(ints, sol[1:]))
        assert len(sol) == n+1 and set(bits) == set(range(1, n+1)) and set(bits.values()) <= {0, 1}
        assert len(lines) == m+1
        score = sum(w for i, j, w in map(ints, lines[1:]) if bits[i] != bits[j])
        assert score == int(sol[0])
    elif name == "kmeans":
        n, d = ints(lines[0])
        points = [list(map(float, l.split()[:d])) for l in lines[1:]]
        clusters = list(map(ints, sol[2:]))
        assert len(clusters) == int(sol[1]) == (3 if n == 150 else 4)
        cover(clusters, n)
        score = 0
        for row in clusters:
            for col in zip(*(points[i] for i in row)):
                mean = math.fsum(col)/len(row)
                score += math.fsum((v-mean)**2 for v in col)
        close(float(sol[0]), score)
    elif name == "flowshop":
        n, machines, _, _, _, *times = ints(data)
        order = ints(sol[1])
        cover([order], n)
        ends = [0]*machines
        for job in order:
            prev = 0
            for m in range(machines):
                prev = ends[m] = max(ends[m], prev)+times[m*n+job]
        score = ends[-1]
        assert score == int(sol[0])
    elif name == "jobshop":
        jobs, machines = ints(lines[1])[:2]
        assert len(sol) == machines
        def start(j, m):
            return x[f"start(tasks[{j}][{m}])"]
        def end(j, m):
            return x[f"end(tasks[{j}][{m}])"]
        score = 0
        for j in range(jobs):
            prev = 0
            for duration, idx in zip(ints(lines[3+j]), ints(lines[4+jobs+j])):
                m = idx-1
                assert start(j, m) >= prev and end(j, m)-start(j, m) == duration
                prev = end(j, m)
            score = max(score, prev)
        for m, row in enumerate(map(ints, sol)):
            cover([row], jobs)
            assert all(end(a, m) <= start(b, m) for a, b in zip(row, row[1:]))
    elif name == "cvrp":
        cap = int(next(l.split(":")[1] for l in lines if l.startswith("CAPACITY")))
        a, b, c = map(lines.index, ("NODE_COORD_SECTION", "DEMAND_SECTION", "DEPOT_SECTION"))
        pts = {i: (u, v) for i, u, v in map(ints, lines[a+1:b])}
        demand = dict(map(ints, lines[b+1:c]))
        routes = list(map(ints, sol[1:]))
        cover(routes, len(pts)-1, 2)
        dist = 0
        for row in routes:
            assert sum(demand[i] for i in row) <= cap
            dist += sum(int(math.dist(pts[i], pts[j]) + .5) for i, j in zip([1]+row, row+[1]))
        assert ints(sol[0]) == obj == [len(routes), dist]
        return
    elif name == "qap":
        n, *ab = ints(data)
        p = ints(sol[1])
        cover([p], n)
        score = sum(ab[i*n+j]*ab[n*n+p[i]*n+p[j]] for i in range(n) for j in range(n))
        assert ints(sol[0]) == [n, score]
    elif name.startswith("bin_packing"):
        n, cap = ints(data)[:2]
        conflict = name.endswith("conflicts")
        rows = list(map(ints, lines[1 if conflict else 2:]))
        w = [r[int(conflict)] for r in rows]
        bins = []
        for line in sol:
            label, ids = line.split("| Items:")
            row = ints(ids)
            assert sum(w[i] for i in row) == int(label.split(":")[1]) <= cap
            if conflict:
                for i in row:
                    assert all(j-1 not in row for j in rows[i][2:])
            bins.append(row)
        cover(bins, n)
        score = len(bins)
        assert score == math.ceil(sum(w)/cap)
    elif name == "facility_location":
        n, _, p, *matrix = ints(data)
        sites = ints(sol[1])
        assert len(sites) == len(set(sites)) <= p and all(0 <= j < n for j in sites)
        score = sum(min(matrix[i*n+j] for j in sites) for i in range(n))
        assert score == int(sol[0])
    elif name == "car_sequencing":
        n, opts, classes = ints(lines[0])
        rows = list(map(ints, lines[3:]))
        seq = ints(sol[1])
        assert len(seq) == n and len(rows) == classes
        assert all(seq.count(i) == count for i, count, *_ in rows)
        score = 0
        for o, (cap, width) in enumerate(zip(ints(lines[1]), ints(lines[2]))):
            for j in range(n-width+1):
                score += max(0, sum(rows[i][o+2] for i in seq[j:j+width])-cap)
        assert score == int(sol[0])
    elif name == "smallest_circle":
        a, b, r = [float(s.split("=")[1]) for s in sol]
        score = max(math.dist((a, b), ints(l)) for l in lines[1:])
        close(score, r)
    elif name == "optimal_bucket":
        area, volume, big, small, height = map(float, output.split())
        assert all(0 <= v <= 1 for v in (big, small, height)) and area <= math.pi+1e-9
        close(area, math.pi*(small**2+(big+small)*math.hypot(big-small, height)))
        score = math.pi*height*(big**2+small*big+small**2)/3
        close(volume, score)
    else:
        raise ValueError(name)
    assert len(obj) == 1
    close(obj[0], score)


def cases():
    for name, files in MANIFEST.items():
        for instance in [i for i in files if not i.endswith(".hxm")] or [""]:
            extra = []
            if name == "kmeans":
                extra = ["k=3" if instance == "iris.dat" else "k=4"]
            yield name, instance, extra
    for size in (32, 33):
        yield "cvrp", f"A-n{size}-k5.vrp", ["hxIterationLimit=500000", "--starts", "24"]
    yield "cvrp", "A-n33-k5.vrp", ["hxIterationLimit=4000000", "--starts", "160", "hxTimeLimit=120"]
    yield "qap", "esc32a.dat", ["hxIterationLimit=50000000", "--starts", "320", "hxTimeLimit=120"]
    yield "flowshop", "tai20_10.txt", ["--starts", "48"]


def run(work, binary, name, instance, extra, dest):
    args = [binary, work / (name+".hxm"), *extra]
    if instance:
        args.append(f"inFileName={work/instance}")
    if name != "toy":
        key = "outFileName" if name == "jobshop" else "solFileName"
        args.append(f"{key}={dest}")
    result = json.loads(subprocess.check_output(args, timeout=120))
    output = dest.read_text() if name != "toy" else ""
    data = (work / (instance or "toy.in")).read_text() if instance or name == "toy" else ""
    check(name, data, output, result)
    return result


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--archives", type=Path, default=ROOT/"tmp/vendor")
    p.add_argument("--fetch", action="store_true", help="download missing public archives")
    p.add_argument("--check-quality", action="store_true", help="require recorded objectives or better")
    p.add_argument("--binary", type=Path, default=BINARY)
    p.add_argument("--solutions", type=Path, help="new directory to save validated outputs")
    args = p.parse_args()
    if args.solutions:
        args.solutions.mkdir(parents=True)
    targets = {}
    if args.check_quality:
        with (ROOT/"specs/compatibility.csv").open() as f:
            targets = {(r["model"], r["instance"], r["args"]): list(map(float,r["objectives"].split()))
                       for r in csv.DictReader(f)}
    csvout = csv.writer(sys.stdout, lineterminator="\n")
    csvout.writerow(["model", "instance", "args", "method", "status", "objectives", "probes"])
    with tempfile.TemporaryDirectory() as td:
        work = Path(td)
        unpack(args.archives, work, args.fetch)
        for i, (name, instance, extra) in enumerate(cases()):
            stem = f"{i:02}-{name}-{instance}"
            dest = (args.solutions or work) / (stem+".sol")
            res = run(work, args.binary, name, instance, extra, dest)
            if args.check_quality:
                expected = targets.pop((name,instance," ".join(extra)))
                sign = -1 if name in ("knapsack", "toy", "optimal_bucket", "maxcut") else 1
                actual = res["objectives"]
                assert len(actual)==len(expected)
                assert [sign*v for v in actual] <= [sign*v for v in expected] or all(
                    math.isclose(x,y,abs_tol=1e-7) for x,y in zip(actual, expected)), (stem, expected, actual)
            if args.solutions:
                dest.with_suffix(".json").write_text(json.dumps(res, indent=2))
            csvout.writerow([name, instance, " ".join(extra), res["method"], res["status"],
                             " ".join(map(str, res["objectives"])), res["probes"]])
            sys.stdout.flush()
    assert not targets, targets


if __name__ == "__main__":
    main()
