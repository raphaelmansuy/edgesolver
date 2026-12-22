# Replaying the scheduling and pricing experiments

[Report](../75-schedules-and-prices.md) · [Frozen panel](../assessment71/panel.csv) · [Binary hashes](binaries.txt) · [Sparse assignments](points.json)

Use the environment and twelve original MPS files from [assessment 71](../assessment71/README.md). The independent network checker also uses a C++17 compiler. Run from the repository root with Python assertions enabled. The recorded runs used an Apple M4 Max on macOS arm64, Rust 1.95, Python 3.12, NumPy 2.5.5, HiGHS 1.16.1 and SCIP 10.0.2 via PySCIPOpt 6.3.0.

## Offline replay

The verifier regenerates the redundant-row deletion and permutations in the input cache. It leaves the twelve originals and recorded results intact.

```sh
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/projection75
"$py" "$d/verify75.py"
```

[verify75.py](verify75.py) validates the schedule of calls, hashes, original assignments, equality of named matrices after permutations, and paired metrics. It uses the independent checks from [assessment 74](../circuits74/README.md) for the three earlier optima. [lecture.py](lecture.py) checks a supplied [partition and four disjoint sets](cores.json) against the original matrix. It exhausts the combinations of minimum-cost choices using NumPy integer arithmetic. It never calls an optimizer. The group indices refer to the original file only. The Rust solver constructs its own partition on every invocation.

The rational trento1 check reuses the [independent LP prices](../assessment71/prices.json) and [box calculation](../assessment71/box.py). The deleted row is redundant by nonnegativity. The original and reduced integer programs therefore share the same bound. For the academic timetable, the zero lower bound follows from nonnegative costs, variables and offset. The remaining outputs are checked for consistency against available feasible values. Peer bounds are not certified by replay.

## Fresh run

Use a scratch checkout to preserve the recorded evidence. Build the release CLI from commit `44ae10b` in a separate checkout and copy it to `tmp/74/final`. Keep the git history for the pricing comparison. The current checkout should contain the candidate code and the original inputs.

```sh
set -e
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/projection75
mkdir -p tmp/75 tmp/audit67
cargo build --release --locked
cp target/release/edgesolver tmp/75/final
shasum -a 256 tmp/74/final tmp/75/final > "$d/binaries.txt"
for s in base highs scip
do
  "$py" "$d/run75.py" "$s" tmp/74/final > "$d/$s.csv"
done
for s in shuffle edge
do
  "$py" "$d/run75.py" "$s" tmp/75/final > "$d/$s.csv"
done
for s in repeat short
do
  "$py" "$d/run75.py" "$s" tmp/74/final tmp/75/final > "$d/$s.csv"
done
"$py" "$d/work.py" > "$d/work.csv"
"$py" "$d/verify75.py" --pack
"$py" "$d/verify75.py"
cargo test --release --locked --no-fail-fast
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
ruff check "$d"
ruff format --check "$d"
```

The [fixed iteration probe](work.py) compiles the two cover pricing routines against the same LP implementation. It substitutes iteration caps for deadline checks and uses the public safe-bound method. That wrapper also considers the trivial zero bound. The positive results at all six checkpoints make this fallback immaterial. An iteration in the active-set method may visit fewer columns. These counts do not measure equal processor work.

The [trial runner](run75.py) uses the [common harness](../audit67/run.py). Two workers run separate panel cases, while repeats run one solve at a time within each series. Each peer is requested to use four threads. EdgeSolver timings include process launch, input parsing and output. Peer timings cover optimization after model loading. Deadlines are cooperative. The original machine was shared with development activity, including a release test compilation during part of the candidate panel and an overlapping short repeat series. Repeat orders are seeded. Output from time-limited runs may vary. The replay checks for missing candidate points as a regression.
