"""Compare the research implementation of RECORD on the same 0-1 inputs."""

import argparse
import csv
from fractions import Fraction
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile

from market import ROOT, HERE, INPUTS, check, fetch_file, prepare, ints

REV = "e25e9facb27438db3212956c07f247cc165aac1a"
SHA = "aa477bb475a181b7729e97d75dd8053b1fb8ecfaf9a4182c9fb863e7ed1d59bb"
URL = (
    "https://gitlab.com/api/v4/projects/renanfernandofranco%2Frecord/repository/files/source%2FRECORD.cpp/raw?ref="
    + REV
)

# Replace only the upstream CLI driver. Read the exact same file bytes as
# Kortral, time model building and Solve separately, export selected items.
DRIVER = r"""
int main() {
    cin.tie(nullptr)->sync_with_stdio(false);
    clock_gettime(CLOCK_MONOTONIC, &t0);
    int n;
    cin >> n;
    Solver solver(n);
    vector<ll> weights(n);
    for (auto &w : weights) cin >> w;
    for (auto w : weights) {
        ll p;
        cin >> p;
        solver.add_item(p, w);
    }
    ll capacity;
    cin >> capacity;
    double setup = give_time();
    clock_gettime(CLOCK_MONOTONIC, &t0);
    ll score = solver.Solve(capacity);
    double elapsed = give_time();
    cout << fixed << setprecision(9) << setup << " " << elapsed << "\n";
    cout << score << "\n";
    for (auto &item : solver.items) {
        if (item.val != 0 && item.val != 1) return 2;
        if (item.val) cout << item.id << " ";
    }
    cout << "\n";
}
"""


def build(work, fetch):
    src = ROOT / "tmp/market-data/RECORD.cpp"
    fetch_file(src, URL, fetch)
    assert hashlib.sha256(src.read_bytes()).hexdigest() == SHA
    body, original = src.read_text().split("int main () {")
    assert "solver.Solve (W)" in original
    path = work / "record.cpp"
    path.write_text(body + DRIVER)
    exe = work / "record"
    subprocess.run(
        ["clang++", "-std=c++17", "-O3", "-DNDEBUG", path, "-o", exe], check=True
    )
    return exe


def bound(data):
    n, *wv, room = ints(data)
    weights, profits = wv[:n], wv[n:]
    total = Fraction(0)
    for i in sorted(
        range(n), key=lambda i: Fraction(profits[i], weights[i]), reverse=True
    ):
        take = min(room, weights[i])
        total += Fraction(take * profits[i], weights[i])
        room -= take
        if not room:
            break
    return total


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--fetch", action="store_true")
    args = parser.parse_args()
    output = csv.writer(sys.stdout, lineterminator="\n")
    output.writerow(
        "family,instance,engine,seed,limit_s,setup_ms,solve_ms,status,objective,bound,vehicles,method".split(
            ","
        )
    )
    with (HERE / "references.csv").open() as f:
        refs = {row["instance"]: int(row["reference"]) for row in csv.DictReader(f)}
    with tempfile.TemporaryDirectory() as td:
        work = Path(td)
        prepare(work, args.fetch)
        exe = build(work, args.fetch)
        for member in INPUTS["knapsack"]:
            if member.endswith(".hxm"):
                continue
            name = Path(member).name
            data = (work / name).read_bytes()
            upper = bound(data)
            print(name, float(upper), file=sys.stderr)
            assert refs[name] <= int(upper)
            if name.startswith("kp_100000_"):
                assert refs[name] == int(upper)
            for trial in range(1, 4):
                raw = subprocess.check_output([exe], input=data, timeout=30).decode()
                times, witness = raw.split("\n", 1)
                setup, solve = map(float, times.split())
                score = int(witness.splitlines()[0])
                check(
                    "knapsack",
                    data.decode(),
                    witness,
                    dict(
                        status="Optimal", objectives=[score], decisions={}, violation=0
                    ),
                    require_exact=False,
                )
                assert score == refs[name]
                output.writerow(
                    [
                        "knapsack",
                        name,
                        "RECORD",
                        trial,
                        "",
                        round(setup * 1000, 6),
                        round(solve * 1000, 6),
                        "Optimal",
                        score,
                        score,
                        "",
                        "core DP",
                    ]
                )


if __name__ == "__main__":
    main()
