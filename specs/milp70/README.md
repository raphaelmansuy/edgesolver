# Reproducing the LP and MILP checks

[Findings](../70-integrity-and-bounds.md) · [Frozen panel](../review69/panel.csv) · [Final runs](final.csv) · [Targeted runs](steps.csv) · [Measured CLI hashes](binaries.txt)

Run from the repository root. Follow the [model download instructions](../review69/README.md) to populate tmp/review69 with the 12 original MPS files. The Python setup is in [audit 67](../audit67/README.md). Also install OR-Tools 9.15.6755 and build [VIPR](https://github.com/scipopt/vipr) with its checker at tmp/viprchk. Python assertions are required.

```sh
cargo build --release --locked
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
"$py" specs/review69/probes.py | diff -u specs/check70/probes.csv -
"$py" specs/check70/verify.py
"$py" specs/check70/enumerate_lp.py
"$py" scripts/check_vipr.py specs/review69/probes/integer.lp specs/check70/integer.json specs/check70/integer.vipr.txt --checker tmp/viprchk
"$py" specs/milp70/replay.py
"$py" specs/milp70/bounds.py
"$py" specs/milp70/pipe.py
```

The [replay](replay.py) checks the [archived sparse assignments](points.json) against both independent readers. The [first two lower bounds](bounds.py) use hash-pinned MPS data and independent combinatorial arguments. The [other two lower bounds](pipe.py) use separate optimizer runs with a strictly cheaper cutoff. Timeouts on these checks are inconclusive. The hashes, statuses, objective values, bounds, elapsed times, node counts and solver details are in the CSVs. The archive labels `run`, `final`, `campaign` and `release` map respectively to [v6](results.csv), [v10](v10.csv), [v13](v13.csv) and [v15](final.csv). Intermediate binaries were development snapshots. Only the final implementation is retained in the source tree. Use the Python replay without options to verify the archived runs. The maintainer's `--pack` option rebuilds the archive from all original working caches and overwrites points.json.

## Repeat the comparison

The baseline is the pre-LP-fix iteration 68 build recorded at 1ef3e3e. Build it separately. A different toolchain or path can change binary hashes. To avoid overwriting benchmark caches, use a fresh run label. A single solver name, a single budget or a space-separated list of instance names after the worker count selects a subset.

```sh
mkdir -p tmp/70/baseline-src tmp/audit67
git archive 1ef3e3e | tar -x -C tmp/70/baseline-src
cargo build --locked --release --manifest-path tmp/70/baseline-src/Cargo.toml --target-dir tmp/70/base-target
cp tmp/70/base-target/release/edgesolver tmp/70/base
"$py" specs/milp70/run_panel.py repeat base,edge,highs,scip 2,10 3 > tmp/70/repeat.csv
```

The [runner](run_panel.py) uses the existing [original-model checker and solver adapters](../audit67/run.py). Compare quality at nominal time budgets. The EdgeSolver wall clock includes process startup, parsing and JSON output. The peers are timed inside Python after model import. The instance order rotates across three processes. Single-seed results are sensitive to load, timeouts and solver heuristics. The measurements do not establish a speed ranking.
