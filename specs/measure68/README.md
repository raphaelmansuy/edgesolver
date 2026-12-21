# Reproducing the measured plan

[Research plan and results](../68-measured-plan.md) · [Original audit](../67-edgesolver-assessment.md)

Use the [audit environment and source MPS files](../audit67/README.md). The tested system is an M4 Max with macOS arm64 and Rust 1.95.0. Use assertions with Python 3.12. Run from the repository root. Read saved results without rerunning the optimization.

```sh
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
python3 specs/measure68/hardware.py
python3 specs/measure68/proof.py
"$py" specs/measure68/replay.py
"$py" specs/measure68/replay.py --intermediate
```

The proof reads the hashed original using exact decimal fractions. The campaign checks named matrix equivalence for permutations, then scores vectors against the original HiGHS matrix and NumPy. Replay uses a separate SCIP read and checks the archived sparse points with omitted entries set to zero. The schedule gets additional rational checks under both interpretations. The comparison format prints wins / ties / losses / EdgeSolver only / comparator only / neither. Earlier scripts in audit67 default to the same binary as before. The optional binary argument allows paired runs.

## Release experiments

Save the release CLI from 8b68a0f as tmp/68/base before rebuilding. The baseline SHA-256 was 6fc9a43edb4bca14e21250e95debf7f6ec873559a28188cf2e8496b4830d5ae2. The intermediate campaign used 054bddcc96019ea5b66a79e4380e048b33de9bd706869ed39946c4acada41db2 before the routing and Metal work. The final CLI was 01c760e58ddb30d6fc73c31adaff8a188dff98247e9c8f40705444c9fba7f14c. Rebuilds may differ. No reference point or objective target goes to the MILP solvers. All campaign runs had a two-second limit, seed zero, rotating solver order and three concurrent processes. Use the same caveats on CLI versus solve-call timing as in audit67. Some runs overlapped local tests. These measurements compare endpoints on development inputs. They are unsuitable for a definitive speed ranking.

```sh
mkdir -p tmp/68
cargo build --release --locked
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked -- --test-threads=1
cargo test --release --locked -- --ignored --test-threads=1
"$py" specs/audit67/probes.py >tmp/68/probes.csv
python3 specs/measure68/exact.py >tmp/68/exact.csv
"$py" specs/measure68/campaign.py >tmp/68/results.csv
```

For fresh point archives, copy the measure68 folder under specs, replace results.csv in the copy with the new output and run the copied replay.py with --pack. Do this before running another campaign. Temporary vectors share filenames. The original recorded archives need no regeneration.

[Exact cases](exact.csv) compare both binaries to enumeration over all variable domains. The first 120 allow cancellation in the second signed pair. Another 120 make that pair binary with an at-most-one constraint. All are generated from the seed in [exact.py](exact.py). The [probe cases](probes.csv) have analytical objectives, including the bound-set ambiguity where two independent solvers previously agreed on an incorrect answer.

## Hardware

Build the [in-process example](../../accelerators/metal/examples/lp_crossover.rs) and run on a Metal-capable Mac.

```sh
CARGO_TARGET_DIR=target cargo build --locked --release --manifest-path accelerators/metal/Cargo.toml --example lp_crossover --bin edgesolver-metal
target/release/examples/lp_crossover >tmp/68/crossover.csv 2>tmp/68/init.csv
```

[Initial behavior](before.csv), [300-step refinement](polish300.csv) and [final behavior](crossover.csv) use the same benchmark. GPU pipeline initialization is separate. Times include per-solve scaling, device work, synchronization and CPU refinement. Each group has one warm-up and five measured solves with rotating order. Accuracy counts include all six. The [additional CLI run](gpu.csv) uses the previous roadmap's [gpu.py](../roadmap/gpu.py) before the new handoff. Its labels refer to that script's historical Metal binary and the initial current build. It is separate from the in-process comparison.

## Routing

```sh
rustc --edition 2024 -O specs/assessment/pricing.rs -L dependency=target/release/deps --extern edgesolver=target/release/libedgesolver.rlib -o tmp/68/pricing
tmp/68/pricing
```

Use the two Set X files in tmp/market-data as in [the earlier audit](../assessment/README.md). [Routing records](routing.csv) preserve the variants tested. Baseline uses the pre-routing library. Root increases the initial allocation on large pricing tables. Center also tries the geometric dual center alone on the first root iteration. Seed adds shared routes instead. Shared replaces repeated membership scans with a visited array. Scoped limits the intervention to large dense bidirectional pricing. The center run included diagnostic logging. Historical variants are development measurements, with only the scoped policy retained in source. Each upper bound is supplied by the driver. The checks against a known feasible value can detect contradictions but do not certify the pricing tree.
