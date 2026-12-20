# Reproducing the capacity and routing study

[Findings](../59-milp-capacity-and-routing.md) · [Previous campaign](../58-milp-dual-progress.md) · [Inputs and environment](../assessment/README.md#data-and-environment)

Run commands from the repository root with Python assertions enabled. The machine was an Apple M4 Max running Rust 1.95.0 and Python 3.12 with HiGHS 1.16.1, SCIP 10.0.2 and OR-Tools 9.15.6755. Use the [same environment](../dual/README.md) with SciPy and PySCIPOpt. The [binary hashes](binaries.sha256) identify the actual executables. A new local build can have a different hash.

## Recompute and replay

```sh
python3 specs/capacity/results.py
python3 specs/capacity/check.py
```

The first command uses the standard library to audit the CSV and JSON archives. The second needs the original input files and Python solver packages. It replays stored exact assignments and reconstructs three independent LPs in HiGHS. The network replay treats the returned flows as integers after checking that they are integral. The original continuous flow columns permit such a plan. Compare the output with [expanded.json](expanded.json). The more constrained reference LP can have a higher optimum than a relaxation that drops constraints. These checks do not produce formal optimality proofs for the large models.

## New paired measurements

Build revision `903f6fb` in a separate checkout with `cargo build --release --locked` and copy its CLI to `tmp/general/portfolio`. The merge `74c5a10` has the same solver code. The following commands write new results under `tmp` so the measured archive stays intact.

```sh
mkdir -p tmp/general tmp/bounds
cargo build --release --locked
cp target/release/edgesolver tmp/general/paths
for seed in 0 1
do
  python3 specs/general/run.py portfolio paths --seconds 2 --jobs 3 --seed "$seed" > "tmp/bounds/final$seed.csv"
done
python3 specs/general/oracle.py portfolio paths > tmp/bounds/final-exact.csv
python3 specs/dual/witness.py tmp/general/paths > tmp/bounds/final-witness.json
python3 specs/assessment/check_proof.py tmp/viprchk > tmp/bounds/final-proof.json
```

The [driver](../general/run.py) rotates solve order. The [campaign](../roadmap/campaign.py) uses the native defaults and a four-thread ceiling for each peer. Native elapsed time includes process startup and model input. Solver time limits are nominal. Runs on this shared host overlapped other measurement jobs, including the intermediate one-job repeats and some fixed-node checks. Solver throughput and work completed within two seconds vary. The final single-job repeats ran separately.

## Run labels

The suffix 0 or 1 denotes the seed. Intermediate executables were working-tree builds. Their CSV measurements and binary hashes are preserved. Exact replay of an intermediate executable requires retaining that binary.

| Files | Meaning |
|---|---|
| projected | Multi-commodity projection, rounded cuts, covering prices and routing potentials |
| shared | Added capacity shared across opposing flows |
| early | Moved dense neighborhood search ahead of the main search when enough nodes remain |
| routed | Added connectivity cuts after verifying strict arc ordering |
| initial-panel | Integrated cut pool and dense time recovery before fixing node accounting |
| prelimit | Equal requested work revealed inherited restart overruns in both builds |
| panel | Enforced node limits and corrected lazy-cut exhaustion |
| reverse, forward | One-job repeats for the union of losses in the two intermediate panels |
| final | Delivered binary `paths`, including marginal-cost path construction |
| standalone | One-job comparisons of final losses plus the network reconstruction case |
| matched, final-matched | Comparisons without wall clock termination before and after path construction |

The focused screens used two jobs and the complete panels used three. The label `capacity` in each initial file refers to the binary identified as `initial` in the hash list. The later panel uses `capacity` for the node accounting fix. In the score script, all three integrated native candidates are normalized to the column name `capacity`. The initial, intermediate and final exact archives contain 120 cases per solver. The corresponding witness archives contain both seeds. The proof JSON records the result of an external VIPR check on one instance.

## Compare fixed amounts of work

The diagnostic [Rust example](nodes.rs) invokes the public API with no deadline. Build it from two source trees. Use a fresh scratch directory for each build. Include `src`, `Cargo.toml` and `Cargo.lock` from `903f6fb` in `tmp/bounds/node-portfolio` and the delivered files in `tmp/bounds/node-paths`.

```sh
for label in portfolio paths
do
  dir=tmp/bounds/node-$label
  mkdir -p "$dir/examples"
  cp specs/capacity/nodes.rs "$dir/examples/"
  cargo build --manifest-path "$dir/Cargo.toml" --target-dir "$dir/target" --locked --release --example nodes
done
python3 specs/capacity/matched.py --final > tmp/bounds/final-matched.csv
```

The script selects each losing instance and seed once, using the smaller observed node count of the first applicable panel. It checks that the new solver respects the requested budget. When the baseline exceeds its budget, the script also runs the revised solver at the larger actual count for comparison. The counts, LP iterations and independently recomputed feasibility errors remain in the CSV. A node cap controls tree work. It does not fix the number of LP pivots or the effort of other algorithms.

To repeat a timed comparison, use `python3 specs/general/run.py paths portfolio --jobs 1 --seconds 2 --seed 0 --only` followed by the instance names from the corresponding standalone CSV. Keep the full panel and repeat estimates separate.

## Engineering checks

Run `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --release --locked --no-fail-fast`, `cargo test --release --locked -- --ignored`, the [C ABI and Python smoke check](../../.github/workflows/ci.yml) and `python3 scripts/vendor.py --check-quality`. Use separate target directories for concurrent Cargo builds. Run wall-clock performance tests separately from benchmark jobs.

The cost sensitivity run reuses the [prior perturbation generator](../dual/perturb.py). Build `adfe038` as `tmp/general/dense`, then run `python3 specs/dual/perturb.py dense portfolio paths`. This changes only objective coefficients by up to 1% or 5%, leaves constraints and integrality intact and uses seed 2. Running the generator with no labels retains the earlier study's defaults.
