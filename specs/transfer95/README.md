# Experiment 95 replay

Run from the repository root with Python assertions enabled. [Experiment 94](../assessment94/README.md) describes the local environment, pinned catalogs and [loaded Rust adapter](../assessment94/loaded.rs). The historical parent is the experiment 93 working tree, including changes after b3df7de. The adapter hash matches the one used in assessment 94. The benchmark used Apple M4 Max, highspy 1.16.1, PySCIPOpt 6.3.0 with SCIP 10.0.2, and NumPy 2.5.5. Execution was serial. Both peers have four-thread settings, with ordinary SCIP optimize. Edge retains its native worker policy. Timers exclude reading and formatting. CPU and memory use were not constrained to be equal.

## Check recorded results

Use a local Python with the packages above. Override PYTHON and PEER_PATH if needed. The first three commands below obtain missing input files from [MIPLIB](https://miplib.zib.de/). Once cached, replay requires no network or benchmark binaries.

```sh
set -eo pipefail
mkdir -p tmp/94 tmp/95 tmp/71 tmp/audit67
curl -fsSL https://miplib.zib.de/WebData/instances/opt1217.mps.gz | gzip -dc >tmp/94/opt1217.mps
bash specs/transfer95/fetch.sh
bash specs/transfer95/verify.sh
```

* [Selection](freeze.py) reuses the historical name and family screen with two instances per size band. Recreating the draw requires both historical HTML snapshots and the pinned Git revision. The supplied panel is sufficient for replay.
* [Main replay](bench95.py) checks the specified order, model hashes and saved points. It uses original-space SCIP checks and numerical recomputation on the HiGHS import, with row, bound and integrality error at most 10⁻⁶. Objective checks use absolute 10⁻⁶ or relative 10⁻⁸ tolerance. Pair counts give wins, ties and losses among comparable outputs, then Edge alone, other alone and neither. Distances use the absolute difference divided by max(1, absolute reference). Missing outputs receive unit clipped error.
* [Independent proof](proof.py) checks integral rows and integer assignments for opt1217. [Transfer](transfer.py) generates three fair allocations with two encodings each. [Repeat](repeat.py) rechecks the target and the single cost loss. [Raw](raw.py) retains the prior false infeasibility statuses. [Large-coefficient checks](large.py) verify the common reformulation and original matrix, including exact integer row replay after rounding. Only the raw HiGHS checker raises the matrix coefficient limit. SCIP checks the stricter bounded formulation. The initial two-second experiment was aborted during peer import and replaced with a complete measurement after diagnosis.
* [Witness](witness.py) uses the [experiment 88 rational evaluator](../transfer88/prove.py) to verify saved prices against the binary64 import. False means this independent witness was insufficient. Generating prices used a separate nominal five-second LP budget with one HiGHS thread. Solver inputs never include the references, stored plans or offline prices.

## New timing runs

Use a separate scratch checkout because these commands overwrite recorded measurements. The input files and directories above are required. The [original fingerprints](freeze.txt) identify historical builds. The label parent is the unchanged assessment 94 adapter. The label separate adds the cardinality bound alone. The label gates adds presolve. The first prototype is excluded from the comparisons. It tightened the actual LP box during development. The [final fingerprints](final.txt) correspond to the repeat after making rejection of nonfinite costs explicit during lint cleanup.

```sh
d=specs/transfer95
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
cargo build --release --lib --bin edgesolver
rustc --edition 2024 -O specs/assessment94/loaded.rs --extern edgesolver=target/release/libedgesolver.rlib -L dependency=target/release/deps -o tmp/95/final
```

To run the comparison from source, compile the same adapter for the parent into tmp/95/parent and for the cardinality-only version into tmp/95/separate. The local binaries from the original measurements are already in tmp/95. Use the current release for gates when making a new comparison. Rebuilding historical snapshots from the base Git revision alone will omit intervening working-tree changes.

```sh
cp tmp/95/final tmp/95/gates
"$py" "$d/bench95.py" --run >"$d/runs.csv"
"$py" "$d/bench95.py" --pack >"$d/results.txt"
"$py" "$d/proof.py" >"$d/proof.txt"
"$py" "$d/raw.py" --run >"$d/raw.txt"
"$py" "$d/transfer.py" --run --pack >"$d/transfer.txt"
"$py" "$d/repeat.py" --run --pack >"$d/repeat.txt"
"$py" "$d/witness.py" --build >"$d/bounds.csv"
bash "$d/verify.sh"
```
