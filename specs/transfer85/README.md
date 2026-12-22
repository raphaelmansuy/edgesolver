# Reproduce experiment 85

[Report](../85-signed-coverage.md) · [Final comparison](proved.txt) · [Longer runs](long.txt) · [Exclude the three gains](effects.txt) · [Exact checks](proof.txt) · [Serial retests](losses.txt)

Use a scratch checkout, assertions enabled, and the environment and previous 82 inputs in [experiment 84](../transfer84/README.md). Hardware was an Apple M4 Max, macOS arm64. Versions were Rust 1.95, Python 3.12, NumPy 2.5.5, highspy 1.16.1 and PySCIPOpt 6.3.0 with SCIP 10.0.2. All paths below start at the repository root. Keep the snapshot at tmp/unseen/set.html. The inherited screen checks its digest.

## Inputs

The screen exhausted eligible prefix names below 1.5 million nonzeros. Extend it through 3 million. It uses the history frozen at f013cf9. A prefix is an imperfect proxy for model structure.

```sh
set -eo pipefail
mkdir -p tmp/85 tmp/audit67 tmp/71
d=specs/transfer85
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
sed -e "s/9d7cace97c7c16976e6e214b64afa77f6813a4c4/$(git rev-parse f013cf9)/" \
    -e 's/(150000, 350000)/(150000, 350000), (350000, 750000), (750000, 1500000), (1500000, 3000000)/' \
    -e '/assert count == 3/d' -e 's/count == 3/count == 9999/' \
    specs/assessment71/freeze.py >tmp/85/list.py
"$py" tmp/85/list.py tmp/unseen/set.html | diff -u "$d/panel.csv" -
tail -n +2 "$d/panel.csv" | cut -d, -f1 | while read -r name
do
  curl -fsSL "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/85/$name.mps.gz"
  gzip -t "tmp/85/$name.mps.gz"
done
"$py" "$d/input.py" >tmp/85/files
```

## Replay stored decisions

These commands use the [common checker](../assessment71/replay.py) and require no EdgeSolver executable. They compare the reports against the compact archives with zero entries omitted. The Python proof rechecks all three integer optima using different enumeration from Rust. The nw04 proof uses HiGHS to propose prices and checks the resulting integer bounds. Different HiGHS builds can change the number of states.

```sh
"$py" "$d/verify85.py" | diff -u "$d/summary.txt" -
"$py" "$d/repeat85.py" | diff -u "$d/paired.txt" -
"$py" "$d/repeat85.py" --release | diff -u "$d/release.txt" -
"$py" "$d/repeat85.py" --proved | diff -u "$d/proved.txt" -
"$py" "$d/strict.py" | diff -u "$d/strict.txt" -
"$py" "$d/layout.py" | diff -u "$d/layout.txt" -
"$py" "$d/layout.py" --release | diff -u "$d/delivery.txt" -
"$py" "$d/layout.py" --proved | diff -u "$d/final-layout.txt" -
for task in losses long effects proof audit
do
  "$py" "$d/$task.py" | diff -u "$d/$task.txt" -
done
"$py" specs/circuits74/istanbul.py | diff -u "$d/istanbul.txt" -
```

## Build the ablations

The [binary digests](binaries.txt) use working filenames from development. The **shipped build is proved**. The build called final in the early run includes a discarded clock experiment. The build called release includes the primal heuristic alone. Use isolated copies of the source for each build. The following steps assume HEAD is the experiment 85 commit. Create a new scratch directory for each run.

```sh
root=$PWD
build=$(mktemp -d)
git archive f013cf9 | tar -xf - -C "$build"
git show f013cf9:src/search/lp.rs >tmp/85/parent_lp.rs
build_variant() {
  (cd "$build" && cargo build --locked --release)
  cp "$build/target/release/edgesolver" "tmp/85/$1"
}
stage_variant() {
  rustc --edition 2024 -O "$d/stages.rs" --extern edgesolver="$build/target/release/libedgesolver.rlib" \
    -L dependency="$build/target/release/deps" -o "tmp/85/$1"
}
build_variant parent
stage_variant old
cp src/search/lp.rs "$build/src/search/lp.rs"
build_variant sparse
stage_variant matrix
cp src/mps.rs "$build/src/mps.rs"
(cd "$build" && git apply --unidiff-zero "$root/$d/clock.patch")
build_variant final
stage_variant new
cp "$build/src/search/lp.rs" tmp/85/clock.rs
cp src/search/lp.rs "$build/src/search/lp.rs"
cp src/search/mip/construction/closure.rs "$build/src/search/mip/construction/"
(cd "$build" && git apply --unidiff-zero "$root/$d/primal.patch")
"$py" - "$build" <<'PY'
import sys
from pathlib import Path
f=Path(sys.argv[1])/"src/search/mip/construction.rs"
s=f.read_text().replace("mod coloring;", "mod closure;\nmod coloring;")
f.write_text(s.replace("        .or_else(|| logic::build", "        .or_else(|| closure::build(lp, end))\n        .or_else(|| logic::build"))
PY
build_variant release
cargo build --locked --release
cp target/release/edgesolver tmp/85/proved
```

The sparse parse harness only calls parse and format. The spectral code included by the reproduction build is never invoked there. The original matrix-only harness preceded that change. Paths and toolchains can affect binary hashes.

## Rerun the measurements

The following commands overwrite the experiment data in the scratch checkout. Use the same environment as above. The inherited [driver](../audit67/run.py) uses native peer limits with four threads and calls the Edge CLI as a child. The CLI timer includes reading the uncompressed MPS and emitting the result. The wall column adds driver work. Score lines use wins, ties, losses, only Edge, only comparator and both missing. The historical 64 are controls against the parent alone.

```sh
"$py" "$d/stages.py" >"$d/stages.csv"
sed 's@../../src/search/lp.rs@clock.rs@; s@../../tmp/85/parent_lp.rs@parent_lp.rs@' "$d/fixed.rs" >tmp/85/fixed.rs
sed -e 's/1e-6, 40, None/1e-6, 10000, Some(start + std::time::Duration::from_millis(100))/' \
    -e 's/0\.\.2 {/0..1 {/' tmp/85/fixed.rs >tmp/85/deadline.rs
for mode in fixed deadline
do
  rustc --edition 2024 -O "tmp/85/$mode.rs" --extern edgesolver=target/release/libedgesolver.rlib \
    -L dependency=target/release/deps -o "tmp/85/$mode"
  head -23 tmp/85/files | xargs "tmp/85/$mode" >"$d/$mode.csv"
done
"$py" "$d/run85.py" tmp/85/parent base highs scip >"$d/peers.csv"
"$py" "$d/run85.py" tmp/85/final edge >"$d/edge.csv"
"$py" "$d/verify85.py" --pack >"$d/summary.txt"
"$py" "$d/strict.py" tmp/85/parent tmp/85/final >"$d/strict.csv"
"$py" "$d/strict.py" >"$d/strict.txt"
for mode in final release proved
do
  flag="--$mode"
  stem=$mode
  report=$mode
  layout=delivery
  if [ "$mode" = final ]; then
    flag=''; stem=repeat; report=paired; layout=layout
  elif [ "$mode" = proved ]; then
    layout=final-layout
  fi
  "$py" "$d/repeat85.py" $flag tmp/85/parent "tmp/85/$mode" >"$d/$stem.csv"
  "$py" "$d/repeat85.py" $flag --pack >"$d/$report.txt"
  "$py" "$d/layout.py" $flag "tmp/85/$mode" >"$d/$layout.csv"
  "$py" "$d/layout.py" $flag >"$d/$layout.txt"
done
"$py" "$d/long.py" tmp/85/proved >"$d/long.csv"
"$py" "$d/long.py" --pack >"$d/long.txt"
"$py" "$d/losses.py" tmp/85/parent tmp/85/proved >"$d/losses.csv"
"$py" "$d/losses.py" --pack >"$d/losses.txt"
for task in effects audit proof
do
  "$py" "$d/$task.py" >"$d/$task.txt"
done
cargo fmt --check
cargo clippy --release --locked --all-targets -- -D warnings
cargo test --release --locked --no-fail-fast -- --test-threads=1 --show-output
```

For a fresh measurement, use Bash and run the campaigns sequentially on an idle machine. The archived experiments shared the host with other jobs, including compilation during parts of the paired runs. Preserve all outputs, including timeouts. The repeated runs start the two builds on the same instance together and wait for both before proceeding. The loss retests alternate builds serially. Only strict.py and layout.py enforce a two-second external process deadline.
