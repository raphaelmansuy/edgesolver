# Reproducing the decision reduction experiments

[Engineering report](../74-decision-reduction.md) · [Frozen input panel](../assessment71/panel.csv) · [Binary hashes](binaries.txt)

The frozen baseline is the release binary from `e97333d`. All solver runs used seed zero. The panel contains the same twelve MIPLIB inputs as assessments 71–73, now used as development data. We reran all four solvers. The two workers in [trials.py](trials.py) run separate cases. [The shared harness](../audit67/run.py) requests four threads from each peer and times its optimization call after loading. EdgeSolver runs as a CLI, so its elapsed time includes loading and writing the solution. Timing comparisons are approximate.

The environment was macOS arm64, Rust 1.95.0, Python 3.12, HiGHS 1.16.1, NumPy 2.5.5 and PySCIPOpt 6.3.0. The independent network checker requires a C++17 compiler. It is outside the solver build.

## Replay saved results

Follow the [assessment 71 environment and MPS download instructions](../assessment71/README.md) for the twelve models in `tmp/71`. Run from the repository root with Python assertions enabled.

```sh
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/circuits74
"$py" "$d/verify74.py"
```

Replay uses [the archived assignments](points.json) and all CSV files. It regenerates the shuffled and synthetic cases. Each saved incumbent passes original-model checks in SCIP and a separate feasibility, integrality and objective evaluation using the HiGHS reader and NumPy. Input hashes and complete named-matrix equivalence are checked for permutations. The [shared scoring routine](../assessment71/replay.py) prints paired counts in the order better, tied, worse, EdgeSolver only, peer only, neither. The relative and absolute comparison tolerances are both 10⁻⁶. The three new optima have additional checks at absolute tolerance 10⁻⁷.

The following programs derive lower bounds without calling an optimizer. They deliberately use the fixed input layouts. The production Rust methods infer the structure from coefficients and incidences. No instance labels or stored solutions are provided to them.

* [istanbul.py](istanbul.py) uses integer upper bounds on cumulative probabilities for all input masks. It evaluates the winning point and checks the full matrix with exact fractions of the reader's decimal values.
* [rococo.py](rococo.py) checks signed traffic and capacity identities and feeds [an independent Prim enumeration](check_network.cpp) integer fees and demands. Its check includes all bipartitions and is independent of the production Kruskal bound and bridge checks.
* [products.py](products.py) directly evaluates the eight sign combinations of each product, then builds bit-parallel truth tables and threshold counters for all supports. This check uses no subset transform.
* [challenge.py](challenge.py) generates eight small circuits with fixed seeds and enumerates their budgets and outputs in rational arithmetic.

## Fresh measurements

Use a scratch checkout to avoid replacing the tracked evidence. Build `e97333d` separately and place its release CLI at `tmp/73/final`. The commands below produce fresh results, including new sparse witness caches. The fixed optima on the three targets and synthetic cases are regression assertions. Wall time and interrupted incumbents can change with machine load.

```sh
set -e
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/circuits74
mkdir -p tmp/74 tmp/audit67
cargo build --release --locked
cp target/release/edgesolver tmp/74/final
for s in base highs scip
do
  "$py" "$d/trials.py" "$s" tmp/73/final >"$d/$s.csv"
done
"$py" "$d/challenge.py" tmp/74/final >"$d/new.csv"
"$py" "$d/budgets.py" tmp/74/final >"$d/limits.csv"
for s in edge shuffle
do
  "$py" "$d/trials.py" "$s" tmp/74/final >"$d/$s.csv"
done
"$py" "$d/recheck74.py" tmp/73/final tmp/74/final >"$d/alternating.csv"
"$py" "$d/verify74.py" --pack
"$py" "$d/verify74.py"
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --release --no-fail-fast
```
