# Replaying the December 20 experiments

[Findings and limitations](../55-measured-roadmap.md) · [Benchmark data sources](../assessment/README.md#data-and-environment)

From the repository root, run `python3 specs/roadmap/summary.py` for paired statistics using only the CSVs and the standard library. Keep assertions enabled. These measurements are development comparisons on an Apple M4 Max with macOS arm64, Rust 1.95 and Python 3.12. The runs share a machine with other processes. The two nominal seconds for linear optimization and one second elsewhere apply to the solver, with startup and model handling extra. The Rust CLI clock includes launch and serialization. In-process peers time the solve call. None of the runs pins cores or measures energy.

## Inputs and binaries

The 31 MPS files, vendor HXM models and JSPLIB caches use the [assessment paths](../assessment/README.md). Put the [pinned PyVRP Instances zip](https://codeload.github.com/PyVRP/Instances/zip/7474b068a8effa7f39448b241314b615c9271525) at `tmp/roadmap/instances.zip`. Its SHA-256 is `b1b20609627778ad0f8bad20e9eeeaf342c46d79e58a68d32189a354388b5d66`. Use the [market requirements](../../scripts/market-requirements.txt) with PySCIPOpt 6.3.0 and SciPy 1.18.1. Local tests used SCIP 10.0.2, HiGHS 1.16.1, CP-SAT 9.15 and PyVRP 0.14.1.

The baseline is the working tree after the [integrity fixes](../54-result-integrity-and-frontier.md), prior to this roadmap. It was uncommitted. The original artifacts survive in the ignored local directory `tmp/roadmap`. A clean checkout can recompute the summaries but needs separately preserved binaries for exact paired reruns. To compare future revisions, save the starting release executable, matching Rust library and Metal executable under the same names before rebuilding. Rust adapters also need matching dependency artifacts in `target/release/deps`.

| Baseline artifact | SHA-256 |
|---|---|
| before | f15af113124bdd5471990dac578f8bcee544812f24dbcf9b813551414d94e338 |
| libbefore.rlib | 9f8c88c4e3620867f972623e15a3db34018ec5cd5ed885fec0c6b07d333bd79d |
| metal-before | 768276a8c17ced1903591a1f51d74192045a5897bfe6b1ed88a24fc66656851a |

## Running the experiments

The following writes fresh data to tmp. The peer directory in PYTHONPATH is only needed when using the local separate SciPy and SCIP install.

```sh
cargo build --release --locked
cargo test --release --locked
cargo test --release --locked -- --ignored --nocapture
python3 scripts/vendor.py --check-quality
CARGO_TARGET_DIR=target cargo build --release --locked --manifest-path accelerators/metal/Cargo.toml
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
bench=specs/roadmap
"$py" "$bench/campaign.py" mip --seconds 2 --jobs 2 > tmp/integrated.csv
"$py" "$bench/campaign.py" mip --seconds 2 --seed 1 > tmp/replicate.csv
"$py" "$bench/campaign.py" lp --seconds 2 > tmp/lp.csv
EDGESOLVER_CRITICAL_PATHS=1 "$py" "$bench/campaign.py" shop --jobs 4 > tmp/shop.csv
"$py" "$bench/campaign.py" route --jobs 3 > tmp/route.csv
"$py" "$bench/campaign.py" route --jobs 3 --fleet > tmp/fleet.csv
"$py" "$bench/domains.py" > tmp/domains.csv
sh "$bench/native.sh"
"$py" "$bench/gpu.py" > tmp/gpu.csv
"$py" specs/assessment/check_proof.py tmp/viprchk > tmp/proof.json
EDGESOLVER_TRACE_MIP=1 target/release/edgesolver tmp/miplib2017/50v-10.mps hxTimeLimit=1 > tmp/solution.json 2> tmp/trace.log
```

The original `mip.csv` was an intermediate seed-zero run before production repair, with one job. The `integrated.csv` run includes repair and used two concurrent jobs. The seed-one `replicate.csv` used one job. The benchmark launches each job's solvers sequentially, reversing the original three-way order on alternate cases. SCIP enters in second position. HiGHS uses four threads and SCIP uses ordinary optimization with a maximum parallel thread setting of four. The Rust search chooses workers internally. Jobs and routes request one worker each. The calls are paired by input, without isolation or a common work counter. Rebuilding after a subsystem run can change wall-time search paths.

## What was checked

* [campaign.py](campaign.py) reads original MPS through HiGHS, maps primal values by column name and invokes the [independent NumPy replay](../assessment/compare.py). It checks finite values, integer distance and each row and column to absolute tolerance 10⁻⁶. Objective replay uses relative 10⁻⁸ or absolute 10⁻⁶. A rejected incumbent loses its score. Reported lower bounds must be compatible with accepted incumbents and available [reference values](../assessment/reference.csv). Compatibility alone cannot certify a bound.
* The shop checker rebuilds schedules from machine orders. The route checker recomputes coverage, capacity and rounded Euclidean distance. Fleet-first compares (vehicles, distance) lexicographically. The PyVRP model gives each vehicle a fixed cost larger than any possible total distance. PyVRP warned about its penalty ceiling and returned 16 infeasible outcomes, recorded as empty scores. This encoding affects how its heuristic searches.
* [domains.py](domains.py) enumerates difference models, checks projected gradients for paired linear equalities and enumerates every integer choice for a bilinear product with one continuous factor. [native.sh](native.sh) links the same adapters to each library. [exact.py](exact.py) enumerates permutations and depot breaks independently of Rust and compares CP-SAT. [differences.rs](differences.rs) checks the unique optimal chain assignment. Each timing sample averages 20 solves.
* [sparse.rs](sparse.rs) and [gpu.py](gpu.py) use a cyclic sparse matrix with every row and column sum equal to four. Summing the row upper bounds proves the maximum sum of variables is at most n. All ones attain it. Both check the original box, row violations, objective and dual support function. The first repetition is excluded from timing medians. Each Metal call launches a fresh process. The HiGHS control has one sample per size. Metal requires access to an actual GPU.
* [proof.json](proof.json) records the independent original-model comparison and upstream VIPR check. [Setup instructions](../assessment/README.md#follow-up-measurements) give the checker source. Machine-readable records carry hashes and metrics. Full witness files are checked during execution and discarded. Replaying a time-limited search may produce a different witness.
