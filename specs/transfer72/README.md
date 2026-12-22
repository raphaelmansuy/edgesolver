# Reproduce the transfer and penalty tests

[Engineering report](../72-structure-and-penalties.md) · [Prior assessment](../71-independent-assessment.md) · [CLI hashes](binaries.txt) · [Witnesses](points.json)

Use the [assessment environment and original MPS downloads](../assessment71/README.md) for both panels. This campaign used the same M4 Max, seed zero, Python 3.12, NumPy 2.5.5, HiGHS 1.16.1 and SCIP 10.0.2 via PySCIPOpt 6.3.0. All commands run from the repository root with assertions enabled.

## Check recorded results

```sh
set -e
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/transfer72
"$py" "$d/trial.py" prepare
"$py" "$d/verify.py"
"$py" "$d/repeat.py"
"$py" "$d/control.py"
"$py" specs/milp70/bounds.py
"$py" specs/assessment71/box.py
```

[trial.py](trial.py) regenerates two single-axis permutations and 20 joint permutations per model. The latter use layout names joint72-0 through joint72-19 as deterministic salts. The [shared generator](../assessment71/order.py) shuffles constraint declarations and intact column blocks within marker runs. The [replay](verify.py) verifies the file hashes and mathematically identical named matrices, senses, offsets, domains, costs and sides. Each layout has one call per solver. The verifier checks the sparse assignments on the original files with SCIP and separate NumPy arithmetic on the HiGHS matrix. It checks all reported finite bounds against the best available witness and reference. This is a contradiction screen. The final two commands independently establish lower bounds for the two structured instances and five other models, including trento1.

The four complete solver labels are base (v17), edge (candidate), highs and scip. Pair scores mean candidate wins / ties / losses / candidate only / peer only / neither. [Full scoring definitions](../assessment71/README.md) include tolerances and treatment of missing results. A cutoff or other peer solution is never sent to a solver. The timing budget covers the EdgeSolver CLI and each peer's optimization call after reading. Two processes run at a time, with solver groups in separate batches. Thread use, startup and background load are unmatched. Some development runs overlapped builds and tests. Each number is a single observation.

## Repeat the solves

Use a separate checkout and working cache to preserve these results. Compile the frozen revision 9d7cace separately and place its CLI at tmp/70/v17. Build the current release with the commands below. Rebuilds can differ in hash. Use the environment above and prepare the model files before running.

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --release
cargo build --locked --release
mkdir -p tmp/72 tmp/audit67
for solver in base highs scip edge
do
  binary=target/release/edgesolver
  if [ "$solver" = base ]; then binary=tmp/70/v17; fi
  "$py" "$d/trial.py" "$solver" > "tmp/72/$solver.csv"
  "$py" "$d/panel.py" "$solver" "$binary" 2,10 > "tmp/72/panel-$solver.csv"
done
"$py" "$d/repeat.py" --run > tmp/72/repeat.csv
for solver in edge base highs scip
do
  "$py" "$d/control.py" --run "$solver" > "tmp/72/control-$solver.csv"
done
```

The development snapshots deadline and p1 through p5 were sequential experiments on trento1. The full campaign uses p5. Only the final source is maintained. Intermediate CSVs and checked assignments are retained for audit. If the intermediate binaries are available, run `"$py" "$d/panel.py" p1 tmp/72/p1 2,10 trento1` and likewise for the other labels. The maintainer option `verify.py --pack` replaces points.json and expects all original CSVs and matching temporary caches, including the development runs.

## Additional controls

[repeat.py](repeat.py) runs both builds concurrently and switches launch order on the second pass. [repeat.csv](repeat.csv) and [repeated.json](repeated.json) contain the results. [control.py](control.py) regenerates a copy of trento1 with one implied row removed, compares the expected and actual matrices and checks the saved [control assignments](control.json). The candidate results are in [control.csv](control.csv), with separate [baseline](control-base.csv), [HiGHS](control-highs.csv) and [SCIP](control-scip.csv) files. The control runs used one solver at a time. Other benchmark processes overlapped. The replay commands use the archived files under specs, while the new measurement commands write to tmp. Run in a separate checkout to preserve the per-run vector caches.

## Development checks

The full release rerun used `cargo test --locked --release --no-fail-fast` and passed 325 tests with three ignored. The first release run during benchmarking missed the two-second routing bound threshold on X-n106-k14 with 22,812 versus the required 90% of 26,362. The rerun passed. The debug test `cargo test --locked --test phase16_beyond_sota_q1 q1_bidirectional_ng_route_bpc_proves_real_cvrplib_optimal` requires the optional tmp/vendor/A-n32-k5.vrp. It returned a lower bound of 769 on the candidate and 767 in an isolated checkout of 9d7cace, both below 784 in the three-second budget. The release version passed. No fixture, timeout or assertion was changed.
