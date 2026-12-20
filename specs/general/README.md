# Reproduce the general MILP experiments

[Read the analysis](../56-general-milp.md) or run `python3 specs/general/summary.py` from the repository root. The summary uses the standard library and requires assertions enabled. It checks model counts, objectives against available bounds, reported replay errors, the small-model oracle and the numerical kernel results. Replaying a full assignment requires rerunning the solver. The CSVs retain hashes and residuals, omitting the full vectors.

## Paired tests

Use the [assessment MPS caches and environment](../assessment/README.md#data-and-environment) and [roadmap peer packages](../roadmap/README.md#inputs-and-binaries). This study used macOS arm64 on an Apple M4 Max, Rust 1.95.0, Python 3.12, highspy 1.16.1 and PySCIPOpt 6.3.0 with SCIP 10.0.2. No licensed commercial solvers were measured. Build the baseline at `f8220de` in a separate checkout with `cargo build --release --locked`. Save its CLI as `tmp/general/base` in this checkout. Then run the following commands in this checkout with the peer environment active.

```sh
mkdir -p tmp/general
cargo build --release --locked
cp target/release/edgesolver tmp/general/dense
export PYTHONPATH=tmp/roadmap/peer
for seed in 0 1
do
  python3 specs/general/run.py base dense --jobs 3 --seconds 2 --seed "$seed" > "tmp/general/full$seed.csv"
done
python3 specs/general/oracle.py base dense > tmp/general/check.csv
python3 specs/assessment/check_proof.py tmp/viprchk
cargo test --release --locked
cargo test --release --locked -- --ignored
cargo clippy --all-targets --locked -- -D warnings
python3 scripts/vendor.py --check-quality
```

The benchmark reuses [the peer runner](../roadmap/campaign.py) and [the independent NumPy checker](../assessment/compare.py). For each instance it rotates the CLI builds and HiGHS, inserting SCIP second. Three independent instance jobs share the machine. Threads are capped at four for HiGHS and SCIP. EdgeSolver uses its default CLI settings. These are wall-clock budgets with process startup and output included in CLI elapsed time. Peer times cover the in-process solve call. Time limits, scheduling and different solver seed semantics limit repeatability.

## Artifact key

| Files | Builds and purpose |
|---|---|
| full0, full1 | Primary two-second runs. `base` is the merge and `dense` is the delivered policy for cheap dense versus expensive sparse children. |
| screen | One second, seed 0. `checked` includes certificate and frontier fixes. `probe` adds shared pseudocosts and unrestricted probe inheritance. |
| repair | One second, seed 1. `exchange` adds short repair chains to `probe`. |
| paired0, paired1 | Two seconds. Historical label `final` includes coordinate sweep and arithmetic tightening with unrestricted inheritance. |
| run0, run1 | Two seconds. `candidate` adds single-variable recourse, reporting changes and inheritance only before an incumbent. |
| oracle, verified-oracle, dense-oracle | The same 120 independent optima for the early candidate, its helper refactor, and delivered build. `sweep` predates objective lattice rounding. Drop this optional build from replay commands when unavailable. |
| proof.json | Original-model comparison plus external VIPR verification on flugpl. |
| sparse | Six alternating batches per build of direct sparse IPM calls. Here `base` is the pre-guard library and `final` includes the pivot guard. |
| metal0 through metal2 | Three alternating trials of the pre-batching Metal executable against the merged batched version. |
| metal-verified | GPU replay after restoring the earlier dispatch policy. |

Historical development executables are identified by [local hashes](binaries.sha256). Intermediate variants were built in the working tree and require preserved binaries for exact comparisons. Use the two revision builds above for the main study. The same driver accepts arbitrary labels in `tmp/general` and a subset via `--only mas74 mas76`. The archived oracle additionally used `python3 specs/general/oracle.py base sweep dense`.

## Kernel replay

Save the pre-guard library as `tmp/general/libpre.rlib` and retain its matching Rust dependency artifacts. Run `sh specs/general/numeric.sh` after the release build. For the GPU, use the [Metal prerequisites](../roadmap/README.md), build with `CARGO_TARGET_DIR=target cargo build --locked --release --manifest-path accelerators/metal/Cargo.toml` and run `python3 specs/roadmap/gpu.py` on a Metal-capable Mac. These runs cover a sparse cyclic family with a known optimum. Each variable appears with total coefficient four. Summing all upper bounds gives a lower objective bound of −n, attained at the all-ones vector. The scripts independently evaluate residuals and dual objectives. Discard the first observation of each batch for timing only.

## Regression reruns

`recheck.csv` reverses the two EdgeSolver labels and runs one instance job at a time on every seed-1 loss. The two `isolate` files include the intermediate binaries for the two losses that persisted. Other tests ran on the same host during these diagnostics. Treat them as sensitivity checks and keep the original paired scores.

```sh
python3 specs/general/run.py dense base --jobs 1 --seconds 2 --seed 1 --only eil33-2 gen-ip054 gmu-35-40 gen-ip002 mik-250-20-75-4 qap10
for seed in 0 1
do
  python3 specs/general/run.py base checked probe exchange dense --jobs 2 --seconds 2 --seed "$seed" --only gen-ip054 gen-ip002
done
```

The rejected `certificate` variant kept the scale associated with each fallback dual bound. The diagnostic used `python3 specs/general/run.py base dense certificate --jobs 2 --seconds 2 --seed 1 --only gen-ip054 gen-ip002`.
