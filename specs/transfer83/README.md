# Reproduce experiment 83

[Findings](../83-service-prices.md) · [Root controls](controls.csv) · [Main results](summary.txt) · [Isolated bounds](certified.txt) · [Order sensitivity](layout.csv) · [Strict deadlines](strict.txt)

Start at the repository root with [experiment 82's data and Python environment](../transfer82/README.md). The original runs used macOS arm64 on an Apple M4 Max, Rust 1.95, Python 3.12, NumPy 2.5.5, highspy 1.16.1 and PySCIPOpt 6.3.0 with SCIP 10.0.2. The solver has no new build or runtime dependency. Use a scratch checkout to regenerate results. Keep Python assertions enabled.

## Inputs

The catalog snapshot and its hash are specified in [freeze.py](../assessment71/freeze.py). Use the same history screen with the new revision and size band. The eight names were fixed before the first candidate run. The overlap analysis came later.

```sh
set -eo pipefail
d=specs/transfer83
py=tmp/market-env/bin/python
export PYTHONPATH=tmp/roadmap/peer
mkdir -p tmp/83 tmp/audit67
"$py" - <<'PY'
from pathlib import Path
import subprocess
s = Path("specs/assessment71/freeze.py").read_text()
s = s.replace("9d7cace97c7c16976e6e214b64afa77f6813a4c4", subprocess.check_output(["git", "rev-parse", "ab4a1a1"], text=True).strip())
s = s.replace("(150000, 350000)", "(150000, 350000), (350000, 750000)")
s = s.replace("    assert count == 3", "").replace("count == 3", "count == 9999")
Path("tmp/83/list.py").write_text(s)
PY
"$py" tmp/83/list.py tmp/unseen/set.html >tmp/83/available
head -9 tmp/83/available | diff -u "$d/panel.csv" -
tail -n +2 "$d/panel.csv" | cut -d, -f1 | while read -r name
do
  curl -fsSL "https://miplib.zib.de/WebData/instances/$name.mps.gz" -o "tmp/83/$name.mps.gz"
  gzip -dc "tmp/83/$name.mps.gz" >"tmp/83/$name.mps"
done
```

## Replay saved evidence

```sh
"$py" "$d/verify83.py" | diff -u "$d/summary.txt" -
"$py" "$d/repeat83.py" | diff -u "$d/retests.txt" -
"$py" "$d/strict83.py" | diff -u "$d/strict.txt" -
"$py" "$d/certificate.py" | diff -u "$d/certified.txt" -
"$py" "$d/effects.py" | diff -u "$d/effects.txt" -
"$py" "$d/overlap.py" | diff -u "$d/overlap.txt" -
```

The files points.json.gz, repeated.json.gz and strict.json.gz contain nonzero assignments, with absent entries zero. The [shared checker](../assessment71/replay.py) verifies input digests, checks original-space solutions through SCIP and re-evaluates the HiGHS matrix. The maximum numerical residual threshold is 1e-6. For prices.json.gz, [certificate.py](certificate.py) reads only the selected balances, tail and activation witnesses and demand prices. It reconstructs paths and checks supplier costs with Python integers. Standalone proof values precede the solver's objective-lattice rounding.

## Regenerate in a scratch checkout

The [binary hashes](binaries.txt) identify the parent from ab4a1a1, the unit-row candidate used for primary runs and repeats, and the normalized build used for strict tests. The unit-row build was measured before the final scale change. To replicate that restriction in the final source, temporarily replace the expression `lp.row_val[first].abs()` defining scale in service.rs with `1.0_f64` in a scratch copy. The fixed-input probe tests that restriction as well. For a new campaign the commands below run the final source throughout. Supply the release executable built from ab4a1a1 as tmp/82/release. Timed results can vary.

```sh
cargo build --release --locked
cp target/release/edgesolver tmp/83/scaled
"$py" "$d/mechanisms.py" >"$d/controls.csv"
tail -n +2 specs/transfer82/panel.csv | cut -d, -f1 | while read -r name
do
  EDGESOLVER_TRACE_MIP=1 tmp/82/release "tmp/82/$name.mps" hxTimeLimit=2 >"tmp/83/$name.json" 2>"$d/traces/$name.trace"
done
"$py" "$d/run83.py" tmp/82/release base highs scip >"$d/peers.csv"
"$py" "$d/run83.py" tmp/83/scaled edge >"$d/edge.csv"
"$py" "$d/verify83.py" --pack >"$d/summary.txt"
"$py" "$d/repeat83.py" tmp/82/release tmp/83/scaled >"$d/repeat.csv"
"$py" "$d/repeat83.py" --pack >"$d/retests.txt"
"$py" "$d/strict83.py" tmp/82/release tmp/83/scaled >"$d/strict.csv"
"$py" "$d/strict83.py" >"$d/strict.txt"
"$py" "$d/probe.py" >"$d/layout.csv"
"$py" "$d/certificate.py" --pack >"$d/certified.txt"
"$py" "$d/effects.py" >"$d/effects.txt"
cargo test --locked --release --no-fail-fast -- --test-threads=1
cargo clippy --locked --all-targets -- -D warnings
```

Root controls run single-threaded. MIP controls use two seconds and a one-node ceiling, LP controls use up to 15 seconds. LP iteration counters and active row counts have solver-specific conventions. The main campaigns use two worker processes and the inherited [runner](../audit67/run.py) with four-thread limits on peers. Edge runs through its CLI. Peer solver clocks exclude model reading. The wall column also includes runner work such as validation. The peers and parent were collected before the candidate. Some diagnostics shared the machine, so use these results for objective comparisons at nominal limits. The serial loss retests use AB then BA order and can overlap the end of the main campaign. Strict calls alternate order and use process time including CLI input and output, with no peer comparison.

Each score line gives wins, ties, losses, Edge only, peer only and neither, in that order. The probe measures one uninstrumented call per parsed input. The separate instrumented copy has extra time for witness I/O and must reproduce the uninstrumented bound exactly. Transformations in layout.rs multiply rows by 1/4, 4, 8 or 1/8, rename columns, then optionally reverse either rows or columns. The equivalent representations are stress tests on selected positive results. They are not independent instances.
