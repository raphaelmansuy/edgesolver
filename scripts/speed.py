"""Paired release CLI comparisons, with independent rescoring outside the clock."""
import argparse
import csv
import json
import math
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile
from time import perf_counter_ns

from vendor import BINARY, ROOT, check, unpack


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--baseline", type=Path, help="optional 0.1 release executable")
    p.add_argument("--binary", type=Path, default=BINARY)
    p.add_argument("--archives", type=Path, default=ROOT/"tmp/vendor")
    p.add_argument("--repeat", type=int, default=5)
    args = p.parse_args()
    assert args.repeat >= 1
    csvout = csv.writer(sys.stdout, lineterminator="\n")
    csvout.writerow(["comparison", "instance", "starts", "trial", "baseline_ms", "new_ms",
                     "baseline_cost", "new_cost"])
    with tempfile.TemporaryDirectory() as td:
        work = Path(td)
        unpack(args.archives, work)
        raw = (ROOT/"data/iris.csv").read_text().replace(",", " ")
        (work/"uci.txt").write_text(raw)
        points = [list(map(float, l.split())) for l in raw.splitlines()]

        def measure(name, instance, extra, starts, old, trial):
            legacy = name in ("iris", "capacity")
            model = (ROOT/"examples" if legacy else work) / (name+".hxm")
            cmd = [args.baseline if old and legacy else args.binary, model,
                   f"inFileName={work/instance}", "--starts", str(starts), *extra]
            dest = work/f"{name}-{instance}-{old}-{trial}.sol"
            if not legacy:
                cmd.append(f"solFileName={dest}")
                if old:
                    cmd.append("--generic")
            start = perf_counter_ns()
            stdout = subprocess.check_output(cmd, timeout=90, stderr=subprocess.PIPE)
            ms = (perf_counter_ns()-start)/1e6
            result = json.loads(stdout)
            score, = result["objectives"]
            if name == "capacity":
                selected = [i for i in range(10000) if result["decisions"][f"chosen[{i}]"]]
                check("knapsack", (work/instance).read_text(),
                      f"{int(score)}\n"+" ".join(map(str, selected)),result, require_exact=not old)
            elif legacy:
                assert result["violation"] == 0 and result["status"] == "Feasible"
                mu = [[result["decisions"][f"mu[{c}][{j}]"] for j in range(4)] for c in range(3)]
                assert all(min(col) <= v <= max(col) for row in mu for col, v in zip(zip(*points), row))
                cost = sum(min(math.dist(p, row)**2 for row in mu) for p in points)
                assert math.isclose(score, cost, rel_tol=1e-10)
            else:
                check(name, (work/instance).read_text(), dest.read_text(), result, require_exact=not old)
            return ms, score

        cases = [("kmeans", "iris.dat", ["k=3"], 12),
                 ("kmeans", "ruspini.dat", ["k=4"], 12),
                 ("facility_location", "pmed1.in", [], 12),
                 ("knapsack", "kp_100_1.in", [], 12),
                 ("qap", "esc32a.dat", [], 12), ("maxcut", "g05_60.0", [], 12)]
        if args.baseline:
            cases.append(("capacity", "kp_10000_1.in", [], 12))
            cases.extend(("iris", "uci.txt", ["n=150", "k=3", "hxIterationLimit=200000"], starts)
                         for starts in (12, 32))
        for name, instance, extra, starts in cases:
            comparison = "v0.1" if name in ("iris", "capacity") else "generic"
            times = [[], []]
            for trial in range(args.repeat+1):
                pair = {old: measure(name, instance, extra, starts, old, trial)
                        for old in ([True, False] if trial % 2 else [False, True])}
                (a, x), (b, y) = pair[True], pair[False]
                assert y >= x if name in ("knapsack","capacity","maxcut") else y <= x+1e-7
                if trial:
                    times[0].append(a)
                    times[1].append(b)
                    csvout.writerow([comparison, instance, starts, trial, a, b, x, y])
                    sys.stdout.flush()
            old, new = map(statistics.median, times)
            print(f"{comparison} {instance} {starts}: {old:.3f} / {new:.3f} = {old/new:.1f}x, {x} to {y}",
                  file=sys.stderr)


if __name__ == "__main__":
    main()
