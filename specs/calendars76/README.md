# Replaying the calendar experiments

[Report](../76-calendar-reductions.md) · [Panel](../assessment71/panel.csv) · [Hashes](binaries.txt) · [Assignments](points.json) · [Independent counting proof](counts.py)

Use the [assessment 71 inputs](../assessment71/README.md) in `tmp/71` and its Python environment. Run from the repo root. The original machine used an Apple M4 Max, macOS arm64, Rust 1.95, Python 3.12, NumPy 2.5.5, highspy 1.16.1, PySCIPOpt 6.3.0 and SCIP 10.0.2.

## Check the archived results

```sh
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/calendars76
"$py" "$d/verify76.py"
```

[verify76.py](verify76.py) rebuilds the twenty shuffled models, checks input hashes, verifies equality of the named matrices and replays each saved sparse vector on the original file. It uses [two existing feasibility checks](../assessment71/replay.py), [three earlier optimality proofs](../circuits74/README.md), the [lecture certificate](../projection75/lecture.py) and the [rational trento1 prices](../assessment71/box.py). Peer bounds and other time-limited duals get consistency checks only. Run `counts.py` alone for the new lower bounds. It uses HiGHS only to read the original data. Named constraints locate a small witness. Every coefficient, domain and objective weight required by that witness is checked.

## Rebuild and rerun

Use a scratch checkout at the candidate revision to avoid replacing the evidence. Build the release CLI from `2e8a5d9` separately and copy it to `tmp/75/final`. Keep git history for the cache comparison. The [ablation generator](variant.py) emits one Rust file per experiment. Use a separate temporary directory for each variant. The generator retains the final cache completion guard when re-creating the intermediate repair policy. The direct variant restricts fee pooling to identical supports. These reproduce the algorithms, with small source differences from the historical intermediate binaries.

```sh
set -e
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/calendars76
mkdir -p tmp/76 tmp/audit67
cargo build --release --locked
cp target/release/edgesolver tmp/76/pooled
for variant in cache direct
do
  work=$(mktemp -d)
  cp -R Cargo.lock Cargo.toml src "$work/"
  if [ "$variant" = cache ]; then file=bundles; else file=calendar; fi
  "$py" "$d/variant.py" "$variant" > "$work/src/search/mip/construction/$file.rs"
  (cd "$work" && cargo build --release --locked)
  cp "$work/target/release/edgesolver" "tmp/76/$variant"
done
"$py" "$d/run76.py" base tmp/75/final setup > "$d/base-order.csv"
for s in base highs scip
do
  "$py" "$d/run76.py" "$s" tmp/75/final > "$d/$s.csv"
done
"$py" "$d/run76.py" cache tmp/76/cache order > "$d/cache-order.csv"
"$py" "$d/run76.py" direct tmp/76/direct > "$d/direct.csv"
"$py" "$d/run76.py" edge tmp/76/pooled order > "$d/edge-order.csv"
"$py" "$d/run76.py" edge tmp/76/pooled > "$d/edge.csv"
"$py" "$d/run76.py" seeds tmp/75/final tmp/76/pooled > "$d/seeds.csv"
"$py" "$d/verify76.py" --pack
"$py" "$d/verify76.py"
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked --no-fail-fast
ruff check "$d"
ruff format --check "$d"
```

The [runner](run76.py) calls the [common harness](../audit67/run.py) with two workers. Each peer receives a request for four threads. EdgeSolver CLI times include process launch, model parsing and output. Peer times begin after loading. The host was shared with development work. Solve order is fixed and deadlines are cooperative. Replays verify recorded assignments. Rerunning the search can change values and timing.

The four entries in `binaries.txt` identify the parent, intermediate cache, direct and final pooled builds in order. The two direct observations are the comp21 rows from the first integrated panel with their build tags relabeled for replay. The cache build already includes the direct calendar method for comp21. Its academic rows isolate caching with the parent repair policy.
