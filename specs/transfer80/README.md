# Reproduce experiment 80

[Report](../80-projection-and-transfer.md) · [Comparison](summary.txt) · [Calls](edge.csv) · [Parent and peers](peers.csv) · [Repeated trials](repeat.csv) · [Deadlines](strict.csv) · [Builds](binaries.txt)

Run from the repository root. Use the [experiment 79 setup](../transfer79/README.md) including tmp/review69, tmp/71, tmp/78 and tmp/79. Measurements used macOS arm64 on an Apple M4 Max, Rust 1.95, Python 3.12, highspy 1.16.1, PySCIPOpt 6.3.0 with SCIP 10.0.2, NumPy 2.5.5 and OR-Tools 9.15.6755. External solvers are used by the benchmark and independent checks only.

## Replay the saved results

[Selection](../assessment71/freeze.py) excludes previously encountered family names using revision 9143df0. The four bands use matrix nonzeros. Two families per band are selected in hash order. To reproduce selection, run the sed and python3 commands against the archived catalog from experiment 71. Otherwise use the [frozen list](panel.csv) directly. The benchmark checks SHA-256 hashes of uncompressed inputs and signatures of permutations.

```sh
set -eo pipefail
mkdir -p tmp/80 tmp/audit67
d=specs/transfer80
sed -e "s/9d7cace97c7c16976e6e214b64afa77f6813a4c4/$(git rev-parse 9143df0)/" -e 's/count == 3/count == 2/g' specs/assessment71/freeze.py >tmp/80/freeze.py
python3 tmp/80/freeze.py tmp/unseen/set.html | diff -u "$d/panel.csv" -
tail -n +2 "$d/panel.csv" | cut -d, -f1 | while read -r name
do
  curl -fsSL "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/80/$name.mps.gz"
  gzip -dc "tmp/80/$name.mps.gz" >"tmp/80/$name.mps"
done
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
"$py" "$d/verify80.py" | diff -u "$d/summary.txt" -
"$py" "$d/exact80.py"
"$py" "$d/repeat80.py" | diff -u "$d/retests.txt" -
"$py" "$d/strict80.py"
```

Keep Python assertions enabled. [Replay](verify80.py) checks the call matrix, [assignments](points.json.gz), order permutations and the four panel summaries. The [shared verifier](../assessment71/replay.py) uses SCIP's original problem and separately evaluates domains, integrality, matrix activities and objectives through HiGHS and NumPy. [Bounds](bounds80.py) checks three lower bounds by enumeration or external infeasibility solves, one by nonnegativity and one by evaluating [saved row multipliers](prices.json.gz) with fractions. [Exact circulation](exact80.py) uses only the supports of the returned points, reconstructing continuous magnitudes independently. [Retests](repeat80.py) and [deadline checks](strict80.py) use separate compressed archives. Input files are external to the repository.

## Rebuild and rerun

Use a scratch checkout to retain the original evidence. Run the parent and peer batch before the candidate. Both batches use two workers. Each peer may use four threads. Run the deadline and retest batches serially. The first release is invoked once before benchmarking to avoid cold executable inspection. The price probe compiles a temporary instrumented copy against the release library. The probe writes prices.json.gz for the dual replay.

```sh
mkdir -p tmp/80/parent
git archive 9143df0 Cargo.toml Cargo.lock src | tar -x -C tmp/80/parent
cargo build --release --locked --manifest-path tmp/80/parent/Cargo.toml --target-dir tmp/80/base
cargo build --release --locked
parent=tmp/80/base/release/edgesolver
edge=target/release/edgesolver
"$edge" --help || true
"$py" "$d/run80.py" "$parent" base highs scip >"$d/peers.csv"
"$py" "$d/run80.py" "$edge" edge >"$d/edge.csv"
"$py" "$d/strict80.py" "$edge" >"$d/strict.csv"
"$py" "$d/repeat80.py" "$parent" "$edge" >"$d/repeat.csv"
"$py" "$d/stages80.py" >"$d/stages.csv"
"$py" "$d/verify80.py" --pack
"$py" "$d/exact80.py"
"$py" "$d/repeat80.py" --pack
"$py" "$d/strict80.py"
cargo test --locked --release --no-fail-fast -- --test-threads=1
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
ruff check "$d"
ruff format --check "$d"
```

The assertions for the measured optima and successful deadlines are regression checks. A different machine can fail these checks. Retest selection depends on actual losses, so its size can change.
