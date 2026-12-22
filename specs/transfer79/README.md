# Experiment 79 reproduction

[Report](../79-energy-prices-and-separators.md) · [Parent and peers](peers.csv) · [Final build](shipping.csv) · [Summary](shipping.txt) · [External deadlines](strict.csv) · [Probes](stages.csv) · [Build hashes](binaries.txt)

## Replay without solving

Run from the repository root with Python assertions enabled. Use the [assessment 71 setup](../assessment71/README.md) and [experiment 78 inputs](../relax78/README.md). Those instructions populate tmp/review69, tmp/71 and tmp/78. This run used an Apple M4 Max, macOS arm64, Rust 1.95, Python 3.12, highspy 1.16.1, PySCIPOpt 6.3.0 with SCIP 10.0.2 and NumPy 2.5.5.

The [new panel](panel.csv) uses two new family names per nonzero band under the previous exclusion rule. The first two selection commands need the archived catalog from assessment 71. Skip them when working directly from the frozen panel. Each replay checks the uncompressed MPS hashes.

```sh
set -eo pipefail
mkdir -p tmp/79 tmp/audit67
d=specs/transfer79
sed -e "s/9d7cace97c7c16976e6e214b64afa77f6813a4c4/$(git rev-parse d670e44)/" -e 's/count == 3/count == 2/g' specs/assessment71/freeze.py >tmp/79/freeze.py
python3 tmp/79/freeze.py tmp/unseen/set.html | diff -u "$d/panel.csv" -
tail -n +2 "$d/panel.csv" | cut -d, -f1 | while read -r name
do
  curl -fsSL "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/79/$name.mps.gz"
  gzip -dc "tmp/79/$name.mps.gz" >"tmp/79/$name.mps"
done
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
"$py" "$d/verify79.py" --shipping | diff -u "$d/shipping.txt" -
"$py" "$d/verify79.py" | diff -u "$d/summary.txt" -
"$py" "$d/repeat79.py" | diff -u "$d/retests.txt" -
"$py" "$d/strict79.py"
```

[Replay](verify79.py) checks the call matrix and order permutations, then calls the [original-space verifier](../assessment71/replay.py). It reconstructs missing zero coordinates, checks the assignment through SCIP and evaluates domains, integrality, objective and matrix activities independently through HiGHS and NumPy. Generic dual checks test consistency against references and feasible points. [Matching and hydraulic proofs](bounds79.py) and [integer schedule replay](schedule.py) establish the three new lower bounds separately. The [schedule certificate](schedule.json.gz) includes a job order, exhaustive splits, infeasible leaves and nonnegative integer slot prices. The check computes compulsory loads and allowed starts directly and never calls the solver.

## Repeat the experiment

Use a scratch checkout so reruns preserve archived data. The parent is d670e44. The [initial candidate](edge.csv) preceded a change to accumulate total load excess in i64 and the addition of Rust tests. The [initial summary](summary.txt) and [alternating retests](repeat.csv) belong to that build. The full second run and strict checks use the final binary. Both summaries share the same 183 parent and peer calls. To rebuild the initial candidate for the first run, change only the initial sum back to i32 and the update back to `over += diff` in the scheduling search.

```sh
mkdir -p tmp/79/parent
git archive d670e44 Cargo.toml Cargo.lock src | tar -x -C tmp/79/parent
cargo build --locked --release --manifest-path tmp/79/parent/Cargo.toml --target-dir tmp/79/base
cargo build --locked --release
parent=tmp/79/base/release/edgesolver
edge=target/release/edgesolver
"$py" "$d/run79.py" "$parent" base highs scip >"$d/peers.csv"
"$py" "$d/run79.py" "$edge" shipping >"$d/shipping.csv"
"$py" "$d/verify79.py" --shipping --pack
"$py" "$d/strict79.py" "$edge" >"$d/strict.csv"
"$py" "$d/strict79.py"
"$py" "$d/stages.py" >"$d/stages.csv"
"$py" "$d/schedule.py" --export
sh "$d/work.sh" >"$d/work.csv"
cargo test --locked --release --no-fail-fast -- --test-threads=1
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
ruff check "$d"
ruff format --check "$d"
```

For the first run substitute the initial binary, pass `edge` instead of `shipping` to run79.py, save to edge.csv and omit `--shipping` when packing. Run `repeat79.py "$parent" "$initial"` into repeat.csv and then `repeat79.py --pack`. Each retest is selected from the actual first run, so the list can vary on different hardware. Rebuild the final release for the isolated instrumentation. [Probes](probe.py) compile temporary copies against the release library. No external solvers, instance names, measured objective values or saved proofs are consulted by the new production code.
