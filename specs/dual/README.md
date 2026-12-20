# Reproduce the dual-bound experiments

[Findings](../58-milp-dual-progress.md) · [Baseline study](../56-general-milp.md) · [Input locations](../assessment/README.md#data-and-environment)

Run from the repository root with assertions enabled. `python3 specs/dual/results.py` uses the standard library to recompute coverage, scores, gaps and reference distances from the tracked files. It checks hashes, residuals, assigned objectives and bound contradictions. The original MPS files and Python packages are needed for assignment replay or new solves.

## Rebuild and compare

The baseline label `dense` means the released code at `adfe038`. Its merge `0f8cffd` has the same tree. Build either revision in a separate checkout with `cargo build --release --locked` and copy its CLI to `tmp/general/dense` in the current checkout. The delivered label is `portfolio`. The [binary hashes](binaries.sha256) identify the actual macOS builds. Rust 1.95.0 and Python 3.12 ran on an Apple M4 Max.

Use the [pinned packages](../../scripts/market-requirements.txt) plus PySCIPOpt 6.3.0, as in the [baseline instructions](../general/README.md). The benchmark environment had highspy 1.16.1, SCIP 10.0.2 and OR-Tools 9.15.6755. The optional local peer directory in the commands below contained PySCIPOpt and SciPy. HiGHS and SCIP were configured with a four-thread ceiling. The native executable used its default settings.

```sh
mkdir -p tmp/general tmp/dual
cargo build --release --locked
cp target/release/edgesolver tmp/general/portfolio
export PYTHONPATH=tmp/roadmap/peer
for seed in 0 1
do
  python3 specs/general/run.py dense portfolio --jobs 3 --seconds 2 --seed "$seed" > "tmp/dual/report$seed.csv"
done
python3 specs/general/oracle.py dense portfolio > tmp/dual/exact.csv
python3 specs/dual/check.py > tmp/dual/extended.json
python3 specs/dual/witness.py > tmp/dual/portfolio.json
python3 specs/dual/witness.py --replay
python3 specs/assessment/check_proof.py tmp/viprchk
```

The [paired driver](../general/run.py) rotates build order by instance and seed. It calls the shared [peer runner](../roadmap/campaign.py) and [original-model checker](../assessment/compare.py). Three instance jobs share a host. The optimization budget covers two seconds per solver. The command-line measurements additionally include startup, parsing and serialization. Peer times cover in-process optimization. The development panel informed algorithm choices. Times and threshold-sensitive scores will vary between runs.

## Independent verification

- `witness.py` reads the restricted MPS subset used by the two regression instances and the parity case directly from text. It verifies every integer, bound, row and objective using exact rational arithmetic. The two JSON archives include complete assignments. Replay verifies those assignments without executing EdgeSolver. CP-SAT separately solves the parity model with upper bounds derived from its equalities.
- `check.py` builds expanded LPs in HiGHS. It creates all 2,500 implied links on the activation instance. It represents the concave piecewise linear cut expressions on every one- and two-node shore by auxiliary variables on the network instance. These independent formulations make no use of EdgeSolver prices or selected cuts. The script recomputes feasibility and cost from the resulting vectors.
- `exact.csv` compares both builds and the peers to 120 optima from [integer enumeration with rational interval optimization](../general/oracle.py). The [external proof check](proof.json) covers one model, flugpl. Agreement with an available feasible objective alone cannot certify a lower bound.
- Use `cargo test --release --locked`, then `cargo test --release --locked -- --ignored`, `cargo clippy --locked --all-targets -- -D warnings` and `python3 scripts/vendor.py --check-quality`. Run time-limited campaigns separately from the timed benchmark. Keep independent Cargo builds out of the same target directory during doctests.

## Build labels and files

The suffix 0 or 1 denotes the seed. Focused screens used two concurrent jobs. Their time budgets and peer settings match the full study. Intermediate labels identify working-tree builds, which require the preserved executables for an exact replay. All reported outcomes are retained, including rejected experiments. Use `--only` on the paired driver to select the instances in each CSV.

| Files | What changed |
|---|---|
| cuts | Lower cut acceptance threshold on small integer problems. Rejected. |
| oneside | One-sided dense simplex with extra endpoint checks. Rejected. |
| flow | Flow cuts inside the main root loop. Rejected due to interference with existing cuts. |
| local | Relaxation-centered integer search with padding. Flow separation deferred until after the first cut round. |
| pool | Unpadded integer search and an independent sparse network relaxation. |
| price | Added gate pricing, initially restricted to all-binary models, and incoming capacity cuts. The pricing detector missed continuous items. |
| dual | Allowed continuous items, switched the network relaxation to dense reoptimization and added parity elimination. |
| final, oracle, reviseddual | First integrated attempt using the discarded cut bound to guide the queue. The historical file name `final` is an intermediate result. |
| paired, verified, witness | Second integrated build `bounded` with a separate proof bound and a single branching rule. |
| report, exact, portfolio | Delivered code, including cost-sensitive branching selection and a warm-start shape check. |

Some intermediate screens overlapped other development tests on the same machine. Use the report files for headline comparisons.

The optional command `python3 specs/dual/perturb.py` reproduces [the four cost perturbations](sensitivity.csv) using a fixed random stream, seed 2 for the solvers and two simultaneous jobs. It preserves the two original constraint matrices. This diagnostic overlapped other checks on the machine.

For the single-job repeats, use `python3 specs/general/run.py portfolio dense --jobs 1 --seconds 2 --seed 0 --only neos-2978193-inde qap10` and select all paired losses for the corresponding seed. They are diagnostic repeats. The full panel results remain unchanged.
