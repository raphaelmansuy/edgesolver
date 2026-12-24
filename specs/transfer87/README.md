# Reproduce experiment 87

Run from the repository root with assertions enabled. The environment and development files follow [experiment 86](../assessment86/README.md). Retain its eight supported inputs under `tmp/86`. The selection script also uses the pinned collection and benchmark HTML snapshots from that experiment. The frozen [panel](panel.csv) suffices for replay when the live catalog changes.

The test used macOS arm64 on an Apple M4 Max, Python 3.12, NumPy 2.5.5, highspy 1.16.1 and PySCIPOpt 6.3.0 with SCIP 10.0.2. The parent is b3df7de. The two executables are identified in [binaries.txt](binaries.txt). The candidate sources and pre-run list are in [lock.txt](lock.txt). The list was drawn before any solver measurements on it. Filtered names, size bands and family proxies follow experiment 86 with a different hash salt, excluding the 86 panel and names ending in i to reduce indicator imports. This cannot exclude all related mathematical structures.

## Replay without repeating timed runs

```sh
set -eo pipefail
d=specs/transfer87
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
shasum -a 256 -c "$d/lock.txt"
bash "$d/fetch.sh"
"$py" "$d/bench87.py" | diff -u "$d/results.txt" -
"$py" "$d/proof.py" | diff -u "$d/proof.txt" -
"$py" "$d/effects.py" | diff -u "$d/effects.txt" -
cargo build --release --locked
bash "$d/kernel.sh"
"$py" "$d/kernel.py" | diff -u "$d/kernel.txt" -
```

The witness archive holds sparse vectors in original MPS variable names. The replay checks file hashes, call coverage, missing values, primal feasibility, objectives and consistency of finite bounds with reference and observed incumbents. It uses SCIP original constraints and a separate NumPy calculation on the HiGHS matrix. The rational certificate uses integer matrix data and compares against both binary64 and decimal-rendered costs on the HiGHS import. It certifies one model. To rebuild the certificate, run proof.py with `--build`.

The kernel adapter compiles the parent and candidate exchange modules against the same public LP representation and evaluator. It gives each routine the same archived starting point, default move budget and no time cutoff, then independently checks both outputs. Repeated identical points count repeatedly. This isolates local search behavior, including no-ops on ineligible models. It cannot reproduce intermediate tree states.

## Repeat timed runs in a scratch checkout

Build the parent separately with `cargo build --release --locked` and copy its executable to `tmp/87/base`. Build the candidate from the locked sources. The next commands overwrite experiment CSVs and the archive.

```sh
bash "$d/freeze.sh" | diff -u "$d/panel.csv" -
cp target/release/kortral tmp/87/edge
"$py" "$d/bench87.py" --run > "$d/runs.csv"
"$py" "$d/bench87.py" --run --repeat > "$d/repeat.csv"
"$py" "$d/bench87.py" --pack
```

Runs are serial with rotated order, two nominal seconds, Kortral defaults and four-thread caps for peers. Seed zero covers all four solvers. Two additional paired seeds cover the entire new panel and two development checks. Repeats were added after seeing initial outcomes. Solver times and driver wall times differ. The latter include model reading and witness handling. Clocks and parallel search can change results. The six paired counts in results.txt give wins, ties, losses, Kortral only, comparator only and neither.

For the historical control, materialize the prior 87-model cache as in [experiment 85](../transfer85/README.md), then run `"$py" "$d/kernel.py" --history | diff -u "$d/history.txt" -`. This uses each of the 63 available provededge starts once. For source validation run `cargo fmt --check`, `cargo clippy --locked --release --all-targets -- -D warnings` and `cargo test --release --locked --no-fail-fast -- --test-threads=1`.
