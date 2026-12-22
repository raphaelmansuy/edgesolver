# Reproduce experiment 78

[Report](../78-elasticity-and-site-prices.md) · [Frozen panel](panel.csv) · [Parent](base.csv) · [Candidate](edge.csv) · [HiGHS](highs.csv) · [SCIP](scip.csv) · [Summary](summary.txt) · [Retests](repeat.csv) · [Fixed work](work.csv) · [Build hashes](binaries.txt)

Run in the repository root using the [assessment 71 setup](../assessment71/README.md), including the two historical input directories. The machine was an Apple M4 Max running macOS arm64, Rust 1.95, Python 3.12, NumPy 2.5.5, highspy 1.16.1 and PySCIPOpt 6.3.0 with SCIP 10.0.2. Use the official MPS files. The separate routing check uses the same two CVRPLIB Set X files as the phase 25 integration test.

## Retrieve inputs and replay

The fresh panel uses the same archived MIPLIB table and family exclusion rule as assessment 71. It uses parent revision 77408a3 and two families per size band. Reproduce selection with the first three commands if the original snapshot is available. Input hashes refer to uncompressed MPS bytes.

```sh
set -e
mkdir -p tmp/78 tmp/audit67
sed -e "s/9d7cace97c7c16976e6e214b64afa77f6813a4c4/$(git rev-parse 77408a3)/" -e 's/count == 3/count == 2/g' specs/assessment71/freeze.py >tmp/78/freeze.py
python3 tmp/78/freeze.py tmp/unseen/set.html | diff -u specs/relax78/panel.csv -
tail -n +2 specs/relax78/panel.csv | cut -d, -f1 | while read -r name
do
  curl -fsSL "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/78/$name.mps.gz"
  gzip -dc "tmp/78/$name.mps.gz" >"tmp/78/$name.mps"
done
export PYTHONPATH=tmp/roadmap/peer
py=tmp/market-env/bin/python
d=specs/relax78
"$py" "$d/verify78.py"
"$py" "$d/repeat78.py"
"$py" "$d/routes.py"
"$py" "$d/strict78.py"
```

Keep assertions enabled. [Replay](verify78.py) validates the call lists, names, permutations and archived [points](points.json) using the [shared verifier](../assessment71/replay.py). It checks that the eight fixed-work calls agree and reruns both new MILP proofs. [Repeat replay](repeat78.py) independently checks [serial points](repeated.json). Pair counts follow the order wins, ties, losses, EdgeSolver only, peer only and neither. A native HiGHS tolerance stop retains its original bounds in the CSV. The summary counts it separately when the absolute reported gap exceeds 10⁻⁶.

## Fresh experiment

Use a scratch checkout to avoid overwriting evidence. Build the parent with an explicit separate target directory. Cargo's local configuration shares the target directory with nested manifests. The main MILP panel used the build before the subsequent vehicle-routing change. In binaries.txt, tmp/77/final is the parent, tmp/78/final is the measured MILP build and tmp/78/shipping is the final release. [Strict checks](strict.csv) used the last build and independently replay [six points](strict.json). The [shared harness](../audit67/run.py) runs two workers in each batch and requests four threads per peer. EdgeSolver seconds include CLI startup. Peer seconds start after model loading. The extra wall column wraps input, solve, point validation and storage. It excludes later independent proof replay. Four serial pairs per observed loss alternate build order.

```sh
mkdir -p tmp/78/parent
git archive 77408a3 Cargo.toml Cargo.lock src | tar -x -C tmp/78/parent
cargo build --release --locked --manifest-path tmp/78/parent/Cargo.toml --target-dir tmp/78/base
cargo build --release --locked
base=tmp/78/base/release/edgesolver
edge=target/release/edgesolver
"$py" "$d/run78.py" base "$base" >"$d/base.csv"
for label in highs scip edge
do
  "$py" "$d/run78.py" "$label" "$edge" >"$d/$label.csv"
done
"$py" "$d/repeat78.py" "$base" "$edge" >"$d/repeat.csv"
"$py" "$d/strict78.py" "$edge" >"$d/strict.csv"
"$py" "$d/strict78.py"
"$py" "$d/probe78.py" >"$d/tree.json" 2>"$d/stages.txt"
"$py" "$d/routeprobe.py" >"$d/routes.json"
for build in tmp/78/base/release target/release
do
  rustc --edition 2024 -O "$d/work.rs" --extern edgesolver="$build/libedgesolver.rlib" -L "dependency=$build/deps" -o "$build/work"
done
echo 'instance,build,limit,nodes,lp_iters,fj_moves,status,dual,seconds' >"$d/work.csv"
for b in p c c p
do
  if [ "$b" = p ]; then exe=tmp/78/base/release/work; else exe=target/release/work; fi
  "$exe" "$b" >>"$d/work.csv"
done
"$py" "$d/verify78.py" --pack
"$py" "$d/repeat78.py" --pack
"$py" "$d/routes.py"
cargo test --locked --release --no-fail-fast -- --test-threads=1
cargo clippy --locked --all-targets -- -D warnings
cargo fmt --check
ruff check "$d"
ruff format --check "$d"
```

The probes instrument copies in temporary directories. The MILP probe exports [site splits and leaf prices](tree.json) and [stage measurements](stages.txt). The routing probe exports [projected root prices and memory sets](routes.json). These artifacts are read only by the verification scripts.
